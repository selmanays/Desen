//! The MCP lifecycle of the shared agent pipeline, without a transport. A
//! host frames one JSON-RPC message at a time, hands its bytes to
//! [`Server::handle_bytes`] and sends the reply it gets. A tool call comes
//! back as a [`Step::Call`]: the host runs its original request bytes in
//! its own authoring session and closes the call with [`Server::finish`].
//! A host may add tools it runs itself ([`Server::with_tool`]), whose calls
//! come back as a [`Step::Host`], and may bind the work to the scope it
//! opened the session with before any call ([`Server::bound`]). The server
//! owns no document, file, network request, account or credential.
//!
//! The envelope is strict: JSON-RPC 2.0, known members only, and a numeric
//! ID that is a safe integer in its original spelling, never a rounded one.
//! The server initializes once; until the client's `initialized`
//! notification only `initialize` and `ping` answer. A notification is
//! never a request, so never a tool call: it changes no document. One tool
//! call at a time is pending. A tool input the agent rule refuses is a tool
//! result with `isError`, not an RPC error.
//!
//! Versions 2025-11-25 and 2025-06-18 are supported: the requested one when
//! supported, otherwise the latest. Earlier versions need JSON-RPC batches
//! and have no `structuredContent`; the stateless 2026-07-28 protocol is
//! not claimed. The server offers tools and prompts: the tool
//! `desen_authoring`, then the host's own tools, and the prompt
//! `desen-work`.

use std::collections::BTreeSet;

use desen_core::authoring::{MAX_REQUEST_BYTES, Methods, ScopeMode, WorkScope};
use desen_core::base::json::{self, Json};

use crate::context::{self, Work};
use crate::guidance;
use crate::tool::{Tool, object, text};

/// The protocol versions served, latest first.
pub const VERSIONS: [&str; 2] = ["2025-11-25", "2025-06-18"];

/// The name of the work prompt.
pub const PROMPT: &str = "desen-work";

type RpcResult<T> = Result<T, (i32, String)>;

/// What a host does with one message.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// Nothing to send: the message was a notification.
    Silent,
    /// Send this JSON-RPC message.
    Reply(Json),
    /// Run this authoring request, then send what [`Server::finish`] gives.
    Call(Call),
    /// Run this call of a tool the host added, then send what
    /// [`Server::finish`] gives.
    Host {
        /// The JSON-RPC ID its result answers.
        id: Json,
        /// The tool's name.
        name: String,
        /// The tool's arguments, an object.
        arguments: Json,
    },
}

/// One tool call the host runs in its authoring session.
#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    /// The JSON-RPC ID its result answers.
    pub id: Json,
    /// The authoring request, as the tool's rule admitted it.
    pub request: Json,
    /// The request's original text, which keeps its own ID's spelling for
    /// the session's byte entry point.
    pub source: String,
}

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum Lifecycle {
    #[default]
    New,
    Initializing,
    Ready,
}

/// One MCP server for one client.
#[derive(Debug, Clone)]
pub struct Server {
    lifecycle: Lifecycle,
    version: Option<&'static str>,
    tool: Tool,
    instructions: String,
    /// The ID of the tool call the host is running.
    pending: Option<Json>,
    tools_listed: bool,
    /// The descriptors of the tools the host runs itself.
    host_tools: Vec<Json>,
    /// The scope the host opened the session with before any call.
    scope: Option<WorkScope>,
}

impl Server {
    /// A server whose tool offers the `methods` the host's session offers,
    /// and whose instructions and tool description end with the host's
    /// `note`.
    pub fn new(methods: &Methods, note: &str) -> Self {
        Server {
            lifecycle: Lifecycle::New,
            version: None,
            tool: Tool::new(methods, note),
            instructions: guidance::instructions(note),
            pending: None,
            tools_listed: false,
            host_tools: Vec::new(),
            scope: None,
        }
    }

    /// The server of a host that opened its session with `scope` before
    /// any call: the work prompt takes only the designer's request and
    /// shows that scope.
    pub fn bound(mut self, scope: WorkScope) -> Self {
        self.scope = Some(scope);
        self
    }

