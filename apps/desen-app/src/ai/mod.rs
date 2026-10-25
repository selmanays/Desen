//! Account-owned AI generation jobs. Providers, credentials and streams belong
//! to this service, never the engine. No provider is configured by this module;
//! its transport boundary can be implemented only after a supported account
//! connection has been established. HTTP handlers must authenticate the account
//! before constructing a scope. Jobs never save projects or designer history.

pub mod accounts;
mod checkpoint;
pub mod claude;
mod guidance;
pub mod http;
mod lease;
mod live;
pub mod openai;
pub mod providers;
pub mod quota;
mod transport;
pub mod usage;
mod worker;

#[cfg(test)]
mod tests;

use std::collections::BTreeMap;
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::Instant;

use desen_core::authoring::WorkScope;
use desen_core::base::json::Json;

pub use checkpoint::{Checkpoint, Transcript};
pub use lease::EditorLease;

pub use transport::{Failure, FailureKind, Generation, Provider, ProviderEvent, Transport, Unconfigured};

/// A scope is produced only after the account API has authenticated its owner.
/// An editor-session identifier is a context binding, not an authorization token.
#[derive(Debug, Clone)]
pub struct Scope {
    account: String,
    auth_session: String,
    auth_cancelled: Arc<AtomicBool>,
    auth_deadline: Instant,
    editor: String,
    lease: EditorLease,
}

impl Scope {
    #[cfg(test)]
    pub(crate) fn authenticated(account: &str, editor: &str) -> Result<Self, Failure> {
        Self::for_session(
            account,
            "test-session",
            Arc::new(AtomicBool::new(false)),
            Instant::now() + std::time::Duration::from_secs(60),
            editor,
        )
    }

    #[cfg(test)]
    pub(crate) fn for_session(
        account: &str,
        auth_session: &str,
        auth_cancelled: Arc<AtomicBool>,
        auth_deadline: Instant,
        editor: &str,
    ) -> Result<Self, Failure> {
        if [account, auth_session, editor]
            .iter()
            .any(|value| value.is_empty() || value.len() > 256 || value.chars().any(char::is_control))
        {
            return Err(Failure::new(FailureKind::InvalidRequest));
        }
        let editors = lease::Editors::new(http::EditorLimits {
            contexts: 1,
            contexts_per_session: 1,
            lease: std::time::Duration::from_secs(60),
        })?;
        // Test scopes use the same server admission and minted identity as HTTP.
        // Revoked fixtures retain their real flag; no existing session is revived.
        let opening_deadline = auth_deadline.max(Instant::now() + std::time::Duration::from_secs(1));
        let mut scope =
            editors.open(account, auth_session, Arc::new(AtomicBool::new(false)), opening_deadline)?.0;
        scope.auth_cancelled = auth_cancelled;
        scope.auth_deadline = auth_deadline;
        Ok(scope)
    }

    fn auth_is_cancelled(&self) -> bool {
        self.auth_cancelled.load(Ordering::Acquire) || Instant::now() >= self.auth_deadline
    }

    fn is_cancelled(&self) -> bool {
        self.auth_is_cancelled() || self.lease.is_cancelled()
    }

    fn require_auth(cancelled: &AtomicBool, deadline: Instant) -> Result<(), Failure> {
        if cancelled.load(Ordering::Acquire) || Instant::now() >= deadline {
            Err(Failure::new(FailureKind::Reauthentication))
        } else {
            Ok(())
        }
    }

    fn require_active(&self) -> Result<(), Failure> {
        Self::require_auth(&self.auth_cancelled, self.auth_deadline)?;
        if self.lease.is_cancelled() { Err(Failure::new(FailureKind::Missing)) } else { Ok(()) }
    }
}

impl PartialEq for Scope {
    fn eq(&self, other: &Self) -> bool {
        self.account == other.account
            && self.auth_session == other.auth_session
            && self.editor == other.editor
    }
}
impl Eq for Scope {}

