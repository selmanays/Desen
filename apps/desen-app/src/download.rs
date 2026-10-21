//! Short-lived, session-revocable capabilities for credential-free downloads.

use std::collections::BTreeMap;
use std::sync::Mutex;

use crate::{auth::Auth, http::Reply, storage};

const LIFETIME_MS: u64 = 5 * 60_000;
const MAX_GRANTS: usize = 4096;
const MAX_SESSION_GRANTS: usize = 16;

#[derive(Clone)]
pub(crate) struct Grant {
    pub session: String,
    pub project: String,
    pub revision: String,
    expires_ms: u64,
}

#[derive(Default)]
pub(crate) struct Downloads(Mutex<BTreeMap<String, Grant>>);

impl Downloads {
    pub fn issue(&self, session: String, project: &str, revision: &str, now: u64) -> Result<String, Reply> {
        let mut grants = self.0.lock().map_err(|_| Reply::error(503, "download storage is busy"))?;
        grants.retain(|_, grant| grant.expires_ms > now);
        if grants.len() >= MAX_GRANTS
            || grants.values().filter(|grant| grant.session == session).count() >= MAX_SESSION_GRANTS
        {
            return Err(Reply::error(429, "download link limit reached"));
        }
        let token = storage::hex(
            &storage::random::<32>().map_err(|_| Reply::error(503, "download randomness is unavailable"))?,
        );
        grants.insert(
            storage::digest(token.as_bytes()),
            Grant {
                session,
                project: project.into(),
                revision: revision.into(),
                expires_ms: now.saturating_add(LIFETIME_MS),
            },
        );
        Ok(token)
    }

    pub fn resolve(
        &self,
        token: &str,
        auth: &Auth,
        now: u64,
    ) -> Result<(Grant, crate::auth::Account), Reply> {
        if token.len() != 64 || !token.bytes().all(|byte| byte.is_ascii_hexdigit()) {
            return Err(Reply::error(404, "download link was not found"));
        }
        let key = storage::digest(token.as_bytes());
        let mut grants = self.0.lock().map_err(|_| Reply::error(503, "download storage is busy"))?;
        grants.retain(|_, grant| grant.expires_ms > now);
        let grant = grants.get(&key).ok_or_else(|| Reply::error(404, "download link has expired"))?.clone();
        let Some(account) = auth.account_for_session(&grant.session, now)? else {
            grants.remove(&key);
            return Err(Reply::error(401, "download session has expired"));
        };
        Ok((grant, account))
    }
}
