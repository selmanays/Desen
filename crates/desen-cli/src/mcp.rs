//! MCP 2025-11-25 stdio adapter over one in-memory authoring session.
//! This adapter owns no files, network requests, accounts or credentials.
//! The newer 2026-07-28 discovery/stateless protocol is not advertised.

use std::collections::BTreeSet;
use std::io::{self, BufRead, Write};
use std::process::ExitCode;

use desen_core::authoring::{API_VERSION, MAX_REQUEST_BYTES, Session};
use desen_core::base::json::{self, Json};

pub const USAGE: &str = "desen mcp";
const PROTOCOL: &str = "2025-11-25";
const TOOL: &str = "desen_authoring";
const INSTRUCTIONS: &str = "Call desen_authoring with request {\"api\":1,\"method\":\"capabilities\"} first. \
    The tool forwards the shared Desen authoring API; its method enum comes from that API. \
    Open with {api:1,method:\"open\",files:{\"package.dsn\":\"...\",\"pages/home.dsn\":\"...\"}}. \
    Files are supplied by the client; this server never reads paths or saves files. \
    inspect/check/format/review/outline need only api and method; outline is a bounded summary of pages, \
    templates, collections, types and contract members. subtree takes target, a node identity or .dsn path. \
    options takes query:{name,target?,level?,kind?}. \
    preview/apply take expected_revision from the latest response and commands:[{op,target?,value?,...}]. \
    preview returns a proposal token; apply that exact token with expected_revision and no command fields. \
    Complete free inputs with complete:{query,input,text,expected_revision}. \
    Typed drafts use builder-start:{target,expected_revision}, builder-answer:{builder,choice,text?,expected_revision}, \
    builder-finish:{builder,expected_revision}; include api and method in each request. \
    Copy returned opaque builder/choice/proposal identifiers exactly. Check actual capabilities and errors; \
    unsupported language/runtime features are not promised. Source values can use {\"$desen\":\"...\"}. \
    This process retains one document until stdin closes; it is independent of a running App editor. \
    Revision guards protect only edits routed through this same session. Never send credentials as document content.";

type RpcResult<T> = Result<T, (i32, String)>;

pub fn command(args: &[String]) -> ExitCode {
    if args == ["--help"] {
        println!("usage: {USAGE}\nServe MCP {PROTOCOL} over stdin/stdout; retain one in-memory document.");
        return ExitCode::SUCCESS;
    }
    if !args.is_empty() {
        eprintln!("desen mcp: unexpected arguments\nusage: {USAGE}");
        return ExitCode::from(2);
    }
    match run(io::stdin().lock(), io::stdout().lock()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("desen mcp: {error}");
            ExitCode::FAILURE
        }
    }
}

fn run(mut input: impl BufRead, mut output: impl Write) -> io::Result<()> {
    let mut server = Server::default();
    let mut bytes = Vec::new();
    // The framing budget includes the JSON-RPC envelope. The embedded core
    // request is also checked by Session's own byte-budget entry point.
    while crate::api::read_request(&mut input, &mut bytes, MAX_REQUEST_BYTES)? {
        if let Some(response) = server.handle_bytes(&bytes) {
            output.write_all(response.to_text().as_bytes())?;
            output.write_all(b"\n")?;
            output.flush()?;
        }
    }
    Ok(())
}

#[derive(Default, PartialEq)]
enum Lifecycle {
    #[default]
    New,
    Initializing,
    Ready,
}

#[derive(Default)]
struct Server {
    lifecycle: Lifecycle,
    authoring: Session,
}