#[derive(Debug, Clone, Copy)]
pub struct Limits {
    pub jobs: usize,
    pub jobs_per_scope: usize,
    pub steps: usize,
    /// Serialized retained request/source plus the current trace or proposal,
    /// including the typed App command representation and progress text.
    pub bytes: usize,
}

#[derive(Debug, Clone)]
pub struct Start {
    pub connection: String,
    pub model: String,
    pub prompt: String,
    pub live_revision: String,
    pub files: Json,
    pub page: Option<String>,
    pub selection: Option<String>,
    /// The work's mode and roots, read by core's own scope reader. The worker
    /// opens the private Session with it before the model's turn.
    pub scope: WorkScope,
    /// Opt-in live host cursor and durable checkpoint acknowledgement.
    pub live: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Queued,
    Running,
    Completed,
    Cancelled,
    Stale,
    Failed,
}

/// Commands are the existing authoring command transport, replayed atomically
/// against the captured live revision. `preview` is for display only; applying
/// it as a replacement package is not an operation this layer provides.
#[derive(Debug, Clone)]
pub struct Proposal {
    pub expected_live_revision: String,
    pub commands: Json,
    /// Typed App contract data. Source fields are decoded by the authored App
    /// with its ordinary parse-value/parse-type functions before run-commands.
    pub command_inputs: Json,
    pub page: Option<String>,
    pub selection: Option<String>,
    pub preview: Json,
}

#[derive(Debug, Clone)]
pub struct Status {
    pub id: String,
    pub editor: String,
    pub phase: Phase,
    pub revision: String,
    pub applied: usize,
    pub acknowledged: usize,
    pub progress: Option<String>,
    pub checkpoint: Option<Checkpoint>,
    pub transcript: Vec<Transcript>,
    pub proposal: Option<Proposal>,
    pub failure: Option<Failure>,
    pub usage: Option<usage::Snapshot>,
}

struct Job {
    scope: Scope,
    request: Arc<Start>,
    provider: Option<Provider>,
    initial: Option<Arc<Json>>,
    retained_bytes: usize,
    trace_bytes: usize,
    producer_bytes: usize,
    status: Status,
    cancelled: Arc<AtomicBool>,
    worker_active: bool,
    reclaim: bool,
    delivery: Option<live::Delivery>,
    completion: Arc<(Mutex<bool>, std::sync::Condvar)>,
}

/// A starting job owns capacity while provider authorization or document parsing
/// is in flight. Failure unwinds the reservation without leaving a tombstone.
pub(super) struct Admission {
    jobs: Jobs,
    scope: Scope,
    request: Arc<Start>,
    id: String,
    committed: bool,
}

