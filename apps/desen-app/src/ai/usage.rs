//! Provider-reported usage collected by this App, not an account-wide quota.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File, OpenOptions};
use std::path::PathBuf;
use std::sync::{
    Mutex,
    atomic::{AtomicBool, Ordering},
};
use std::time::{SystemTime, UNIX_EPOCH};

use super::{Failure, FailureKind, Provider};
use crate::storage;
use desen_core::base::json::Json;

const MAX_INTEGER: u64 = 9_007_199_254_740_991;
const LEDGER_BYTES: usize = 256 << 10;
const RECENT: usize = 64;
const LIMITS: usize = 32;
const TOKEN_KEYS: [&str; 7] = [
    "input-tokens",
    "uncached-input-tokens",
    "output-tokens",
    "cache-read-tokens",
    "cache-write-tokens",
    "reasoning-tokens",
    "total-tokens",
];

#[derive(Debug, Clone, Default)]
pub struct Tokens {
    values: [Option<u64>; 7],
}
impl Tokens {
    fn add(&mut self, other: &Self) -> Option<()> {
        for (value, next) in self.values.iter_mut().zip(other.values) {
            if let Some(next) = next {
                *value = Some(value.unwrap_or(0).checked_add(next).filter(|v| *v <= MAX_INTEGER)?);
            }
        }
        Some(())
    }
    fn fields(&self) -> Vec<(&'static str, Json)> {
        TOKEN_KEYS.into_iter().zip(self.values).map(|(key, value)| (key, optional(value))).collect()
    }
    fn read(value: &Json) -> Option<Self> {
        let mut result = Self::default();
        for (index, key) in TOKEN_KEYS.iter().enumerate() {
            result.values[index] = nullable(value.get(key)?)?;
        }
        Some(result)
    }
}

#[derive(Debug, Clone)]
pub struct LimitObservation {
    connection: String,
    state: &'static str,
    window: Option<&'static str>,
    utilization: Option<f64>,
    resets_at: Option<u64>,
    observed_at: u64,
}
impl LimitObservation {
    fn json(&self) -> Json {
        object(vec![
            ("connection", text(&self.connection)),
            ("state", text(self.state)),
            ("window", self.window.map(text).unwrap_or(Json::Null)),
            ("utilization", self.utilization.map(Json::Number).unwrap_or(Json::Null)),
            ("resets-at-ms", optional(self.resets_at)),
            ("observed-at-ms", number(self.observed_at)),
        ])
    }
    fn read(value: &Json) -> Option<Self> {
        let connection = string(value.get("connection")?)?;
        if connection.is_empty() || connection.len() > 256 || connection.chars().any(char::is_control) {
            return None;
        }
        let state = match string(value.get("state")?)? {
            "allowed" => "allowed",
            "warning" => "warning",
            "limited" => "limited",
            _ => return None,
        };
        let window = match value.get("window")? {
            Json::Null => None,
            value => Some(window(string(value)?)?),
        };
        let utilization = match value.get("utilization")? {
            Json::Null => None,
            Json::Number(value) if value.is_finite() && (0.0..=1.0).contains(value) => Some(*value),
            _ => return None,
        };
        Some(Self {
            connection: connection.into(),
            state,
            window,
            utilization,
            resets_at: nullable(value.get("resets-at-ms")?)?,
            observed_at: integer(value.get("observed-at-ms")?)?,
        })
    }
}
fn window(value: &str) -> Option<&'static str> {
    match value {
        "five-hour" => Some("five-hour"),
        "seven-day" => Some("seven-day"),
        "seven-day-opus" => Some("seven-day-opus"),
        "seven-day-sonnet" => Some("seven-day-sonnet"),
        "overage" => Some("overage"),
        _ => None,
    }
}