impl Server {
    fn handle_bytes(&mut self, bytes: &[u8]) -> Option<Json> {
        if bytes.len() > MAX_REQUEST_BYTES {
            return Some(rpc_error(Json::Null, -32600, "The MCP record exceeds its byte budget."));
        }
        let source = match std::str::from_utf8(bytes) {
            Ok(source) => source,
            Err(error) => return Some(rpc_error(Json::Null, -32700, &error.to_string())),
        };
        match json::parse_with_spans(source, json::MAX_DEPTH) {
            Ok((request, spans)) => {
                if !safe_numeric_id(&request, source, &spans) {
                    return Some(rpc_error(
                        Json::Null,
                        -32600,
                        "A numeric MCP ID must be a signed safe integer without a fraction, exponent or negative zero; use a string for other IDs.",
                    ));
                }
                let tool_source = source_at(&request, &["params", "arguments", "request"], source, &spans);
                self.handle(&request, tool_source)
            }
            Err(error) => Some(rpc_error(Json::Null, -32700, &error.to_string())),
        }
    }

    fn handle(&mut self, request: &Json, tool_source: Option<&str>) -> Option<Json> {
        let id = match request.get("id") {
            Some(Json::String(_) | Json::Number(_)) => request.get("id").cloned().unwrap_or(Json::Null),
            _ => Json::Null,
        };
        if let Err((code, message)) = envelope(request) {
            return Some(rpc_error(id, code, &message));
        }
        let method = string(request, "method").ok()?;
        if request.get("id").is_none() {
            // A notification is never treated as a request, especially not a
            // tool call that could mutate the accepted document.
            if method == "notifications/initialized"
                && self.lifecycle == Lifecycle::Initializing
                && request.get("params").is_none_or(|params| fields(params, Some(&["_meta"])).is_ok())
            {
                self.lifecycle = Lifecycle::Ready;
            }
            return None;
        }
        let empty = object(Vec::new());
        let params = request.get("params").unwrap_or(&empty);
        let result = self.execute(method, params, tool_source);
        Some(match result {
            Ok(result) => object(vec![("jsonrpc", text("2.0")), ("id", id), ("result", result)]),
            Err((code, message)) => rpc_error(id, code, &message),
        })
    }

    fn execute(&mut self, method: &str, params: &Json, tool_source: Option<&str>) -> RpcResult<Json> {
        match method {
            "initialize" => return self.initialize(params),
            "ping" => {
                fields(params, Some(&["_meta"]))?;
                return Ok(object(Vec::new()));
            }
            "tools/list" | "tools/call" => {}
            _ => return Err((-32601, "The MCP method is not implemented.".into())),
        }
        if self.lifecycle != Lifecycle::Ready {
            return Err((-32000, "Complete initialize and notifications/initialized first.".into()));
        }
        match method {
            "tools/list" => {
                fields(params, Some(&["cursor", "_meta"]))?;
                if params.get("cursor").is_some() {
                    return Err((-32602, "This tool list has no continuation cursor.".into()));
                }
                Ok(object(vec![("tools", Json::Array(vec![self.tool()]))]))
            }
            "tools/call" => self.call(params, tool_source),
            _ => Err((-32601, "The MCP method is not implemented.".into())),
        }
    }

    fn initialize(&mut self, params: &Json) -> RpcResult<Json> {
        if self.lifecycle != Lifecycle::New {
            return Err((-32600, "This MCP process has already initialized.".into()));
        }
        fields(params, None)?;
        string(params, "protocolVersion")?;
        fields(required(params, "capabilities")?, None)?;
        let client = required(params, "clientInfo")?;
        fields(client, None)?;
        string(client, "name")?;
        string(client, "version")?;
        // MCP requires our supported version when the requested one is not
        // supported; the client decides whether it can continue with it.
        self.lifecycle = Lifecycle::Initializing;
        Ok(object(vec![
            ("protocolVersion", text(PROTOCOL)),
            ("capabilities", object(vec![("tools", object(Vec::new()))])),
            (
                "serverInfo",
                object(vec![("name", text("desen")), ("version", text(env!("CARGO_PKG_VERSION")))]),
            ),
            ("instructions", text(INSTRUCTIONS)),
        ]))
    }