impl Admission {
    pub(super) fn start(mut self, transport: &mut dyn Transport) -> Result<Status, Failure> {
        let scope = &self.scope;
        let request = &self.request;
        scope.require_active()?;
        let provider = transport.authorize(&scope.account, &request.connection, &request.model)?;
        scope.require_active()?;
        let mut session = worker::open(request)?;
        let initial = worker::call(&mut session, "inspect", Vec::new())?;
        let retained_bytes = retained_start_bytes(request, &initial);
        if retained_bytes.saturating_add(
            2 + Transcript { sequence: 1, kind: "user", text: request.prompt.clone() }.json().to_text().len(),
        ) > self.jobs.limits.bytes
        {
            return Err(Failure::new(FailureKind::ResourceLimit));
        }
        let mut jobs = self.jobs.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        scope.require_active()?;
        let job = owned(&mut jobs, scope, &self.id)?;
        if job.cancelled.load(Ordering::Acquire) || job.reclaim {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        job.provider = Some(provider);
        job.initial = Some(Arc::new(initial));
        job.retained_bytes = retained_bytes;
        job.producer_bytes = retained_bytes;
        job.worker_active = false;
        self.committed = true;
        Ok(job.status.clone())
    }
}

impl Drop for Admission {
    fn drop(&mut self) {
        if !self.committed
            && let Ok(mut jobs) = self.jobs.inner.lock()
        {
            jobs.remove(&self.id);
        }
    }
}

/// The worker owns its retained slot until every exit, including unwinding.
/// Provider calls happen outside the mutex, so their panic cannot strand it.
struct Running<'a> {
    jobs: &'a Jobs,
    scope: &'a Scope,
    id: &'a str,
    finished: bool,
    completion: Arc<(Mutex<bool>, std::sync::Condvar)>,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        if !self.finished {
            let cleanup = || {
                let Ok(mut jobs) = self.jobs.inner.lock() else { return };
                let Ok(job) = owned(&mut jobs, self.scope, self.id) else { return };
                job.worker_active = false;
                job.cancelled.store(true, Ordering::Release);
                cancel_revoked(job);
                if job.status.phase == Phase::Running || job.delivery.as_ref().is_some_and(|d| d.waiting) {
                    job.status.phase = Phase::Failed;
                    job.status.proposal = None;
                    job.status.failure = Some(Failure::new(FailureKind::Unavailable));
                    job.status.checkpoint = None;
                }
                job.delivery = None;
                if job.reclaim {
                    jobs.remove(self.id);
                }
            };
            cleanup();
        }
        let (lock, signal) = &*self.completion;
        if let Ok(mut finished) = lock.lock() {
            *finished = true;
            signal.notify_all();
        }
    }
}

/// Shared job metadata is Send; non-Send core document values exist only on the
/// worker's stack. The network adapter never runs under the shared metadata lock.
#[derive(Clone)]
pub struct Jobs {
    usage: Option<Arc<usage::Store>>,
    inner: Arc<Mutex<BTreeMap<String, Job>>>,
    limits: Limits,
}

impl Jobs {
    pub fn new(limits: Limits) -> Result<Self, Failure> {
        if limits.jobs == 0
            || limits.jobs_per_scope == 0
            || limits.jobs_per_scope > limits.jobs
            || limits.steps == 0
            || limits.bytes == 0
            || limits.bytes > desen_core::authoring::MAX_REQUEST_BYTES
        {
            return Err(Failure::new(FailureKind::InvalidRequest));
        }
        Ok(Self { inner: Arc::new(Mutex::new(BTreeMap::new())), limits, usage: None })
    }

    pub fn start(
        &self,
        scope: &Scope,
        request: Start,
        transport: &mut dyn Transport,
    ) -> Result<Status, Failure> {
        self.prepare(scope, request)?.start(transport)
    }

    pub(super) fn prepare(&self, scope: &Scope, request: Start) -> Result<Admission, Failure> {
        scope.require_active()?;
        validate_start(&request, self.limits)?;
        self.reserve(scope, Arc::new(request))
    }

    fn reserve(&self, scope: &Scope, request: Arc<Start>) -> Result<Admission, Failure> {
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        scope.require_active()?;
        jobs.retain(|_, job| {
            cancel_revoked(job);
            !job.reclaim || job.worker_active
        });
        if jobs.len() >= self.limits.jobs
            || jobs.values().filter(|job| job.scope == *scope).count() >= self.limits.jobs_per_scope
        {
            return Err(Failure::new(FailureKind::ResourceLimit));
        }
        let id = crate::storage::hex(
            &crate::storage::random::<16>().map_err(|_| Failure::new(FailureKind::Unavailable))?,
        );
        if jobs.contains_key(&id) {
            return Err(Failure::new(FailureKind::Unavailable));
        }
        let status = Status {
            id: id.clone(),
            editor: scope.editor.clone(),
            phase: Phase::Queued,
            revision: request.live_revision.clone(),
            applied: 0,
            acknowledged: 0,
            progress: None,
            checkpoint: None,
            transcript: vec![Transcript { sequence: 1, kind: "user", text: request.prompt.clone() }],
            proposal: None,
            failure: None,
            usage: None,
        };
        jobs.insert(
            id,
            Job {
                scope: scope.clone(),
                request: request.clone(),
                provider: None,
                initial: None,
                retained_bytes: 0,
                producer_bytes: 0,
                trace_bytes: 2 + status.transcript[0].json().to_text().len(),
                status: status.clone(),
                cancelled: Arc::new(AtomicBool::new(false)),
                worker_active: true,
                reclaim: false,
                delivery: None,
                completion: Arc::new((Mutex::new(false), std::sync::Condvar::new())),
            },
        );
        Ok(Admission { jobs: self.clone(), scope: scope.clone(), request, id: status.id, committed: false })
    }