#[derive(Debug, Clone, Default)]
pub struct Snapshot {
    tokens: Tokens,
    reported: bool,
    pub(super) complete: bool,
    limits: Vec<LimitObservation>,
}
impl Snapshot {
    pub(super) fn json(&self) -> Json {
        let mut fields = self.tokens.fields();
        fields.extend([
            ("availability", text(self.availability())),
            ("limits", Json::Array(self.limits.iter().map(LimitObservation::json).collect())),
        ]);
        object(fields)
    }
    fn availability(&self) -> &'static str {
        if !self.reported {
            "unavailable"
        } else if self.complete {
            "available"
        } else {
            "partial"
        }
    }
    pub(super) fn openai(
        &mut self,
        response: Option<&Json>,
        terminal_complete: bool,
        previous_complete: bool,
    ) {
        let parsed = response.and_then(|value| value.get("usage")).and_then(openai_tokens);
        self.complete = false;
        if let Some(tokens) = parsed {
            let mut combined = self.tokens.clone();
            if combined.add(&tokens).is_some() {
                self.tokens = combined;
                self.reported = true;
                self.complete = terminal_complete && previous_complete;
            }
        }
    }
    pub(super) fn observe_claude_limit(&mut self, value: &Json, connection: &str) {
        let Some(info) = value.get("rate_limit_info") else { return };
        let Some(state) = info.get("status").and_then(string).and_then(|value| match value {
            "allowed" => Some("allowed"),
            "allowed_warning" => Some("warning"),
            "rejected" => Some("limited"),
            _ => None,
        }) else {
            return;
        };
        let window = info.get("rateLimitType").and_then(string).and_then(|value| match value {
            "five_hour" => Some("five-hour"),
            "seven_day" => Some("seven-day"),
            "seven_day_opus" => Some("seven-day-opus"),
            "seven_day_sonnet" => Some("seven-day-sonnet"),
            "overage" => Some("overage"),
            _ => None,
        });
        let utilization = info.get("utilization").and_then(|value| match value {
            Json::Number(value) if value.is_finite() && (0.0..=1.0).contains(value) => Some(*value),
            _ => None,
        });
        let resets_at = info
            .get("resetsAt")
            .and_then(integer)
            .and_then(|value| value.checked_mul(1000))
            .filter(|v| *v <= MAX_INTEGER);
        let observation = LimitObservation {
            connection: connection.into(),
            state,
            window,
            utilization,
            resets_at,
            observed_at: now(),
        };
        retain_limit(&mut self.limits, observation);
    }
}

fn openai_tokens(value: &Json) -> Option<Tokens> {
    let input = integer(value.get("input_tokens")?)?;
    let output = integer(value.get("output_tokens")?)?;
    let total = integer(value.get("total_tokens")?)?;
    if input.checked_add(output)? != total {
        return None;
    }
    let details = value.get("input_tokens_details");
    let cached = details.and_then(|v| v.get("cached_tokens")).and_then(integer).filter(|v| *v <= input);
    let writes = details.and_then(|v| v.get("cache_write_tokens")).and_then(integer).filter(|v| *v <= input);
    let uncached =
        cached.zip(writes).and_then(|(cached, writes)| input.checked_sub(cached)?.checked_sub(writes));
    let reasoning = value
        .get("output_tokens_details")
        .and_then(|v| v.get("reasoning_tokens"))
        .and_then(integer)
        .filter(|v| *v <= output);
    Some(Tokens { values: [Some(input), uncached, Some(output), cached, writes, reasoning, Some(total)] })
}