    /// The server with a tool the host runs itself, listed after the
    /// authoring tool. Its `descriptor` names it with a text `name` that no
    /// other tool has.
    pub fn with_tool(mut self, descriptor: Json) -> Result<Self, String> {
        let Some(Json::String(name)) = descriptor.get("name") else {
            return Err("A host tool's descriptor needs a text `name`.".to_string());
        };
        if name == crate::tool::NAME
            || self.host_tools.iter().any(|tool| tool.get("name") == Some(&text(name)))
        {
            return Err(format!("The tool `{name}` is already offered."));
        }
        self.host_tools.push(descriptor);
        Ok(self)
    }

    /// The scope the host opened the session with, when it did.
    pub fn scope(&self) -> Option<&WorkScope> {
        self.scope.as_ref()
    }

    /// The tool this server offers.
    pub fn tool(&self) -> &Tool {
        &self.tool
    }

    /// The instructions `initialize` gives.
    pub fn instructions(&self) -> &str {
        &self.instructions
    }

    /// The version `initialize` agreed on.
    pub fn version(&self) -> Option<&'static str> {
        self.version
    }

    /// Whether the client completed initialization.
    pub fn ready(&self) -> bool {
        self.lifecycle == Lifecycle::Ready
    }

    /// Whether a tool call waits for [`Server::finish`].
    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }

    /// Whether the client has listed the tool since it initialized.
    pub fn tools_listed(&self) -> bool {
        self.tools_listed
    }

    /// Handles one framed message.
    pub fn handle_bytes(&mut self, bytes: &[u8]) -> Step {
        if bytes.len() > MAX_REQUEST_BYTES {
            return Step::Reply(rpc_error(Json::Null, -32600, "The MCP record exceeds its byte budget."));
        }
        let source = match std::str::from_utf8(bytes) {
            Ok(source) => source,
            Err(error) => return Step::Reply(rpc_error(Json::Null, -32700, &error.to_string())),
        };
        match json::parse_with_spans(source, json::MAX_DEPTH) {
            Ok((message, spans)) => {
                if !safe_numeric_id(&message, source, &spans) {
                    return Step::Reply(rpc_error(
                        Json::Null,
                        -32600,
                        "A numeric MCP ID must be a signed safe integer without a fraction, exponent or negative zero; use a string for other IDs.",
                    ));
                }
                let tool_source = source_at(&message, &["params", "arguments", "request"], source, &spans);
                self.handle(&message, tool_source)
            }
            Err(error) => Step::Reply(rpc_error(Json::Null, -32700, &error.to_string())),
        }
    }

    /// The reply to the pending tool call: `response` is the session's
    /// response to its request, or the host's to its own tool's call.
    /// `None` when no call is pending.
    pub fn finish(&mut self, response: Json) -> Option<Json> {
        let id = self.pending.take()?;
        Some(rpc_result(id, tool_result(response)))
    }

    /// The RPC error that ends the pending tool call when its session
    /// could not answer. `None` when no call is pending.
    pub fn fail(&mut self, code: i32, message: &str) -> Option<Json> {
        let id = self.pending.take()?;
        Some(rpc_error(id, code, message))
    }

    fn handle(&mut self, message: &Json, tool_source: Option<&str>) -> Step {
        let id = match message.get("id") {
            Some(id @ (Json::String(_) | Json::Number(_))) => id.clone(),
            _ => Json::Null,
        };
        if let Err((code, error)) = envelope(message) {
            return Step::Reply(rpc_error(id, code, &error));
        }
        let Ok(method) = string(message, "method") else { return Step::Silent };
        if message.get("id").is_none() {
            // A notification is never treated as a request, especially not a
            // tool call that could change the accepted document.
            if method == "notifications/initialized"
                && self.lifecycle == Lifecycle::Initializing
                && message.get("params").is_none_or(|params| fields(params, Some(&["_meta"])).is_ok())
            {
                self.lifecycle = Lifecycle::Ready;
            }
            return Step::Silent;
        }
        let empty = object(Vec::new());
        let params = message.get("params").unwrap_or(&empty);
        match self.execute(method, params, tool_source) {
            Ok(Outcome::Result(result)) => Step::Reply(rpc_result(id, result)),
            Ok(Outcome::Call(request, source)) => {
                self.pending = Some(id.clone());
                Step::Call(Call { id, request, source })
            }
            Ok(Outcome::Host(name, arguments)) => {
                self.pending = Some(id.clone());
                Step::Host { id, name, arguments }
            }
            Err((code, error)) => Step::Reply(rpc_error(id, code, &error)),
        }
    }

    fn execute(&mut self, method: &str, params: &Json, tool_source: Option<&str>) -> RpcResult<Outcome> {
        match method {
            "initialize" => return self.initialize(params).map(Outcome::Result),
            "ping" => {
                fields(params, Some(&["_meta"]))?;
                return Ok(Outcome::Result(object(Vec::new())));
            }
            "tools/list" | "tools/call" | "prompts/list" | "prompts/get" => {}
            _ => return Err((-32601, "The MCP method is not implemented.".into())),
        }
        if self.lifecycle != Lifecycle::Ready {
            return Err((-32000, "Complete initialize and notifications/initialized first.".into()));
        }
        match method {
            "tools/list" => {
                no_cursor(params)?;
                self.tools_listed = true;
                let mut tools = vec![self.tool.descriptor()];
                tools.extend(self.host_tools.iter().cloned());
                Ok(Outcome::Result(object(vec![("tools", Json::Array(tools))])))
            }
            "tools/call" => self.call(params, tool_source),
            "prompts/list" => {
                no_cursor(params)?;
                Ok(Outcome::Result(object(vec![(
                    "prompts",
                    Json::Array(vec![prompt(self.scope.is_some())]),
                )])))
            }
            "prompts/get" => work(params, self.scope.as_ref()).map(Outcome::Result),
            _ => Err((-32601, "The MCP method is not implemented.".into())),
        }
    }

    fn initialize(&mut self, params: &Json) -> RpcResult<Json> {
        if self.lifecycle != Lifecycle::New {
            return Err((-32600, "This MCP server has already initialized.".into()));
        }
        fields(params, None)?;
        let requested = string(params, "protocolVersion")?;
        fields(required(params, "capabilities")?, None)?;
        let client = required(params, "clientInfo")?;
        fields(client, None)?;
        string(client, "name")?;
        string(client, "version")?;
        // MCP answers with a version the server supports when the requested
        // one is not; the client decides whether it can continue with it.
        let version = VERSIONS.into_iter().find(|version| *version == requested).unwrap_or(VERSIONS[0]);
        self.version = Some(version);
        self.lifecycle = Lifecycle::Initializing;
        Ok(object(vec![
            ("protocolVersion", text(version)),
            ("capabilities", object(vec![("tools", object(Vec::new())), ("prompts", object(Vec::new()))])),
            (
                "serverInfo",
                object(vec![("name", text("desen")), ("version", text(env!("CARGO_PKG_VERSION")))]),
            ),
            ("instructions", text(&self.instructions)),
        ]))
    }

    fn call(&mut self, params: &Json, tool_source: Option<&str>) -> RpcResult<Outcome> {
        if self.pending.is_some() {
            return Err((-32000, "A tool call is still running; wait for its result.".into()));
        }
        fields(params, Some(&["name", "arguments", "_meta"]))?;
        let name = string(params, "name")?;
        let hosted = self.host_tools.iter().any(|tool| tool.get("name") == Some(&text(name)));
        if name != crate::tool::NAME && !hosted {
            return Err((-32602, "Unknown tool; use tools/list to discover the available tools.".into()));
        }
        let empty = object(Vec::new());
        let arguments = params.get("arguments").unwrap_or(&empty);
        if !matches!(arguments, Json::Object(_)) {
            return Err((-32602, "Tool arguments must be a JSON object.".into()));
        }
        if hosted {
            return Ok(Outcome::Host(name.to_string(), arguments.clone()));
        }
        // A refused input is the tool's result, not a malformed CallToolRequest.
        let request = match self.tool.validate(arguments) {
            Ok(request) => request.clone(),
            Err(invalid) => return Ok(Outcome::Result(tool_result(invalid.response()))),
        };
        let source =
            tool_source.ok_or_else(|| (-32603, "The authoring request has no source span.".into()))?;
        Ok(Outcome::Call(request, source.to_string()))
    }
}