    /// Status requires the live editor's revision, not the saved project receipt.
    /// A changed revision invalidates even a completed proposal immediately.
    pub fn status(&self, scope: &Scope, id: &str, live_revision: &str) -> Result<Status, Failure> {
        self.status_cursor(scope, id, live_revision, 0)
    }

    fn status_cursor(
        &self,
        scope: &Scope,
        id: &str,
        live_revision: &str,
        applied: usize,
    ) -> Result<Status, Failure> {
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let job = owned(&mut jobs, scope, id)?;
        cancel_revoked(job);
        if applied > job.status.applied {
            return Err(Failure::new(FailureKind::InvalidRequest));
        }
        if applied == job.status.applied
            && job.status.revision != live_revision
            && (matches!(job.status.phase, Phase::Queued | Phase::Running | Phase::Completed)
                || (job.request.live && job.status.checkpoint.is_some()))
        {
            job.cancelled.store(true, Ordering::Release);
            job.status.phase = Phase::Stale;
            job.status.proposal = None;
            job.status.failure = Some(Failure::new(FailureKind::StaleRevision));
        }
        Ok(job.status.clone())
    }

    pub fn cancel(&self, scope: &Scope, id: &str) -> Result<Status, Failure> {
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let job = owned(&mut jobs, scope, id)?;
        if matches!(job.status.phase, Phase::Queued | Phase::Running | Phase::Completed)
            || job.delivery.as_ref().is_some_and(|d| d.waiting)
        {
            job.cancelled.store(true, Ordering::Release);
            job.status.phase = Phase::Cancelled;
            job.status.proposal = None;
        }
        Ok(job.status.clone())
    }

    /// Disconnect stops this account's jobs for that connection; it makes no
    /// claim that the provider has confirmed remote credential revocation.
    pub fn disconnect(&self, scope: &Scope, connection: &str) -> Result<(), Failure> {
        self.disconnect_account(&scope.account, connection)
    }

    pub(crate) fn disconnect_account(&self, account: &str, connection: &str) -> Result<(), Failure> {
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        for job in jobs
            .values_mut()
            .filter(|job| job.scope.account == account && job.request.connection == connection)
        {
            job.cancelled.store(true, Ordering::Release);
            job.status.phase = Phase::Cancelled;
            job.status.proposal = None;
        }
        Ok(())
    }

    /// Revocation is bound to the verified authentication session; logging out
    /// one device cannot cancel another device's jobs for the same account.
    pub fn cancel_session(&self, account: &str, auth_session: &str) -> Result<(), Failure> {
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        for job in jobs
            .values_mut()
            .filter(|job| job.scope.account == account && job.scope.auth_session == auth_session)
        {
            job.cancelled.store(true, Ordering::Release);
            job.reclaim = true;
            if matches!(job.status.phase, Phase::Queued | Phase::Running | Phase::Completed) {
                job.status.phase = Phase::Cancelled;
                job.status.proposal = None;
            }
        }
        jobs.retain(|_, job| !job.reclaim || job.worker_active);
        Ok(())
    }

    pub(super) fn cancel_editor(&self, scope: &Scope) -> Result<(), Failure> {
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        for job in jobs.values_mut().filter(|job| job.scope == *scope) {
            job.cancelled.store(true, Ordering::Release);
            job.reclaim = true;
            job.status.phase = Phase::Cancelled;
            job.status.proposal = None;
        }
        jobs.retain(|_, job| !job.reclaim || job.worker_active);
        Ok(())
    }