#[derive(Default)]
pub(super) struct ClaudeUsage {
    pub snapshot: Snapshot,
    messages: BTreeMap<String, Tokens>,
}
impl ClaudeUsage {
    pub fn assistant(&mut self, value: &Json, max_messages: usize) {
        let Some(message) = value.get("message") else { return };
        let Some(id) = message.get("id").and_then(string).filter(|id| !id.is_empty() && id.len() <= 256)
        else {
            return;
        };
        let Some(usage) = message.get("usage") else { return };
        let tokens = claude_tokens(usage, false, false);
        if tokens.values.iter().all(Option::is_none) {
            return;
        }
        if !self.messages.contains_key(id) && self.messages.len() >= max_messages {
            return;
        }
        self.messages.insert(id.into(), tokens);
        let mut total = Tokens::default();
        for tokens in self.messages.values() {
            if total.add(tokens).is_none() {
                return;
            }
        }
        self.snapshot.tokens = total;
        self.snapshot.reported = true;
        self.snapshot.complete = false;
    }
    pub fn result(&mut self, value: &Json) {
        let failed = value.get("is_error") != Some(&Json::Bool(false))
            || value.get("subtype") != Some(&text("success"));
        let mut total = Tokens::default();
        let models = match value.get("modelUsage") {
            Some(Json::Object(models)) if !models.is_empty() => Some(models),
            _ => None,
        };
        // Error results can contain a zeroed/incomplete result.usage. Keep
        // already measured inputs unless the actual per-model totals exist.
        if failed && models.is_none() {
            return;
        }
        let tokens = if let Some(models) = models {
            for (_, value) in models {
                let next = claude_tokens(value, true, true);
                if next.values[1].is_none() || next.values[2].is_none() || total.add(&next).is_none() {
                    return;
                }
            }
            total
        } else if let Some(usage) = value.get("usage") {
            claude_tokens(usage, false, true)
        } else {
            return;
        };
        if tokens.values.iter().all(Option::is_none) {
            return;
        }
        self.snapshot.complete =
            tokens.values[0].is_some() && tokens.values[2].is_some() && tokens.values[6].is_some();
        self.snapshot.tokens = tokens;
        self.snapshot.reported = true;
        self.messages.clear();
    }
}
fn claude_tokens(value: &Json, camel: bool, final_result: bool) -> Tokens {
    let keys = if camel {
        ["inputTokens", "outputTokens", "cacheReadInputTokens", "cacheCreationInputTokens"]
    } else {
        ["input_tokens", "output_tokens", "cache_read_input_tokens", "cache_creation_input_tokens"]
    };
    let uncached = value.get(keys[0]).and_then(integer);
    // Assistant output_tokens comes from message_start and is not a final count.
    let output = final_result.then(|| value.get(keys[1]).and_then(integer)).flatten();
    let cached = value.get(keys[2]).and_then(integer);
    let writes = value.get(keys[3]).and_then(integer);
    let input = uncached
        .zip(cached)
        .zip(writes)
        .and_then(|((a, b), c)| a.checked_add(b)?.checked_add(c))
        .filter(|v| *v <= MAX_INTEGER);
    let total = input.zip(output).and_then(|(a, b)| a.checked_add(b)).filter(|v| *v <= MAX_INTEGER);
    Tokens { values: [input, uncached, output, cached, writes, None, total] }
}

