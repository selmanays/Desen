use std::collections::BTreeMap;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;

use super::http::EditorLimits;
use super::{Failure, FailureKind, Scope};

/// A provider's read-only view of its editor lease. Renewal changes the same
/// deadline; closing and expiry are irreversible for every retained clone.
#[derive(Debug, Clone)]
pub struct EditorLease(Arc<Lease>);

#[derive(Debug)]
struct Lease {
    closed: AtomicBool,
    deadline: Mutex<Instant>,
}

impl EditorLease {
    pub(super) fn new(deadline: Instant) -> Self {
        Self(Arc::new(Lease { closed: AtomicBool::new(false), deadline: Mutex::new(deadline) }))
    }

    pub fn is_cancelled(&self) -> bool {
        if self.0.closed.load(Ordering::Acquire) {
            return true;
        }
        let Ok(deadline) = self.0.deadline.lock() else { return true };
        if Instant::now() >= *deadline {
            self.close();
        }
        self.0.closed.load(Ordering::Acquire)
    }

    fn close(&self) {
        self.0.closed.store(true, Ordering::Release);
    }

    fn renew(&self, auth_deadline: Instant, limits: EditorLimits) -> Result<u64, Failure> {
        let mut deadline = self.0.deadline.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let now = Instant::now();
        if self.0.closed.load(Ordering::Acquire) || now >= *deadline {
            self.close();
            return Err(Failure::new(FailureKind::Missing));
        }
        *deadline = next_deadline(now, auth_deadline, limits)?;
        remaining(*deadline, now)
    }

    #[cfg(test)]
    #[allow(clippy::unwrap_used)]
    pub(super) fn set_deadline(&self, deadline: Instant) {
        *self.0.deadline.lock().unwrap() = deadline;
    }
}

struct Registry {
    epoch: String,
    next: u64,
    scopes: BTreeMap<String, Scope>,
}

#[derive(Clone)]
pub(super) struct Editors {
    inner: Arc<Mutex<Registry>>,
    limits: EditorLimits,
}

impl Editors {
    pub(super) fn new(limits: EditorLimits) -> Result<Self, Failure> {
        if limits.contexts == 0
            || limits.contexts_per_session == 0
            || limits.contexts_per_session > limits.contexts
            || limits.lease.is_zero()
            || limits.lease.as_millis() >= 9_007_199_254_740_991
            || Instant::now().checked_add(limits.lease).is_none()
        {
            return Err(Failure::new(FailureKind::InvalidRequest));
        }
        let epoch = crate::storage::hex(
            &crate::storage::random::<16>().map_err(|_| Failure::new(FailureKind::Unavailable))?,
        );
        Ok(Self { inner: Arc::new(Mutex::new(Registry { epoch, next: 0, scopes: BTreeMap::new() })), limits })
    }

    pub(super) fn open(
        &self,
        account: &str,
        session: &str,
        cancelled: Arc<AtomicBool>,
        auth_deadline: Instant,
    ) -> Result<(Scope, u64), Failure> {
        Scope::require_auth(&cancelled, auth_deadline)?;
        let mut registry = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        Scope::require_auth(&cancelled, auth_deadline)?;
        registry.scopes.retain(|_, scope| {
            if scope.is_cancelled() {
                scope.lease.close();
                false
            } else {
                true
            }
        });
        if registry.scopes.len() >= self.limits.contexts
            || registry.scopes.values().filter(|scope| owns(scope, account, session)).count()
                >= self.limits.contexts_per_session
        {
            return Err(Failure::new(FailureKind::ResourceLimit));
        }
        let next = registry.next.checked_add(1).ok_or_else(|| Failure::new(FailureKind::Unavailable))?;
        let id = format!("{}-{next:x}", registry.epoch);
        let now = Instant::now();
        let deadline = next_deadline(now, auth_deadline, self.limits)?;
        let scope = Scope {
            account: account.into(),
            auth_session: session.into(),
            auth_cancelled: cancelled,
            auth_deadline,
            editor: id.clone(),
            lease: EditorLease::new(deadline),
        };
        scope.require_active()?;
        registry.next = next;
        registry.scopes.insert(id, scope.clone());
        Ok((scope, remaining(deadline, now)?))
    }

    pub(super) fn resolve(&self, account: &str, session: &str, id: &str) -> Result<Scope, Failure> {
        let mut registry = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let scope = registry
            .scopes
            .get(id)
            .filter(|scope| owns(scope, account, session))
            .cloned()
            .ok_or_else(|| Failure::new(FailureKind::Missing))?;
        if let Err(error) = scope.require_active() {
            scope.lease.close();
            registry.scopes.remove(id);
            return Err(error);
        }
        Ok(scope)
    }

    pub(super) fn renew(&self, account: &str, session: &str, id: &str) -> Result<(Scope, u64), Failure> {
        let mut registry = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let scope = registry
            .scopes
            .get(id)
            .filter(|scope| owns(scope, account, session))
            .cloned()
            .ok_or_else(|| Failure::new(FailureKind::Missing))?;
        let result =
            scope.require_active().and_then(|()| scope.lease.renew(scope.auth_deadline, self.limits));
        match result {
            Ok(ms) => Ok((scope, ms)),
            Err(error) => {
                scope.lease.close();
                registry.scopes.remove(id);
                Err(error)
            }
        }
    }

    pub(super) fn close(&self, account: &str, session: &str, id: &str) -> Result<Option<Scope>, Failure> {
        let mut registry = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        if !registry.scopes.get(id).is_some_and(|scope| owns(scope, account, session)) {
            return Ok(None);
        }
        let scope = registry.scopes.remove(id);
        if let Some(scope) = &scope {
            scope.lease.close();
        }
        Ok(scope)
    }

