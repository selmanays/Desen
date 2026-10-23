//! Current account quota snapshots, separate from this App's job token ledger.

use std::collections::BTreeSet;
use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use desen_core::base::json::Json;

use super::{Failure, FailureKind, Provider};

const MAX_INTEGER: u64 = 9_007_199_254_740_991;
const ACCOUNTS: usize = 64;
const WINDOWS: usize = 32;

#[derive(Debug, Clone)]
pub struct Window {
    pub id: String,
    pub window: &'static str,
    pub label: Option<String>,
    pub duration_minutes: Option<u64>,
    /// Reported usage normalized to 0..1; absent is never a reported zero.
    pub utilization: Option<f64>,
    pub resets_at_ms: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct Account {
    pub provider: Provider,
    pub connection: Option<String>,
    pub label: String,
    pub bucket: Option<String>,
    pub source: Option<&'static str>,
    pub observed_at_ms: Option<u64>,
    pub windows: Vec<Window>,
    pub failure: Option<Failure>,
    pub(crate) revoked: Option<Arc<AtomicBool>>,
}

impl Account {
    pub fn new(provider: Provider, label: impl Into<String>) -> Self {
        Self {
            provider,
            connection: None,
            label: label.into(),
            bucket: None,
            source: None,
            observed_at_ms: None,
            windows: Vec::new(),
            failure: None,
            revoked: None,
        }
    }
}

pub(super) fn unavailable(provider: Provider, failure: Failure) -> Account {
    Account {
        provider,
        connection: None,
        label: match provider {
            Provider::ChatGpt => "ChatGPT",
            Provider::Claude => "Claude",
        }
        .into(),
        bucket: None,
        source: None,
        observed_at_ms: None,
        windows: Vec::new(),
        failure: Some(failure),
        revoked: None,
    }
}

pub(super) fn failed(failure: Failure) -> Vec<Account> {
    [Provider::ChatGpt, Provider::Claude]
        .into_iter()
        .map(|provider| unavailable(provider, failure.clone()))
        .collect()
}

pub(super) fn json(accounts: Vec<Account>, bytes: usize) -> Result<Json, Failure> {
    if accounts.len() > ACCOUNTS {
        return Err(Failure::new(FailureKind::ResourceLimit));
    }
    let mut keys = BTreeSet::new();
    let mut values = Vec::new();
    for account in accounts {
        if account.revoked.as_ref().is_some_and(|revoked| revoked.load(Ordering::Acquire)) {
            continue;
        }
        if !keys.insert((provider_name(account.provider), account.connection.clone(), account.bucket.clone()))
        {
            return Err(Failure::new(FailureKind::MalformedResponse));
        }
        let value = match account_json(&account) {
            Some(value) => value,
            None => {
                account_json(&unavailable(account.provider, Failure::new(FailureKind::MalformedResponse)))
                    .ok_or_else(|| Failure::new(FailureKind::Unavailable))?
            }
        };
        values.push(value);
    }
    let value = Json::Array(values);
    if value.to_text().len() > bytes {
        return Err(Failure::new(FailureKind::ResourceLimit));
    }
    Ok(value)
}

fn account_json(account: &Account) -> Option<Json> {
    if !valid_text(&account.label, 256)
        || !valid_optional_text(account.connection.as_deref(), 256)
        || !valid_optional_text(account.bucket.as_deref(), 256)
        || !valid_optional_text(account.source, 128)
        || !valid_integer(account.observed_at_ms)
        || account.windows.len() > WINDOWS
    {
        return None;
    }
    let mut windows = Vec::new();
    let mut ids = BTreeSet::new();
    if account.failure.is_none() {
        let observed = account.observed_at_ms?;
        account.source?;
        for window in &account.windows {
            if !ids.insert(&window.id) {
                return None;
            }
            windows.push(window_json(window, observed)?);
        }
    }
    let failure = account.failure.as_ref().map(|failure| {
        let mut safe = failure.clone();
        // Provider error bodies are never a public quota field. Keep only
        // bounded identifiers already allowed by the adapter boundary.
        safe.provider_code = safe.provider_code.filter(|value| safe_identifier(value));
        safe.request_id = safe.request_id.filter(|value| safe_identifier(value));
        super::http::failure_json(safe)
    });
    Some(object(vec![
        ("provider", text(provider_name(account.provider))),
        ("connection", account.connection.as_deref().map(text).unwrap_or(Json::Null)),
        ("label", text(&account.label)),
        ("bucket", account.bucket.as_deref().map(text).unwrap_or(Json::Null)),
        ("status", text(if failure.is_some() { "unavailable" } else { "available" })),
        (
            "source",
            if failure.is_none() { account.source.map(text).unwrap_or(Json::Null) } else { Json::Null },
        ),
        ("observed-at-ms", if failure.is_none() { optional(account.observed_at_ms) } else { Json::Null }),
        ("failure", failure.unwrap_or(Json::Null)),
        ("windows", Json::Array(windows)),
    ]))
}

fn window_json(window: &Window, observed: u64) -> Option<Json> {
    if !valid_text(&window.id, 128)
        || !valid_optional_text(window.label.as_deref(), 256)
        || !["five-hour", "seven-day", "seven-day-opus", "seven-day-sonnet", "overage", "other"]
            .contains(&window.window)
        || !valid_integer(window.duration_minutes)
        || window.duration_minutes == Some(0)
        || !valid_integer(window.resets_at_ms)
        || window.utilization.is_some_and(|value| !value.is_finite() || !(0.0..=1.0).contains(&value))
    {
        return None;
    }
    let status = if window.resets_at_ms.is_some_and(|reset| reset <= observed) {
        "stale"
    } else if window.utilization.is_some() {
        "available"
    } else {
        "unavailable"
    };
    Some(object(vec![
        ("id", text(&window.id)),
        ("window", text(window.window)),
        ("label", window.label.as_deref().map(text).unwrap_or(Json::Null)),
        ("duration-minutes", optional(window.duration_minutes)),
        ("utilization", window.utilization.map(Json::Number).unwrap_or(Json::Null)),
        ("resets-at-ms", optional(window.resets_at_ms)),
        ("status", text(status)),
    ]))
}

fn valid_text(value: &str, bytes: usize) -> bool {
    !value.trim().is_empty() && value.len() <= bytes && !value.chars().any(char::is_control)
}
fn valid_optional_text(value: Option<&str>, bytes: usize) -> bool {
    value.is_none_or(|value| valid_text(value, bytes))
}
fn valid_integer(value: Option<u64>) -> bool {
    value.is_none_or(|value| value <= MAX_INTEGER)
}
fn safe_identifier(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 256
        && value.bytes().all(|byte| byte.is_ascii_alphanumeric() || b"._:-".contains(&byte))
}
fn provider_name(provider: Provider) -> &'static str {
    match provider {
        Provider::ChatGpt => "chatgpt",
        Provider::Claude => "claude",
    }
}
fn optional(value: Option<u64>) -> Json {
    value.map(|value| Json::Number(value as f64)).unwrap_or(Json::Null)
}
fn text(value: &str) -> Json {
    Json::String(value.into())
}
fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(key, value)| (key.into(), value)).collect())
}
