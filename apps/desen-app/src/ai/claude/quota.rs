//! Current plan quota through the official CLI's metadata-only control request.
//! Query.usage_EXPERIMENTAL_MAY_CHANGE_DO_NOT_RELY_ON_THIS_API_YET in SDK 0.3.169
//! sends exactly {subtype:"get_usage"}; no user message or inference is needed.

use std::time::{Instant, SystemTime, UNIX_EPOCH};

use super::{AuthContext, ClaudeCode, Failure, FailureKind, Process, Provider, Stop};
use super::{authentication, connection_stop, object, string, subscription_route, text, unavailable};
use crate::ai::quota::{Account, Window};
use desen_core::base::json::Json;

const SOURCE: &str = "claude-code-get-usage";
const MAX_INTEGER: u64 = 9_007_199_254_740_991;

pub(super) fn collect(adapter: &ClaudeCode, context: &AuthContext) -> Result<Vec<Account>, Failure> {
    adapter.owner(&context.account)?;
    context.require_active()?;
    let records =
        adapter.0.state.lock().map_err(|_| unavailable())?.connections.values().cloned().collect::<Vec<_>>();
    let deadline = Instant::now() + adapter.0.config.limits.operation_timeout;
    let mut accounts = Vec::with_capacity(records.len());
    for record in records {
        context.require_active()?;
        let mut account = Account {
            provider: Provider::Claude,
            connection: Some(record.id.clone()),
            label: "Claude".into(),
            bucket: None,
            source: Some(SOURCE),
            observed_at_ms: None,
            windows: Vec::new(),
            failure: None,
            revoked: Some(record.revoked.clone()),
        };
        let mut stop = connection_stop(&adapter.0, &record);
        stop.flags.push(context.cancelled.clone());
        stop.auth_deadline = Some(context.deadline);
        stop.deadline = deadline.min(context.deadline);
        let profile = adapter.0.config.root.join("profiles").join(&record.id);
        let result = (|| {
            account.label = authentication(&adapter.0, &profile, stop.clone())?;
            let mut query = Query::new(&adapter.0, &profile, stop)?;
            let windows = windows(&query.usage()?)?;
            if record.revoked.load(super::Ordering::Acquire) {
                return Err(Failure::new(FailureKind::Missing));
            }
            let observed = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .ok()
                .and_then(|time| u64::try_from(time.as_millis()).ok())
                .filter(|time| *time <= MAX_INTEGER)
                .ok_or_else(unavailable)?;
            Ok((windows, observed))
        })();
        context.require_active()?;
        match result {
            Ok((windows, observed)) => {
                account.windows = windows;
                account.observed_at_ms = Some(observed);
            }
            Err(failure) => account.failure = Some(failure),
        }
        accounts.push(account);
    }
    context.require_active()?;
    Ok(accounts)
}

struct Query(Process);

impl Query {
    fn new(inner: &super::Inner, profile: &std::path::Path, stop: Stop) -> Result<Self, Failure> {
        // No MCP server, tool, default system prompt, or user message belongs
        // to a quota query. The binary still owns its normal authentication.
        let args = [
            "-p",
            "--input-format",
            "stream-json",
            "--output-format",
            "stream-json",
            "--verbose",
            "--no-session-persistence",
            "--setting-sources=",
            "--strict-mcp-config",
            "--mcp-config",
            "{\"mcpServers\":{}}",
            "--system-prompt",
            "",
            "--tools",
            "",
            "--permission-mode",
            "dontAsk",
            "--no-chrome",
        ]
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>();
        let mut query = Self(Process::spawn(inner, profile, &args, stop, true)?);
        let response = query.request("initialize", vec![("hooks", Json::Null)])?;
        subscription_route(response.get("account").ok_or_else(unavailable)?)?;
        Ok(query)
    }

    fn usage(&mut self) -> Result<Json, Failure> {
        self.request("get_usage", Vec::new())
    }

    fn request(&mut self, subtype: &str, extra: Vec<(&str, Json)>) -> Result<Json, Failure> {
        let id = crate::storage::random_identifier().map_err(|_| unavailable())?;
        let mut fields = vec![("subtype", text(subtype))];
        fields.extend(extra);
        self.0.send(&object(vec![
            ("type", text("control_request")),
            ("request_id", text(&id)),
            ("request", object(fields)),
        ]))?;
        let line = self.0.frame()?.ok_or_else(unavailable)?;
        let value = crate::storage::parse(line.as_bytes()).map_err(|_| unavailable())?;
        if value.get("type") != Some(&text("control_response")) {
            return Err(unavailable());
        }
        let response = value.get("response").ok_or_else(unavailable)?;
        if response.get("request_id") != Some(&text(&id)) {
            return Err(unavailable());
        }
        match string(response, "subtype")? {
            "success" => match response.get("response") {
                Some(value @ Json::Object(_)) => Ok(value.clone()),
                _ => Err(unavailable()),
            },
            "error" => {
                let unsupported = subtype == "get_usage"
                    && response
                        .get("error")
                        .and_then(|error| match error {
                            Json::String(error) => Some(error.to_ascii_lowercase()),
                            _ => None,
                        })
                        .is_some_and(|error| {
                            error.contains("get_usage")
                                && [
                                    "unknown control request",
                                    "unsupported control request",
                                    "unrecognized control request",
                                ]
                                .iter()
                                .any(|prefix| error.contains(prefix))
                        });
                if unsupported {
                    let mut failure = Failure::new(FailureKind::Unconfigured);
                    failure.provider_code = Some("quota-query-unsupported".into());
                    Err(failure)
                } else {
                    Err(unavailable())
                }
            }
            _ => Err(unavailable()),
        }
    }
}