    pub(super) fn cancel_session(&self, account: &str, session: &str) -> Result<(), Failure> {
        let mut registry = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        registry.scopes.retain(|_, scope| {
            if owns(scope, account, session) {
                scope.lease.close();
                false
            } else {
                true
            }
        });
        Ok(())
    }
}

fn owns(scope: &Scope, account: &str, session: &str) -> bool {
    scope.account == account && scope.auth_session == session
}

fn next_deadline(now: Instant, auth_deadline: Instant, limits: EditorLimits) -> Result<Instant, Failure> {
    if now >= auth_deadline {
        return Err(Failure::new(FailureKind::Reauthentication));
    }
    now.checked_add(limits.lease)
        .map(|deadline| deadline.min(auth_deadline))
        .ok_or_else(|| Failure::new(FailureKind::InvalidRequest))
}

fn remaining(deadline: Instant, now: Instant) -> Result<u64, Failure> {
    let duration = deadline.checked_duration_since(now).ok_or_else(|| Failure::new(FailureKind::Missing))?;
    u64::try_from(duration.as_millis() + u128::from(!duration.subsec_nanos().is_multiple_of(1_000_000)))
        .map_err(|_| Failure::new(FailureKind::InvalidRequest))
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

    use std::time::Duration;

    use super::*;
    use crate::ai::Generation;
    use desen_core::base::json::Json;

    fn editors() -> Editors {
        Editors::new(EditorLimits { contexts: 1, contexts_per_session: 1, lease: Duration::from_secs(30) })
            .unwrap()
    }

    fn open(editors: &Editors, session: &str) -> (Scope, u64) {
        editors
            .open(
                "alice",
                session,
                Arc::new(AtomicBool::new(false)),
                Instant::now() + Duration::from_secs(60),
            )
            .unwrap()
    }

    #[test]
    fn renewal_updates_the_provider_view_and_expiry_cannot_be_renewed() {
        let editors = editors();
        let (scope, _) = open(&editors, "device");
        let original = Instant::now() + Duration::from_secs(1);
        scope.lease.set_deadline(original);
        let generation = Generation {
            account: "alice",
            connection: "connection",
            model: "model",
            prompt: "request",
            snapshot: &Json::Null,
            scope: desen_agent::context::scope(desen_core::authoring::ScopeMode::Existing, Vec::new())
                .unwrap(),
            authoring_revision: "2",
            cancelled: Arc::new(AtomicBool::new(false)),
            auth_cancelled: scope.auth_cancelled.clone(),
            auth_deadline: scope.auth_deadline,
            editor_lease: scope.lease.clone(),
        };
        assert!(!generation.is_cancelled());
        let (_, milliseconds) = editors.renew("alice", "device", &scope.editor).unwrap();
        assert!(milliseconds > 1_000);
        assert!(*generation.editor_lease.0.deadline.lock().unwrap() > original);
        scope.lease.set_deadline(Instant::now().checked_sub(Duration::from_secs(1)).unwrap());
        assert!(generation.is_cancelled());
        assert_eq!(editors.renew("alice", "device", &scope.editor).unwrap_err().kind, FailureKind::Missing);
        assert_eq!(scope.require_active().unwrap_err().kind, FailureKind::Missing);
        assert!(!scope.auth_is_cancelled(), "lease expiry does not revoke account authentication");
    }

    #[test]
    fn a_lost_open_response_expires_and_context_reuse_needs_no_tombstones() {
        let editors = editors();
        let (lost, _) = open(&editors, "device");
        assert_eq!(
            editors
                .open("alice", "device", lost.auth_cancelled.clone(), lost.auth_deadline)
                .unwrap_err()
                .kind,
            FailureKind::ResourceLimit
        );
        lost.lease.set_deadline(Instant::now().checked_sub(Duration::from_secs(1)).unwrap());
        let (next, _) = open(&editors, "device");
        assert_ne!(lost.editor, next.editor);
        assert_eq!(editors.resolve("alice", "device", &lost.editor).unwrap_err().kind, FailureKind::Missing);
        assert_eq!(editors.renew("alice", "device", &lost.editor).unwrap_err().kind, FailureKind::Missing);
        editors.close("alice", "device", &next.editor).unwrap();
        let mut ids = std::collections::BTreeSet::from([lost.editor, next.editor]);
        for _ in 0..32 {
            let (scope, _) = open(&editors, "device");
            assert!(ids.insert(scope.editor.clone()));
            editors.close("alice", "device", &scope.editor).unwrap();
            assert!(editors.inner.lock().unwrap().scopes.is_empty());
        }
        editors.inner.lock().unwrap().next = u64::MAX;
        assert_eq!(
            editors
                .open(
                    "alice",
                    "device",
                    Arc::new(AtomicBool::new(false)),
                    Instant::now() + Duration::from_secs(60)
                )
                .unwrap_err()
                .kind,
            FailureKind::Unavailable
        );
    }

    #[test]
    fn editor_close_and_renew_are_owned_by_the_actual_device_session() {
        let editors = editors();
        let (scope, _) = open(&editors, "device-a");
        assert!(editors.close("alice", "device-b", &scope.editor).unwrap().is_none());
        assert!(editors.close("bob", "device-a", &scope.editor).unwrap().is_none());
        assert_eq!(editors.renew("alice", "device-b", &scope.editor).unwrap_err().kind, FailureKind::Missing);
        assert!(scope.require_active().is_ok());
        editors.close("alice", "device-a", &scope.editor).unwrap();
        assert!(scope.lease.is_cancelled());
        assert!(editors.close("alice", "device-a", &scope.editor).unwrap().is_none());
        assert_eq!(
            editors.resolve("alice", "device-a", &scope.editor).unwrap_err().kind,
            FailureKind::Missing
        );
    }
}