    fn tool(&mut self) -> Json {
        let capabilities = self.authoring.handle(&object(vec![
            ("api", Json::Number(f64::from(API_VERSION))),
            ("method", text("capabilities")),
        ]));
        let methods = capabilities
            .get("result")
            .and_then(|result| result.get("methods"))
            .cloned()
            .unwrap_or(Json::Array(Vec::new()));
        object(vec![
            ("name", text(TOOL)),
            ("title", text("Desen document authoring")),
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
                                        (
                                            "api",
                                            object(vec![("const", Json::Number(f64::from(API_VERSION)))]),
                                        ),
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

    fn call(&mut self, params: &Json, tool_source: Option<&str>) -> RpcResult<Json> {
        fields(params, Some(&["name", "arguments", "_meta"]))?;
        if string(params, "name")? != TOOL {
            return Err((-32602, "Unknown tool; use tools/list to discover the available tool.".into()));
        }
        let empty = object(Vec::new());
        let arguments = params.get("arguments").unwrap_or(&empty);
        if !matches!(arguments, Json::Object(_)) {
            return Err((-32602, "Tool arguments must be a JSON object.".into()));
        }
        // These are tool-input errors, not malformed CallToolRequest envelopes.
        let validation = fields(arguments, Some(&["request"]))
            .and_then(|_| required(arguments, "request"))
            .and_then(|request| fields(request, None).map(|_| request));
        let response = match validation {
            Ok(_) => {
                let source = tool_source
                    .ok_or_else(|| (-32603, "The authoring request has no source span.".into()))?;
                let encoded = self.authoring.handle_bytes(source.as_bytes());
                json::parse(&encoded)
                    .map_err(|_| (-32603, "The authoring response is not valid JSON.".into()))?
            }
            Err((_, message)) => {
                return Ok(tool_result(object(vec![
                    ("ok", Json::Bool(false)),
                    (
                        "error",
                        object(vec![("code", text("invalid-tool-input")), ("message", text(&message))]),
                    ),
                ])));
            }
        };
        Ok(tool_result(response))
    }
}

fn tool_result(response: Json) -> Json {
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

/// Validate the original ID token instead of a rounded f64 serialization.
fn safe_numeric_id(request: &Json, source: &str, spans: &[json::Span]) -> bool {
    if !matches!(request.get("id"), Some(Json::Number(_))) {
        return true;
    }
    let Some(token) = source_at(request, &["id"], source, spans) else { return false };
    let magnitude = token.strip_prefix('-').unwrap_or(token);
    token != "-0"
        && !magnitude.is_empty()
        && magnitude.bytes().all(|byte| byte.is_ascii_digit())
        && magnitude.parse::<u64>().is_ok_and(|value| value <= 9_007_199_254_740_991)
}

/// Locates a member through the JSON parser's original value spans. Keeping
/// the embedded request's bytes avoids normalizing its ID before core reads it.
fn source_at<'a>(mut value: &Json, path: &[&str], source: &'a str, spans: &[json::Span]) -> Option<&'a str> {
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

fn envelope(request: &Json) -> RpcResult<()> {
    fields(request, Some(&["jsonrpc", "id", "method", "params"]))
        .map_err(|(_, message)| (-32600, message))?;
    if request.get("jsonrpc") != Some(&text("2.0"))
        || !matches!(request.get("method"), Some(Json::String(_)))
        || request.get("id").is_some_and(|id| !matches!(id, Json::String(_) | Json::Number(_)))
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

fn rpc_error(id: Json, code: i32, message: &str) -> Json {
    object(vec![
        ("jsonrpc", text("2.0")),
        ("id", id),
        ("error", object(vec![("code", Json::Number(f64::from(code))), ("message", text(message))])),
    ])
}

fn text(value: &str) -> Json {
    Json::String(value.into())
}

fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(key, value)| (key.into(), value)).collect())
}