fn windows(value: &Json) -> Result<Vec<Window>, Failure> {
    if value.get("rate_limits_available") != Some(&Json::Bool(true)) {
        return Err(unavailable());
    }
    let Some(Json::Object(_)) = value.get("rate_limits") else { return Err(unavailable()) };
    let limits = value.get("rate_limits").ok_or_else(unavailable)?;
    let mut windows = Vec::new();
    for (id, window, minutes, label) in [
        ("five_hour", "five-hour", 300, None),
        ("seven_day", "seven-day", 10_080, None),
        ("seven_day_opus", "seven-day-opus", 10_080, None),
        ("seven_day_sonnet", "seven-day-sonnet", 10_080, None),
        ("seven_day_oauth_apps", "seven-day", 10_080, Some("OAuth apps")),
    ] {
        let Some(value) = limits.get(id).filter(|value| *value != &Json::Null) else { continue };
        if !matches!(value, Json::Object(_)) {
            return Err(unavailable());
        }
        let utilization = match value.get("utilization") {
            None | Some(Json::Null) => None,
            Some(Json::Number(used)) if used.is_finite() && (0.0..=100.0).contains(used) => {
                Some(*used / 100.0)
            }
            _ => return Err(unavailable()),
        };
        let resets_at_ms = match value.get("resets_at") {
            None | Some(Json::Null) => None,
            Some(Json::String(reset)) => Some(reset_time(reset).ok_or_else(unavailable)?),
            _ => return Err(unavailable()),
        };
        windows.push(Window {
            id: id.into(),
            window,
            label: label.map(String::from),
            duration_minutes: Some(minutes),
            utilization,
            resets_at_ms,
        });
    }
    Ok(windows)
}

// The pinned SDK's RFC3339 parser is crate-private. This provider boundary
// accepts bounded civil date-times only, without leap seconds or date-only
// guesses. Fractions are truncated to the DTO's millisecond precision.
fn reset_time(value: &str) -> Option<u64> {
    if !(20..=64).contains(&value.len()) {
        return None;
    }
    let digits = |at: usize, count: usize| -> Option<i64> {
        let part = value.get(at..at + count)?;
        part.bytes().all(|b| b.is_ascii_digit()).then(|| part.parse().ok())?
    };
    let bytes = value.as_bytes();
    let (year, month, day) = (digits(0, 4)?, digits(5, 2)?, digits(8, 2)?);
    let leap = year % 4 == 0 && (year % 100 != 0 || year % 400 == 0);
    let months = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
    if bytes.get(4) != Some(&b'-')
        || bytes.get(7) != Some(&b'-')
        || !matches!(bytes.get(10), Some(b'T' | b't'))
        || bytes.get(13) != Some(&b':')
        || bytes.get(16) != Some(&b':')
        || !(1..=12).contains(&month)
        || day < 1
        || day > months[(month - 1) as usize]
    {
        return None;
    }
    let (hour, minute, second) = (digits(11, 2)?, digits(14, 2)?, digits(17, 2)?);
    if hour > 23 || minute > 59 || second > 59 {
        return None;
    }
    let mut at = 19;
    let mut millis = 0;
    if bytes.get(at) == Some(&b'.') {
        at += 1;
        let start = at;
        while bytes.get(at).is_some_and(u8::is_ascii_digit) {
            if at - start < 3 {
                millis += i64::from(bytes[at] - b'0') * [100, 10, 1][at - start];
            }
            at += 1;
        }
        if at == start {
            return None;
        }
    }
    let offset = match bytes.get(at) {
        Some(b'Z' | b'z') if bytes.len() == at + 1 => 0,
        Some(sign @ (b'+' | b'-')) if bytes.len() == at + 6 && bytes.get(at + 3) == Some(&b':') => {
            let (hours, minutes) = (digits(at + 1, 2)?, digits(at + 4, 2)?);
            if hours > 23 || minutes > 59 {
                return None;
            }
            let offset = hours * 60 + minutes;
            if *sign == b'-' { -offset } else { offset }
        }
        _ => return None,
    };
    let prior = year - 1;
    let days = 365 * (year - 1970) + prior.div_euclid(4) - prior.div_euclid(100) + prior.div_euclid(400)
        - 477
        + months[..(month - 1) as usize].iter().sum::<i64>()
        + day
        - 1;
    let millis = days * 86_400_000 + ((hour * 60 + minute - offset) * 60 + second) * 1000 + millis;
    u64::try_from(millis).ok().filter(|value| *value <= MAX_INTEGER)
}