struct Aggregate {
    provider: Provider,
    jobs: u64,
    reported: u64,
    partial: u64,
    tokens: Tokens,
    limits: Vec<LimitObservation>,
}
impl Aggregate {
    fn new(provider: Provider) -> Self {
        Self { provider, jobs: 0, reported: 0, partial: 0, tokens: Tokens::default(), limits: Vec::new() }
    }
    fn json(&self) -> Json {
        let mut fields = self.tokens.fields();
        fields.extend([
            ("provider", text(provider_name(self.provider))),
            (
                "availability",
                text(if self.reported == 0 {
                    "unavailable"
                } else if self.partial != 0 {
                    "partial"
                } else {
                    "available"
                }),
            ),
            ("jobs", number(self.jobs)),
            ("reported-jobs", number(self.reported)),
            ("partial-jobs", number(self.partial)),
            ("limits", Json::Array(self.limits.iter().map(LimitObservation::json).collect())),
            (
                "usage-url",
                text(match self.provider {
                    Provider::ChatGpt => "https://chatgpt.com/settings/usage",
                    Provider::Claude => "https://claude.ai/settings/usage",
                }),
            ),
        ]);
        object(fields)
    }
    fn read(value: &Json) -> Option<Self> {
        let provider = match string(value.get("provider")?)? {
            "chatgpt" => Provider::ChatGpt,
            "claude" => Provider::Claude,
            _ => return None,
        };
        let jobs = integer(value.get("jobs")?)?;
        let reported = integer(value.get("reported-jobs")?)?;
        let partial = integer(value.get("partial-jobs")?)?;
        if jobs == 0 || reported > jobs || partial > jobs {
            return None;
        }
        let limits = match value.get("limits")? {
            Json::Array(values) if values.len() <= LIMITS => {
                values.iter().map(LimitObservation::read).collect::<Option<Vec<_>>>()?
            }
            _ => return None,
        };
        Some(Self { provider, jobs, reported, partial, tokens: Tokens::read(value)?, limits })
    }
}
struct Ledger {
    since: u64,
    updated: u64,
    providers: Vec<Aggregate>,
    recent: Vec<Json>,
}
impl Ledger {
    fn empty() -> Self {
        Self { since: now(), updated: now(), providers: Vec::new(), recent: Vec::new() }
    }
    fn overview(&self) -> Json {
        object(vec![
            ("since-ms", optional((!self.providers.is_empty()).then_some(self.since))),
            ("updated-ms", optional((!self.providers.is_empty()).then_some(self.updated))),
            ("providers", Json::Array(self.providers.iter().map(Aggregate::json).collect())),
        ])
    }
    fn json(&self) -> Json {
        let Json::Object(mut fields) = self.overview() else { return Json::Null };
        fields.extend([("version".into(), number(1)), ("recent".into(), Json::Array(self.recent.clone()))]);
        Json::Object(fields)
    }
    fn read(value: &Json) -> Option<Self> {
        if value.get("version") != Some(&number(1)) {
            return None;
        }
        let providers = match value.get("providers")? {
            Json::Array(values) if !values.is_empty() && values.len() <= 2 => {
                values.iter().map(Aggregate::read).collect::<Option<Vec<_>>>()?
            }
            _ => return None,
        };
        if providers.len() == 2 && providers[0].provider == providers[1].provider {
            return None;
        }
        let entries = match value.get("recent")? {
            Json::Array(values) if values.len() <= RECENT => values,
            _ => return None,
        };
        let mut recent = Vec::new();
        let mut keys = BTreeSet::new();
        for item in entries {
            let key = string(item.get("key")?)?;
            if key.len() != 64
                || !key.bytes().all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
                || !keys.insert(key)
            {
                return None;
            }
            let provider = string(item.get("provider")?)?;
            if !["chatgpt", "claude"].contains(&provider) {
                return None;
            }
            let observed = integer(item.get("observed-at-ms")?)?;
            let usage = item.get("usage")?;
            let availability = string(usage.get("availability")?)?;
            if !["available", "partial", "unavailable"].contains(&availability) {
                return None;
            }
            let tokens = Tokens::read(usage)?;
            let mut fields = tokens.fields();
            fields.push(("availability", text(availability)));
            recent.push(object(vec![
                ("key", text(key)),
                ("provider", text(provider)),
                ("observed-at-ms", number(observed)),
                ("usage", object(fields)),
            ]));
        }
        Some(Self {
            since: integer(value.get("since-ms")?)?,
            updated: integer(value.get("updated-ms")?)?,
            providers,
            recent,
        })
    }
    fn record(&mut self, key: &str, provider: Provider, usage: &Snapshot) -> Option<()> {
        if self.recent.iter().any(|item| item.get("key") == Some(&text(key))) {
            return Some(());
        }
        let index = self.providers.iter().position(|item| item.provider == provider).unwrap_or_else(|| {
            self.providers.push(Aggregate::new(provider));
            self.providers.len() - 1
        });
        let aggregate = &mut self.providers[index];
        aggregate.jobs = aggregate.jobs.checked_add(1).filter(|v| *v <= MAX_INTEGER)?;
        if usage.reported {
            aggregate.reported = aggregate.reported.checked_add(1).filter(|v| *v <= MAX_INTEGER)?;
        }
        if !usage.complete {
            aggregate.partial = aggregate.partial.checked_add(1).filter(|v| *v <= MAX_INTEGER)?;
        }
        aggregate.tokens.add(&usage.tokens)?;
        for observation in &usage.limits {
            retain_limit(&mut aggregate.limits, observation.clone());
        }
        self.updated = now();
        let mut detail = usage.tokens.fields();
        detail.push(("availability", text(usage.availability())));
        self.recent.push(object(vec![
            ("key", text(key)),
            ("provider", text(provider_name(provider))),
            ("observed-at-ms", number(self.updated)),
            ("usage", object(detail)),
        ]));
        if self.recent.len() > RECENT {
            self.recent.remove(0);
        }
        Some(())
    }
}