    pub fn remove(&self, scope: &Scope, id: &str) -> Result<(), Failure> {
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let job = owned(&mut jobs, scope, id)?;
        if matches!(job.status.phase, Phase::Queued | Phase::Running)
            || (job.worker_active && !job.delivery.as_ref().is_some_and(|d| d.waiting))
        {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        let completion = if job.worker_active {
            job.reclaim = true;
            job.cancelled.store(true, Ordering::Release);
            Some(job.completion.clone())
        } else {
            jobs.remove(id);
            None
        };
        drop(jobs);
        // Only a terminal worker retaining its local Session reaches here;
        // provider I/O has already ended. Release its capacity before replying,
        // without holding metadata or admitting an overlapping worker.
        if let Some(completion) = completion {
            let (lock, signal) = &*completion;
            let finished = lock.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
            drop(
                signal
                    .wait_while(finished, |finished| !*finished)
                    .map_err(|_| Failure::new(FailureKind::Unavailable))?,
            );
        }
        Ok(())
    }

    /// Drives a provider stream on the caller's worker. Cancellation is signaled
    /// through Generation and checked again after every potentially blocking I/O.
    pub fn run(
        &self,
        scope: &Scope,
        id: &str,
        live_revision: &str,
        transport: &mut dyn Transport,
    ) -> Result<Status, Failure> {
        let current = self.status(scope, id, live_revision)?;
        if current.phase != Phase::Queued {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        let (request, provider, initial, cancelled, completion) = {
            let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
            let job = owned(&mut jobs, scope, id)?;
            if cancel_revoked(job) {
                return Err(Failure::new(FailureKind::Reauthentication));
            }
            if job.status.phase != Phase::Queued {
                return Err(Failure::new(FailureKind::InvalidState));
            }
            let provider = job.provider.ok_or_else(|| Failure::new(FailureKind::InvalidState))?;
            let initial = job.initial.clone().ok_or_else(|| Failure::new(FailureKind::InvalidState))?;
            job.status.phase = Phase::Running;
            job.worker_active = true;
            (job.request.clone(), provider, initial, job.cancelled.clone(), job.completion.clone())
        };
        let mut running = Running { jobs: self, scope, id, finished: false, completion };
        let (sender, receiver) = std::sync::mpsc::sync_channel(1);
        if request.live {
            let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
            owned(&mut jobs, scope, id)?.delivery = Some(live::Delivery::new(sender));
        }
        let mut session = worker::open(&request);
        let mut published = 0;
        let mut result = match &mut session {
            Ok(session) => self.generate(
                (scope, id),
                &request,
                (provider, &initial),
                cancelled.clone(),
                transport,
                worker::Journal { session, saved: &receiver, published: &mut published },
            ),
            Err(error) => Err(error.clone()),
        };
        if let Ok(Some(proposal)) = &result {
            let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
            let job = owned(&mut jobs, scope, id)?;
            if job
                .retained_bytes
                .saturating_add(job.status.progress.as_ref().map_or(0, |text| string_bytes(text)))
                .saturating_add(job.trace_bytes)
                .saturating_add(proposal.retained_bytes())
                > self.limits.bytes
            {
                result = Err(Failure::new(FailureKind::ResourceLimit));
            }
        }
        let measured_usage = transport.usage();
        if request.live || result.is_err() || cancelled.load(Ordering::Acquire) || scope.is_cancelled() {
            let _ = transport.cancel();
        }
        // Collection owns no project handle and never holds job metadata during disk I/O.
        if let Some(store) = &self.usage {
            store.record(&scope.account, id, provider, &measured_usage);
        }
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let job = owned(&mut jobs, scope, id)?;
        job.status.usage = Some(measured_usage);
        job.producer_bytes =
            job.retained_bytes.saturating_add(job.status.progress.as_ref().map_or(0, |p| string_bytes(p)));
        cancel_revoked(job);
        if !cancelled.load(Ordering::Acquire) && job.status.phase == Phase::Running {
            match result {
                Ok(proposal) => {
                    job.status.phase = Phase::Completed;
                    job.status.proposal = proposal;
                }
                Err(error) => {
                    job.status.phase = Phase::Failed;
                    let error_bytes = error
                        .provider_code
                        .as_ref()
                        .map_or(0, |text| string_bytes(text))
                        .saturating_add(error.request_id.as_ref().map_or(0, |text| string_bytes(text)));
                    job.status.failure = Some(
                        if job
                            .retained_bytes
                            .saturating_add(job.status.progress.as_ref().map_or(0, |text| string_bytes(text)))
                            .saturating_add(job.trace_bytes)
                            .saturating_add(error_bytes)
                            > self.limits.bytes
                        {
                            Failure::new(FailureKind::ResourceLimit)
                        } else {
                            error
                        },
                    );
                }
            }
        }
        cancel_revoked(job);
        let waiting = request.live
            && !job.cancelled.load(Ordering::Acquire)
            && (job.status.phase == Phase::Completed || job.status.checkpoint.is_some());
        if let Some(delivery) = &mut job.delivery {
            delivery.waiting = waiting;
        }
        drop(jobs);
        if waiting && let Ok(session) = &mut session {
            // The provider is already closed. Only the local journal and its
            // bounded Save receipt survive until release, revocation or lease expiry.
            self.wait_for_saves(scope, id, session, &receiver, &mut published);
        }
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let job = owned(&mut jobs, scope, id)?;
        job.worker_active = false;
        job.delivery = None;
        cancel_revoked(job);
        let status = job.status.clone();
        if job.reclaim {
            jobs.remove(id);
        }
        running.finished = true;
        Ok(status)
    }

    fn progress(
        &self,
        scope: &Scope,
        id: &str,
        progress: String,
        producer_bytes: usize,
    ) -> Result<(), Failure> {
        self.record(scope, id, "progress", progress.clone(), Some(progress), producer_bytes)
    }

    fn record(
        &self,
        scope: &Scope,
        id: &str,
        kind: &'static str,
        text: String,
        progress: Option<String>,
        producer_bytes: usize,
    ) -> Result<(), Failure> {
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let job = owned(&mut jobs, scope, id)?;
        cancel_revoked(job);
        if job.status.phase != Phase::Running {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        let entry = Transcript { sequence: job.status.transcript.len() + 1, kind, text };
        let bytes = job
            .trace_bytes
            .saturating_add(entry.json().to_text().len())
            .saturating_add(usize::from(!job.status.transcript.is_empty()));
        if producer_bytes.saturating_add(bytes) > self.limits.bytes {
            return Err(Failure::new(FailureKind::ResourceLimit));
        }
        job.trace_bytes = bytes;
        job.producer_bytes = producer_bytes;
        job.status.transcript.push(entry);
        if let Some(progress) = progress {
            job.status.progress = Some(progress);
        }
        Ok(())
    }

    fn checkpoint(
        &self,
        scope: &Scope,
        id: &str,
        checkpoint: Checkpoint,
        producer_bytes: usize,
    ) -> Result<(), Failure> {
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let job = owned(&mut jobs, scope, id)?;
        cancel_revoked(job);
        if !live::can_deliver(job) {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        if job.request.live && job.status.checkpoint.is_some() {
            return Ok(());
        }
        let bytes = job
            .trace_bytes
            .saturating_sub(job.status.checkpoint.as_ref().map_or(0, Checkpoint::retained_bytes))
            .saturating_add(checkpoint.retained_bytes());
        if producer_bytes.saturating_add(bytes) > self.limits.bytes {
            return Err(Failure::new(FailureKind::ResourceLimit));
        }
        job.trace_bytes = bytes;
        job.producer_bytes = producer_bytes;
        job.status.checkpoint = Some(checkpoint);
        Ok(())
    }

    fn checkpoint_budget(&self, scope: &Scope, id: &str, producer_bytes: usize) -> Result<usize, Failure> {
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        let job = owned(&mut jobs, scope, id)?;
        cancel_revoked(job);
        if !live::can_deliver(job) {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        let retained = producer_bytes
            .saturating_add(job.trace_bytes)
            .saturating_sub(job.status.checkpoint.as_ref().map_or(0, Checkpoint::retained_bytes));
        self.limits.bytes.checked_sub(retained).ok_or_else(|| Failure::new(FailureKind::ResourceLimit))
    }

    fn trace_bytes(&self, scope: &Scope, id: &str) -> Result<usize, Failure> {
        let mut jobs = self.inner.lock().map_err(|_| Failure::new(FailureKind::Unavailable))?;
        Ok(owned(&mut jobs, scope, id)?.trace_bytes)
    }
}

fn cancel_revoked(job: &mut Job) -> bool {
    if !job.scope.is_cancelled() {
        return false;
    }
    job.cancelled.store(true, Ordering::Release);
    job.reclaim = true;
    if matches!(job.status.phase, Phase::Queued | Phase::Running | Phase::Completed) {
        job.status.phase = Phase::Cancelled;
        job.status.proposal = None;
        job.status.failure = Some(Failure::new(if job.scope.auth_is_cancelled() {
            FailureKind::Reauthentication
        } else {
            FailureKind::Missing
        }));
    }
    true
}

fn owned<'a>(jobs: &'a mut BTreeMap<String, Job>, scope: &Scope, id: &str) -> Result<&'a mut Job, Failure> {
    let job = jobs
        .get_mut(id)
        .filter(|job| job.scope == *scope)
        .ok_or_else(|| Failure::new(FailureKind::Missing))?;
    Ok(job)
}

fn validate_start(request: &Start, limits: Limits) -> Result<(), Failure> {
    let bytes = start_bytes(request);
    if request.connection.is_empty()
        || request.model.is_empty()
        || request.prompt.trim().is_empty()
        || request.live_revision.is_empty()
        || bytes > limits.bytes
    {
        return Err(Failure::new(FailureKind::InvalidRequest));
    }
    Ok(())
}

fn start_bytes(request: &Start) -> usize {
    fields_bytes(&[
        ("connection", string_bytes(&request.connection)),
        ("model", string_bytes(&request.model)),
        ("prompt", string_bytes(&request.prompt)),
        ("live_revision", string_bytes(&request.live_revision)),
        ("files", request.files.to_text().len()),
        ("page", request.page.as_deref().map_or(4, string_bytes)),
        ("selection", request.selection.as_deref().map_or(4, string_bytes)),
        ("scope", desen_agent::context::scope_json(&request.scope).to_text().len()),
    ])
}

fn retained_start_bytes(request: &Start, initial: &Json) -> usize {
    start_bytes(request).saturating_add(initial.to_text().len())
}

impl Proposal {
    fn retained_bytes(&self) -> usize {
        fields_bytes(&[
            ("commands", self.commands.to_text().len()),
            ("command_inputs", self.command_inputs.to_text().len()),
            ("preview", self.preview.to_text().len()),
            ("expected_live_revision", string_bytes(&self.expected_live_revision)),
            ("page", self.page.as_deref().map_or(4, string_bytes)),
            ("selection", self.selection.as_deref().map_or(4, string_bytes)),
        ])
    }
}

fn string_bytes(value: &str) -> usize {
    Json::String(value.to_string()).to_text().len()
}
fn fields_bytes(fields: &[(&str, usize)]) -> usize {
    fields.iter().enumerate().fold(2usize, |size, (index, (name, value))| {
        size.saturating_add(usize::from(index > 0))
            .saturating_add(string_bytes(name))
            .saturating_add(1)
            .saturating_add(*value)
    })
}