enum Outcome {
    Result(Json),
    /// A tool call: its request and that request's original text.
    Call(Json, String),
    /// A call of a host tool: its name and arguments.
    Host(String, Json),
}

/// The prompt `prompts/list` gives; a `bound` server's takes only the
/// designer's request.
fn prompt(bound: bool) -> Json {
    let argument = |name: &str, description: &str, required: bool| {
        object(vec![
            ("name", text(name)),
            ("description", text(description)),
            ("required", Json::Bool(required)),
        ])
    };
    let request = argument("request", "The designer's request, verbatim.", true);
    let (description, arguments) = if bound {
        (
            "Starts Desen design work in the scope the host opened the document with: the guidance of its mode, that exact scope, and the designer's request.",
            vec![request],
        )
    } else {
        (
            "Starts Desen design work: the guidance of its mode, the exact work scope to open with, and the designer's request.",
            vec![
                argument("mode", "The work mode: new, existing or selection.", true),
                request,
                argument(
                    "roots",
                    "The scope's roots, one node identity or page file per line: required for selection, none for existing.",
                    false,
                ),
            ],
        )
    };
    object(vec![
        ("name", text(PROMPT)),
        ("title", text("Desen work")),
        ("description", text(description)),
        ("arguments", Json::Array(arguments)),
    ])
}

