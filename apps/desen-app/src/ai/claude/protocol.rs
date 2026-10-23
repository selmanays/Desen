//! The official Claude Agent SDK's stream-json control protocol, including
//! `mcp_message`. Sources: anthropics/claude-agent-sdk-python, internal/query.py
//! and internal/transport/subprocess_cli.py. No private HTTP/OAuth API is used.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::{Arc, atomic::Ordering};

use desen_core::authoring::{API_VERSION, Session};
use desen_core::base::json::{self, Json};

use super::process::{Process, Stop};
use super::{
    Inner, Record, authentication, connection_stop, object, string, subscription_route, text, unavailable,
    valid_text,
};
use crate::ai::http::Model;
use crate::ai::{Failure, FailureKind, Generation, Provider, ProviderEvent, Transport};

const TOOL: &str = "desen_authoring";
const QUALIFIED_TOOL: &str = "mcp__desen__desen_authoring";
const INSTRUCTIONS: &str = crate::ai::guidance::POLICY;

pub(super) struct ClaudeTransport {
    inner: Arc<Inner>,
    record: Arc<Record>,
    conversation: Option<Conversation>,
    model: Option<String>,
    begun: bool,
    completed: bool,
    usage: crate::ai::usage::ClaudeUsage,
}

impl ClaudeTransport {
    pub fn new(inner: Arc<Inner>, record: Arc<Record>) -> Self {
        Self {
            inner,
            record,
            conversation: None,
            model: None,
            begun: false,
            completed: false,
            usage: crate::ai::usage::ClaudeUsage::default(),
        }
    }
}

