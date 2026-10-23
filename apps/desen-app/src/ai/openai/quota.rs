use std::sync::atomic::Ordering;

use super::{ChatGpt, fail};
use crate::ai::accounts::AuthContext;
use crate::ai::quota::Account;
use crate::ai::{Failure, FailureKind, Provider};

/// This SIWC adapter has no supported account-quota query. Preserve the actual
/// connected registration without reading credentials or reporting estimates.
pub(super) fn read(adapter: &ChatGpt, context: &AuthContext) -> Result<Vec<Account>, Failure> {
    adapter.authenticate(context)?;
    let registration = {
        let state = adapter.0.store.state.lock().map_err(|_| fail(FailureKind::Unavailable))?;
        adapter.authenticate(context)?;
        state
            .registration
            .as_ref()
            .filter(|record| record.tokens.is_some())
            .map(|record| (record.id.clone(), record.label.clone(), record.cancelled.clone()))
    };
    adapter.authenticate(context)?;
    let Some((connection, label, cancelled)) = registration else {
        return Ok(Vec::new());
    };
    if cancelled.load(Ordering::Acquire) {
        return Err(fail(FailureKind::Reauthentication));
    }
    let mut failure = fail(FailureKind::Unconfigured);
    failure.provider_code = Some("quota-query-unavailable".into());
    Ok(vec![Account {
        provider: Provider::ChatGpt,
        connection: Some(connection),
        label,
        bucket: None,
        source: None,
        observed_at_ms: None,
        windows: Vec::new(),
        failure: Some(failure),
        revoked: Some(cancelled),
    }])
}