/// `prompts/get` of the work prompt, in the `bound` scope when the host
/// opened the session with one.
fn work(params: &Json, bound: Option<&WorkScope>) -> RpcResult<Json> {
    fields(params, Some(&["name", "arguments", "_meta"]))?;
    if string(params, "name")? != PROMPT {
        return Err((-32602, "Unknown prompt; use prompts/list to discover the available prompt.".into()));
    }
    let empty = object(Vec::new());
    let arguments = params.get("arguments").unwrap_or(&empty);
    let (scope, request) = match bound {
        Some(scope) => {
            fields(arguments, Some(&["request"])).map_err(|_| {
                (
                    -32602,
                    "This host opened the document with its own work scope; the prompt takes only `request`."
                        .to_string(),
                )
            })?;
            (scope.clone(), designer_request(arguments)?)
        }
        None => {
            fields(arguments, Some(&["mode", "request", "roots"]))?;
            let mode = string(arguments, "mode")?;
            let mode = ScopeMode::ALL
                .into_iter()
                .find(|known| known.label() == mode)
                .ok_or_else(|| (-32602, "`mode` is `new`, `existing` or `selection`.".to_string()))?;
            let request = designer_request(arguments)?;
            let roots = match arguments.get("roots") {
                None => Vec::new(),
                Some(Json::String(roots)) => {
                    roots.lines().map(str::trim).filter(|root| !root.is_empty()).map(String::from).collect()
                }
                Some(_) => return Err((-32602, "`roots` must be a string.".into())),
            };
            (context::scope(mode, roots).map_err(|message| (-32602, message))?, request)
        }
    };
    let message =
        Work { scope: &scope, page: None, selection: None, request, opened: bound.is_some() }.message();
    Ok(object(vec![
        ("description", text(&format!("Desen work in mode `{}`.", scope.mode.label()))),
        (
            "messages",
            Json::Array(vec![object(vec![
                ("role", text("user")),
                ("content", object(vec![("type", text("text")), ("text", text(&message))])),
            ])]),
        ),
    ]))
}