impl Transport for ClaudeTransport {
    fn authorize(&mut self, account: &str, connection: &str, model: &str) -> Result<Provider, Failure> {
        if account != self.inner.config.owner {
            return Err(Failure::new(FailureKind::Permission));
        }
        if connection != self.record.id || self.record.revoked.load(Ordering::Acquire) {
            return Err(Failure::new(FailureKind::Missing));
        }
        if self.begun || !valid_text(model, 256) {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        // Authorization runs both at admission and in the worker. Release
        // any earlier metadata process before fresh status/catalog discovery,
        // so a host's valid single-process policy remains usable.
        self.conversation.take();
        self.model = None;
        let profile = self.inner.config.root.join("profiles").join(&self.record.id);
        authentication(&self.inner, &profile, connection_stop(&self.inner, &self.record))?;
        let (conversation, models) = Conversation::initialize(
            &self.inner,
            &profile,
            connection_stop(&self.inner, &self.record),
            Some(model),
        )?;
        if !models.iter().any(|entry| entry.id == model) {
            return Err(Failure::new(FailureKind::ModelUnavailable));
        }
        self.conversation = Some(conversation);
        self.model = Some(model.into());
        Ok(Provider::Claude)
    }

    fn begin(&mut self, generation: Generation<'_>) -> Result<(), Failure> {
        if self.begun
            || self.completed
            || generation.account != self.inner.config.owner
            || generation.connection != self.record.id
            || Some(generation.model) != self.model.as_deref()
            || generation.is_cancelled()
            || self.record.revoked.load(Ordering::Acquire)
        {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        let conversation =
            self.conversation.as_mut().ok_or_else(|| Failure::new(FailureKind::InvalidState))?;
        {
            let mut stop = conversation.process.stop.lock().map_err(|_| unavailable())?;
            stop.check()?;
            stop.generation(&generation, self.inner.config.limits.generation_timeout);
        }
        let context = object(vec![
            ("prompt", text(generation.prompt)),
            ("authoring_revision", text(generation.authoring_revision)),
            ("snapshot", generation.snapshot.clone()),
        ]);
        let prompt = context.to_text();
        conversation.process.send(&object(vec![
            ("type", text("user")),
            ("session_id", text("")),
            ("message", object(vec![("role", text("user")), ("content", text(&prompt))])),
            ("parent_tool_use_id", Json::Null),
        ]))?;
        self.begun = true;
        Ok(())
    }

    fn next(&mut self) -> Result<Option<ProviderEvent>, Failure> {
        if !self.begun || self.completed {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        let conversation =
            self.conversation.as_mut().ok_or_else(|| Failure::new(FailureKind::InvalidState))?;
        if conversation.pending.is_some() {
            return Err(Failure::new(FailureKind::InvalidState));
        }
        loop {
            let value = conversation.read()?;
            match string(&value, "type")? {
                "control_request" => {
                    if let Some(event) = conversation.control(&value)? {
                        return Ok(Some(event));
                    }
                }
                "control_cancel_request" => return Err(Failure::new(FailureKind::InterruptedStream)),
                "control_response" => return Err(Failure::new(FailureKind::InterruptedStream)),
                "system" => {
                    // An explicit API key source contradicts this selected
                    // subscription route even when the CLI itself permits it.
                    if value
                        .get("apiKeySource")
                        .is_some_and(|source| !matches!(source, Json::Null) && source != &text("none"))
                    {
                        return Err(Failure::new(FailureKind::Permission));
                    }
                }
                "assistant" => {
                    self.usage.assistant(&value, self.inner.config.limits.frames);
                    if let Some(failure) = assistant_failure(&value) {
                        return Err(failure);
                    }
                    if let Some(Json::Array(content)) =
                        value.get("message").and_then(|message| message.get("content"))
                    {
                        let text = content
                            .iter()
                            .filter(|part| part.get("type") == Some(&text("text")))
                            .filter_map(|part| match part.get("text") {
                                Some(Json::String(text)) => Some(text.as_str()),
                                _ => None,
                            })
                            .collect::<Vec<_>>()
                            .join("\n");
                        if !text.is_empty() {
                            return Ok(Some(ProviderEvent::Progress(text)));
                        }
                    }
                }
                "result" => {
                    self.usage.result(&value);
                    if value.get("subtype") != Some(&text("success"))
                        || value.get("is_error") != Some(&Json::Bool(false))
                    {
                        return Err(result_failure(&value));
                    }
                    self.completed = true;
                    // Do not let deferred CLI tasks outlive this generation.
                    self.conversation.take();
                    return Ok(Some(ProviderEvent::Completed));
                }
                "rate_limit_event" => self.usage.snapshot.observe_claude_limit(&value, &self.record.id),
                "user" | "stream_event" | "tool_progress" | "tool_use_summary" | "auth_status" => {}
                _ => return Err(Failure::new(FailureKind::InterruptedStream)),
            }
        }
    }

    fn tool_result(&mut self, id: &str, response: &Json) -> Result<(), Failure> {
        let conversation =
            self.conversation.as_mut().ok_or_else(|| Failure::new(FailureKind::InvalidState))?;
        let pending = conversation
            .pending
            .take()
            .filter(|pending| pending.control == id)
            .ok_or_else(|| Failure::new(FailureKind::InvalidState))?;
        conversation.reply(&pending.control, rpc_result(pending.rpc, tool_result(response.clone())))
    }

    fn usage(&self) -> crate::ai::usage::Snapshot {
        self.usage.snapshot.clone()
    }
    fn cancel(&mut self) -> Result<(), Failure> {
        self.conversation.take();
        self.completed = true;
        Ok(())
    }
}

struct Pending {
    control: String,
    rpc: Json,
}

pub(super) struct Conversation {
    process: Process,
    lifecycle: u8,
    tools_advertised: bool,
    pending: Option<Pending>,
}

impl Conversation {
    pub fn initialize(
        inner: &Inner,
        profile: &Path,
        stop: Stop,
        model: Option<&str>,
    ) -> Result<(Self, Vec<Model>), Failure> {
        let config = object(vec![(
            "mcpServers",
            object(vec![("desen", object(vec![("type", text("sdk")), ("name", text("desen"))]))]),
        )]);
        let mut args = [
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
        ]
        .into_iter()
        .map(String::from)
        .collect::<Vec<_>>();
        let system_prompt =
            if model.is_some() { crate::ai::guidance::instructions()? } else { String::new() };
        args.extend([
            config.to_text(),
            "--system-prompt".into(),
            system_prompt,
            "--tools".into(),
            "".into(),
            "--allowedTools".into(),
            QUALIFIED_TOOL.into(),
            "--permission-mode".into(),
            "dontAsk".into(),
            "--no-chrome".into(),
        ]);
        if let Some(model) = model {
            args.push(format!("--model={model}"));
        }
        let mut conversation = Self {
            process: Process::spawn(inner, profile, &args, stop, true)?,
            lifecycle: 0,
            tools_advertised: false,
            pending: None,
        };
        let id = format!("initialize-{}", crate::storage::random_identifier().map_err(|_| unavailable())?);
        conversation.process.send(&object(vec![
            ("type", text("control_request")),
            ("request_id", text(&id)),
            ("request", object(vec![("subtype", text("initialize")), ("hooks", Json::Null)])),
        ]))?;
        loop {
            let value = conversation.read()?;
            match string(&value, "type")? {
                "control_response" => {
                    let response = value.get("response").ok_or_else(unavailable)?;
                    if string(response, "request_id")? != id || string(response, "subtype")? != "success" {
                        return Err(unavailable());
                    }
                    let response = response.get("response").ok_or_else(unavailable)?;
                    subscription_route(response.get("account").ok_or_else(unavailable)?)?;
                    let models = models(response)?;
                    if model.is_some() {
                        conversation.wait_for_mcp(inner.config.limits.poll_interval)?;
                    }
                    return Ok((conversation, models));
                }
                "control_request" => {
                    if conversation.control(&value)?.is_some() {
                        return Err(unavailable());
                    }
                }
                _ => return Err(unavailable()),
            }
        }
    }

    fn wait_for_mcp(&mut self, poll_interval: std::time::Duration) -> Result<(), Failure> {
        loop {
            let id =
                format!("mcp-status-{}", crate::storage::random_identifier().map_err(|_| unavailable())?);
            self.process.send(&object(vec![
                ("type", text("control_request")),
                ("request_id", text(&id)),
                ("request", object(vec![("subtype", text("mcp_status"))])),
            ]))?;
            let connected = loop {
                let value = self.read()?;
                match string(&value, "type")? {
                    "control_response" => {
                        let response = value.get("response").ok_or_else(unavailable)?;
                        if string(response, "request_id")? != id || string(response, "subtype")? != "success"
                        {
                            return Err(unavailable());
                        }
                        break self.mcp_ready(response.get("response").ok_or_else(unavailable)?)?;
                    }
                    "control_request" => {
                        if self.control(&value)?.is_some() {
                            return Err(unavailable());
                        }
                    }
                    _ => return Err(unavailable()),
                }
            };
            if connected {
                return Ok(());
            }
            // Status is metadata, not a model turn. Keep its original
            // operation deadline while allowing MCP startup and revocation.
            let next = std::time::Instant::now() + std::time::Duration::from_millis(250);
            loop {
                self.process.stop.lock().map_err(|_| unavailable())?.check()?;
                let Some(remaining) = next.checked_duration_since(std::time::Instant::now()) else {
                    break;
                };
                std::thread::sleep(poll_interval.min(remaining));
            }
        }
    }

    fn mcp_ready(&self, response: &Json) -> Result<bool, Failure> {
        let Some(Json::Array(servers)) = response.get("mcpServers") else {
            return Err(unavailable());
        };
        let mut selected = None;
        for server in servers {
            if string(server, "name")? == "desen" && selected.replace(server).is_some() {
                return Err(unavailable());
            }
        }
        let Some(server) = selected else { return Ok(false) };
        match string(server, "status")? {
            "pending" => Ok(false),
            "needs-auth" => Err(Failure::new(FailureKind::Reauthentication)),
            "failed" | "disabled" => Err(unavailable()),
            "connected" => {
                let Some(Json::Array(tools)) = server.get("tools") else { return Ok(false) };
                let mut expected = false;
                for tool in tools {
                    expected |= matches!(string(tool, "name")?, TOOL | QUALIFIED_TOOL);
                }
                if self.tools_advertised && !expected {
                    return Err(unavailable());
                }
                Ok(self.tools_advertised && expected)
            }
            _ => Err(unavailable()),
        }
    }

    fn read(&mut self) -> Result<Json, Failure> {
        let source = self.process.frame()?.ok_or_else(|| Failure::new(FailureKind::InterruptedStream))?;
        let (value, spans) = json::parse_with_spans(&source, json::MAX_DEPTH)
            .map_err(|_| Failure::new(FailureKind::InterruptedStream))?;
        if !unique(&value) {
            return Err(Failure::new(FailureKind::InterruptedStream));
        }
        // Validate IDs before converting the f64-backed JSON representation.
        for path in [
            &["request", "message", "id"][..],
            &["request", "message", "params", "arguments", "request", "id"][..],
        ] {
            if !safe_id(&value, path, &source, &spans) {
                return Err(Failure::new(FailureKind::InterruptedStream));
            }
        }
        Ok(value)
    }

    fn control(&mut self, value: &Json) -> Result<Option<ProviderEvent>, Failure> {
        let id = string(value, "request_id")?;
        if !valid_text(id, 256) {
            return Err(unavailable());
        }
        let request = value.get("request").ok_or_else(unavailable)?;
        match string(request, "subtype")? {
            "mcp_message" => {
                if string(request, "server_name")? != "desen" {
                    return Err(Failure::new(FailureKind::Permission));
                }
                let message = request.get("message").ok_or_else(unavailable)?;
                self.mcp(id, message)
            }
            "can_use_tool" => {
                // The ordinary CLI remains intact, but this generation grants
                // only the Desen MCP tool; filesystem/shell/web tools are not
                // capabilities of an App document-generation job.
                let allowed = request.get("tool_name") == Some(&text(QUALIFIED_TOOL))
                    && matches!(request.get("input"), Some(Json::Object(_)));
                let response = if allowed {
                    object(vec![
                        ("behavior", text("allow")),
                        ("updatedInput", request.get("input").cloned().unwrap_or(Json::Null)),
                    ])
                } else {
                    object(vec![
                        ("behavior", text("deny")),
                        ("message", text("Only the advertised Desen authoring tool is available.")),
                    ])
                };
                self.process.send(&control_response(id, response))?;
                Ok(None)
            }
            _ => {
                self.process.send(&object(vec![
                    ("type", text("control_response")),
                    (
                        "response",
                        object(vec![
                            ("subtype", text("error")),
                            ("request_id", text(id)),
                            ("error", text("Unsupported control request.")),
                        ]),
                    ),
                ]))?;
                Ok(None)
            }
        }
    }

    fn mcp(&mut self, control: &str, request: &Json) -> Result<Option<ProviderEvent>, Failure> {
        if request.get("jsonrpc") != Some(&text("2.0")) {
            return self.rpc_error(control, Json::Null, -32600);
        }
        let id = request.get("id").cloned();
        if id.as_ref().is_some_and(|id| !matches!(id, Json::String(_) | Json::Number(_))) {
            return self.rpc_error(control, Json::Null, -32600);
        }
        let method = string(request, "method")?;
        if id.is_none() {
            if method == "notifications/initialized" && self.lifecycle == 1 {
                self.lifecycle = 2;
            }
            // The SDK expects a control acknowledgement even for an MCP
            // notification, which itself has no JSON-RPC response ID.
            self.reply(control, object(vec![("jsonrpc", text("2.0")), ("result", object(vec![]))]))?;
            return Ok(None);
        }
        let id = id.unwrap_or(Json::Null);
        let result = match method {
            "initialize" if self.lifecycle == 0 => {
                self.lifecycle = 1;
                object(vec![
                    (
                        "protocolVersion",
                        text(
                            request
                                .get("params")
                                .and_then(|params| params.get("protocolVersion"))
                                .and_then(|version| match version {
                                    Json::String(version)
                                        if ["2025-11-25", "2025-06-18", "2025-03-26", "2024-11-05"]
                                            .contains(&version.as_str()) =>
                                    {
                                        Some(version.as_str())
                                    }
                                    _ => None,
                                })
                                .unwrap_or("2025-11-25"),
                        ),
                    ),
                    ("capabilities", object(vec![("tools", object(vec![]))])),
                    (
                        "serverInfo",
                        object(vec![("name", text("desen")), ("version", text(env!("CARGO_PKG_VERSION")))]),
                    ),
                    ("instructions", text(INSTRUCTIONS)),
                ])
            }
            "ping" => object(vec![]),
            "tools/list" if self.lifecycle == 2 => object(vec![("tools", Json::Array(vec![tool()]))]),
            "tools/call" if self.lifecycle == 2 && self.pending.is_none() => {
                let params = request.get("params").ok_or_else(unavailable)?;
                let arguments = params.get("arguments").ok_or_else(unavailable)?;
                let valid_arguments = matches!(arguments, Json::Object(fields) if fields.len() == 1 && fields[0].0 == "request");
                if params.get("name") != Some(&text(TOOL))
                    || !valid_arguments
                    || !matches!(arguments.get("request"), Some(Json::Object(_)))
                {
                    return self.rpc_error(control, id, -32602);
                }
                self.pending = Some(Pending { control: control.into(), rpc: id });
                return Ok(Some(ProviderEvent::ToolCall {
                    id: control.into(),
                    request: arguments.get("request").cloned().unwrap_or(Json::Null),
                }));
            }
            "tools/list" | "tools/call" => return self.rpc_error(control, id, -32000),
            _ => return self.rpc_error(control, id, -32601),
        };
        self.reply(control, rpc_result(id, result))?;
        if method == "tools/list" {
            self.tools_advertised = true;
        }
        Ok(None)
    }

    fn reply(&mut self, id: &str, response: Json) -> Result<(), Failure> {
        self.process.send(&control_response(id, object(vec![("mcp_response", response)])))
    }

    fn rpc_error(&mut self, control: &str, id: Json, code: i32) -> Result<Option<ProviderEvent>, Failure> {
        self.reply(
            control,
            object(vec![
                ("jsonrpc", text("2.0")),
                ("id", id),
                (
                    "error",
                    object(vec![
                        ("code", Json::Number(f64::from(code))),
                        ("message", text("Invalid or unsupported MCP request.")),
                    ]),
                ),
            ]),
        )?;
        Ok(None)
    }
}

fn models(response: &Json) -> Result<Vec<Model>, Failure> {
    let Some(Json::Array(entries)) = response.get("models") else {
        return Err(unavailable());
    };
    let mut seen = BTreeSet::new();
    entries
        .iter()
        .map(|entry| {
            let id = string(entry, "value")?;
            let label = string(entry, "displayName")?;
            if !valid_text(id, 256) || !valid_text(label, 1024) || !seen.insert(id) {
                return Err(unavailable());
            }
            Ok(Model { id: id.into(), label: label.into() })
        })
        .collect()
}

fn tool() -> Json {
    // A fresh empty session is used only for its static capabilities/schema;
    // tool requests are always executed by the worker's existing session.
    let capabilities = Session::new().handle(&object(vec![
        ("api", Json::Number(f64::from(API_VERSION))),
        ("method", text("capabilities")),
    ]));
    let methods = capabilities
        .get("result")
        .and_then(|result| result.get("methods"))
        .cloned()
        .unwrap_or(Json::Array(vec![]));
    object(vec![
        ("name", text(TOOL)),
        ("description", text(INSTRUCTIONS)),
        (
            "inputSchema",
            object(vec![
                ("type", text("object")),
                (
                    "properties",
                    object(vec![(
                        "request",
                        object(vec![
                            ("type", text("object")),
                            (
                                "properties",
                                object(vec![
                                    ("api", object(vec![("const", Json::Number(f64::from(API_VERSION)))])),
                                    ("method", object(vec![("type", text("string")), ("enum", methods)])),
                                ]),
                            ),
                            ("required", Json::Array(vec![text("api"), text("method")])),
                            ("additionalProperties", Json::Bool(true)),
                        ]),
                    )]),
                ),
                ("required", Json::Array(vec![text("request")])),
                ("additionalProperties", Json::Bool(false)),
            ]),
        ),
    ])
}

fn tool_result(response: Json) -> Json {
    object(vec![
        (
            "content",
            Json::Array(vec![object(vec![("type", text("text")), ("text", text(&response.to_text()))])]),
        ),
        ("isError", Json::Bool(response.get("ok") != Some(&Json::Bool(true)))),
        ("structuredContent", response),
    ])
}
fn control_response(id: &str, response: Json) -> Json {
    object(vec![
        ("type", text("control_response")),
        (
            "response",
            object(vec![("subtype", text("success")), ("request_id", text(id)), ("response", response)]),
        ),
    ])
}
fn rpc_result(id: Json, result: Json) -> Json {
    object(vec![("jsonrpc", text("2.0")), ("id", id), ("result", result)])
}
fn assistant_failure(value: &Json) -> Option<Failure> {
    let error = value.get("error")?;
    if matches!(error, Json::Null) {
        return None;
    }
    let Json::String(code) = error else {
        return Some(Failure::new(FailureKind::InterruptedStream));
    };
    // These are AssistantMessageError's public enum values in the official
    // SDK. Error content can contain account details; never report it as
    // model progress or retain an arbitrary provider string as metadata.
    let (kind, known) = match code.as_str() {
        "authentication_failed" => (FailureKind::Reauthentication, true),
        "rate_limit" => (FailureKind::Quota, true),
        "invalid_request" => (FailureKind::InvalidRequest, true),
        "billing_error" | "server_error" | "unknown" => (FailureKind::ProviderFailure, true),
        _ => (FailureKind::ProviderFailure, false),
    };
    let mut failure = Failure::new(kind);
    failure.provider_code = known.then(|| code.clone());
    Some(failure)
}
fn result_failure(value: &Json) -> Failure {
    let kind = match value.get("subtype") {
        Some(Json::String(value)) if value == "error_max_turns" || value == "error_max_budget_usd" => {
            FailureKind::ResourceLimit
        }
        _ => FailureKind::Unavailable,
    };
    Failure::new(kind)
}
fn unique(value: &Json) -> bool {
    match value {
        Json::Object(fields) => {
            let mut names = BTreeSet::new();
            fields.iter().all(|(name, value)| names.insert(name) && unique(value))
        }
        Json::Array(values) => values.iter().all(unique),
        _ => true,
    }
}

fn safe_id(value: &Json, path: &[&str], source: &str, spans: &[json::Span]) -> bool {
    let mut member = value;
    for key in path {
        let Some(value) = member.get(key) else { return true };
        member = value;
    }
    if !matches!(member, Json::Number(_)) {
        return true;
    }
    let Some(token) = source_at(value, path, source, spans) else {
        return false;
    };
    let magnitude = token.strip_prefix('-').unwrap_or(token);
    token != "-0"
        && !magnitude.is_empty()
        && magnitude.bytes().all(|byte| byte.is_ascii_digit())
        && magnitude.parse::<u64>().is_ok_and(|value| value <= 9_007_199_254_740_991)
}

fn source_at<'a>(mut value: &Json, path: &[&str], source: &'a str, spans: &[json::Span]) -> Option<&'a str> {
    let mut spans = spans.iter().peekable();
    for key in path {
        let Json::Object(fields) = value else {
            return None;
        };
        let _ = spans.next()?;
        let mut found = None;
        for (name, child) in fields {
            let _ = spans.next()?;
            if name.as_str() == *key {
                found = Some(child);
                break;
            }
            let &(_, end) = spans.next()?;
            while spans.peek().is_some_and(|(start, _)| *start < end) {
                let _ = spans.next();
            }
        }
        value = found?;
    }
    let &(start, end) = spans.next()?;
    source.get(start..end)
}