pub(super) struct Store {
    root: PathBuf,
    writes: Mutex<()>,
    failures: Mutex<BTreeSet<String>>,
    unavailable: AtomicBool,
}
impl Store {
    pub fn new(root: PathBuf) -> Self {
        Self {
            root,
            writes: Mutex::new(()),
            failures: Mutex::new(BTreeSet::new()),
            unavailable: AtomicBool::new(false),
        }
    }
    fn failed(&self, account: &str) -> bool {
        self.unavailable.load(Ordering::Acquire)
            || self.failures.lock().map_or(true, |failures| failures.contains(account))
    }
    fn latch(&self, account: &str) {
        if let Ok(mut failures) = self.failures.lock() {
            if failures.len() < 128 {
                failures.insert(account.into());
            } else {
                self.unavailable.store(true, Ordering::Release);
            }
        } else {
            self.unavailable.store(true, Ordering::Release);
        }
    }
    pub fn overview(&self, account: &str) -> Result<Json, Failure> {
        if !storage::identifier(account) || self.failed(account) {
            return Err(unavailable());
        }
        let ledger = self.load(account)?;
        Ok(ledger.overview())
    }
    fn load(&self, account: &str) -> Result<Ledger, Failure> {
        match fs::symlink_metadata(&self.root) {
            Ok(_) => storage::existing_directory(&self.root).map_err(|_| unavailable())?,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(Ledger::empty()),
            Err(_) => return Err(unavailable()),
        }
        let path = self.root.join(format!("{account}.json"));
        match storage::read(&path, LEDGER_BYTES) {
            Ok(bytes) => {
                storage::parse(&bytes).ok().and_then(|value| Ledger::read(&value)).ok_or_else(unavailable)
            }
            Err(crate::Error::Io(error)) if error.kind() == std::io::ErrorKind::NotFound => {
                Ok(Ledger::empty())
            }
            Err(_) => Err(unavailable()),
        }
    }
    pub fn record(&self, account: &str, key: &str, provider: Provider, usage: &Snapshot) {
        if !storage::identifier(account) || self.failed(account) {
            return;
        }
        if self.persist(account, key, provider, usage).is_err() {
            self.latch(account);
        }
    }
    fn persist(&self, account: &str, key: &str, provider: Provider, usage: &Snapshot) -> Result<(), Failure> {
        let _write = self.writes.lock().map_err(|_| unavailable())?;
        if let Some(parent) = self.root.parent() {
            storage::directory(parent).map_err(|_| unavailable())?;
        }
        storage::directory(&self.root).map_err(|_| unavailable())?;
        let lock_path = self.root.join(format!("{account}.lock"));
        match storage::create_file(&lock_path, b"") {
            Ok(()) => {}
            Err(crate::Error::Conflict) => {}
            Err(_) => return Err(unavailable()),
        }
        storage::read(&lock_path, 0).map_err(|_| unavailable())?;
        let mut options = OpenOptions::new();
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            #[cfg(target_os = "macos")]
            options.custom_flags(0x100 | 0x4);
            #[cfg(target_os = "linux")]
            options.custom_flags(0x20000 | 0x800);
        }
        let lock = options.read(true).write(true).open(&lock_path).map_err(|_| unavailable())?;
        lock.try_lock().map_err(|_| unavailable())?;
        let mut ledger = self.load(account)?;
        ledger.record(&storage::digest(key.as_bytes()), provider, usage).ok_or_else(unavailable)?;
        let bytes = ledger.json().to_text().into_bytes();
        if bytes.len() > LEDGER_BYTES {
            return Err(unavailable());
        }
        let temporary =
            self.root.join(format!(".{}", storage::random_identifier().map_err(|_| unavailable())?));
        storage::create_file(&temporary, &bytes).map_err(|_| unavailable())?;
        let result = fs::rename(&temporary, self.root.join(format!("{account}.json")))
            .and_then(|()| File::open(&self.root)?.sync_all());
        if result.is_err() {
            let _ = fs::remove_file(&temporary);
        }
        result.map_err(|_| unavailable())
    }
}
fn retain_limit(limits: &mut Vec<LimitObservation>, observation: LimitObservation) {
    if let Some(index) = limits
        .iter()
        .position(|item| item.connection == observation.connection && item.window == observation.window)
    {
        if limits[index].observed_at > observation.observed_at {
            return;
        }
        limits.remove(index);
    }
    limits.push(observation);
    if limits.len() > LIMITS {
        limits.remove(0);
    }
}
fn integer(value: &Json) -> Option<u64> {
    match value {
        Json::Number(value)
            if value.is_finite() && *value >= 0.0 && value.fract() == 0.0 && *value <= MAX_INTEGER as f64 =>
        {
            Some(*value as u64)
        }
        _ => None,
    }
}
fn nullable(value: &Json) -> Option<Option<u64>> {
    if value == &Json::Null { Some(None) } else { integer(value).map(Some) }
}
fn string(value: &Json) -> Option<&str> {
    match value {
        Json::String(value) => Some(value),
        _ => None,
    }
}
fn optional(value: Option<u64>) -> Json {
    value.map(number).unwrap_or(Json::Null)
}
fn number(value: u64) -> Json {
    Json::Number(value as f64)
}
fn text(value: &str) -> Json {
    Json::String(value.into())
}
fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(key, value)| (key.into(), value)).collect())
}
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |value| value.as_millis().min(MAX_INTEGER as u128) as u64)
}
fn provider_name(provider: Provider) -> &'static str {
    match provider {
        Provider::ChatGpt => "chatgpt",
        Provider::Claude => "claude",
    }
}
fn unavailable() -> Failure {
    Failure::new(FailureKind::Unavailable)
}