/// The work prompt's `request`: the designer's words, not empty.
fn designer_request(arguments: &Json) -> RpcResult<&str> {
    let request = string(arguments, "request")?;
    if request.trim().is_empty() {
        return Err((-32602, "`request` is the designer's request; it is empty.".into()));
    }
    Ok(request)
}

/// A tool's result for the authoring `response`: its text, its structured
/// content and whether it is an error. The same for every served version.
pub fn tool_result(response: Json) -> Json {
    let is_error = response.get("ok") != Some(&Json::Bool(true));
    object(vec![
        (
            "content",
            Json::Array(vec![object(vec![("type", text("text")), ("text", text(&response.to_text()))])]),
        ),
        ("structuredContent", response),
        ("isError", Json::Bool(is_error)),
    ])
}

fn no_cursor(params: &Json) -> RpcResult<()> {
    fields(params, Some(&["cursor", "_meta"]))?;
    if params.get("cursor").is_some() {
        return Err((-32602, "This list has no continuation cursor.".into()));
    }
    Ok(())
}

/// Validates the original ID token instead of a rounded f64 serialization.
fn safe_numeric_id(message: &Json, source: &str, spans: &[json::Span]) -> bool {
    if !matches!(message.get("id"), Some(Json::Number(_))) {
        return true;
    }
    let Some(token) = source_at(message, &["id"], source, spans) else { return false };
    let magnitude = token.strip_prefix('-').unwrap_or(token);
    token != "-0"
        && !magnitude.is_empty()
        && magnitude.bytes().all(|byte| byte.is_ascii_digit())
        && magnitude.parse::<u64>().is_ok_and(|value| value <= 9_007_199_254_740_991)
}

/// The original text of the member at `path` of `value`, located through
/// the parser's value spans of `source`. Keeping a request's own bytes
/// avoids normalizing its ID before the session reads it; a host that
/// carries MCP messages inside its own JSON frames them with this.
pub fn source_at<'a>(
    mut value: &Json,
    path: &[&str],
    source: &'a str,
    spans: &[json::Span],
) -> Option<&'a str> {
    let mut spans = spans.iter().peekable();
    for key in path {
        let Json::Object(fields) = value else { return None };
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

fn envelope(message: &Json) -> RpcResult<()> {
    fields(message, Some(&["jsonrpc", "id", "method", "params"])).map_err(|(_, error)| (-32600, error))?;
    if message.get("jsonrpc") != Some(&text("2.0"))
        || !matches!(message.get("method"), Some(Json::String(_)))
        || message.get("id").is_some_and(|id| !matches!(id, Json::String(_) | Json::Number(_)))
    {
        return Err((-32600, "A JSON-RPC 2.0 request or notification is required.".into()));
    }
    Ok(())
}

fn required<'a>(value: &'a Json, key: &str) -> RpcResult<&'a Json> {
    value.get(key).ok_or_else(|| (-32602, format!("`{key}` is required.")))
}

fn string<'a>(value: &'a Json, key: &str) -> RpcResult<&'a str> {
    match required(value, key)? {
        Json::String(value) => Ok(value),
        _ => Err((-32602, format!("`{key}` must be a string."))),
    }
}

fn fields<'a>(value: &'a Json, allowed: Option<&[&str]>) -> RpcResult<&'a [(String, Json)]> {
    let Json::Object(members) = value else {
        return Err((-32602, "A JSON object is required.".into()));
    };
    let mut seen = BTreeSet::new();
    for (name, _) in members {
        if !seen.insert(name) || allowed.is_some_and(|allowed| !allowed.contains(&name.as_str())) {
            return Err((-32602, format!("`{name}` is repeated or is not a supported field.")));
        }
    }
    Ok(members)
}

fn rpc_result(id: Json, result: Json) -> Json {
    object(vec![("jsonrpc", text("2.0")), ("id", id), ("result", result)])
}

fn rpc_error(id: Json, code: i32, message: &str) -> Json {
    object(vec![
        ("jsonrpc", text("2.0")),
        ("id", id),
        ("error", object(vec![("code", Json::Number(f64::from(code))), ("message", text(message))])),
    ])
}
