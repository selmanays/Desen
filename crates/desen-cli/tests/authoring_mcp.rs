//! The actual stdio child process retains one shared authoring document.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::Write;
use std::process::{Command, Stdio};

use desen_core::authoring::Session;
use desen_core::base::json::{Json, parse};

fn object(fields: Vec<(&str, Json)>) -> Json {
    Json::Object(fields.into_iter().map(|(name, value)| (name.into(), value)).collect())
}

fn text(value: &str) -> Json {
    Json::String(value.into())
}

fn rpc(id: &str, method: &str, params: Json) -> Json {
    object(vec![("jsonrpc", text("2.0")), ("id", text(id)), ("method", text(method)), ("params", params)])
}

fn initialize(version: &str) -> Json {
    rpc(
        "initialize",
        "initialize",
        object(vec![
            ("protocolVersion", text(version)),
            ("capabilities", object(Vec::new())),
            ("clientInfo", object(vec![("name", text("desen-test")), ("version", text("1"))])),
        ]),
    )
}

fn initialized() -> Json {
    object(vec![("jsonrpc", text("2.0")), ("method", text("notifications/initialized"))])
}

fn authoring(method: &str, mut fields: Vec<(&str, Json)>) -> Json {
    let mut request = vec![("api", Json::Number(1.0)), ("method", text(method))];
    request.append(&mut fields);
    object(request)
}

fn tool(id: &str, request: Json) -> Json {
    rpc(
        id,
        "tools/call",
        object(vec![("name", text("desen_authoring")), ("arguments", object(vec![("request", request)]))]),
    )
}

fn exchange_bytes(input: &[u8]) -> Vec<Json> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_desen"))
        .arg("mcp")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(input).unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    assert!(output.stderr.is_empty(), "{}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8(output.stdout).unwrap().lines().map(|line| parse(line).unwrap()).collect()
}

fn exchange(requests: &[Json]) -> Vec<Json> {
    let mut input = String::new();
    for request in requests {
        input.push_str(&request.to_text());
        input.push('\n');
    }
    exchange_bytes(input.as_bytes())
}

fn result(response: &Json) -> &Json {
    response.get("result").unwrap_or_else(|| panic!("{}", response.to_text()))
}

fn content(response: &Json) -> &Json {
    result(response).get("structuredContent").unwrap()
}

#[test]
fn mcp_negotiates_its_supported_version_and_lists_the_shared_api() {
    let responses = exchange(&[
        rpc("modern-probe", "server/discover", object(Vec::new())),
        initialize("2026-07-28"),
        initialized(),
        rpc("list", "tools/list", object(Vec::new())),
        tool("capabilities", authoring("capabilities", Vec::new())),
    ]);
    assert_eq!(responses.len(), 4);
    assert_eq!(responses[0].get("error").unwrap().get("code"), Some(&Json::Number(-32601.0)));
    assert_eq!(result(&responses[1]).get("protocolVersion"), Some(&text("2025-11-25")));
    let Json::Array(tools) = result(&responses[2]).get("tools").unwrap() else { panic!("no tools") };
    assert_eq!(tools.len(), 1);
    assert_eq!(tools[0].get("name"), Some(&text("desen_authoring")));
    let methods = tools[0]
        .get("inputSchema")
        .unwrap()
        .get("properties")
        .unwrap()
        .get("request")
        .unwrap()
        .get("properties")
        .unwrap()
        .get("method")
        .unwrap()
        .get("enum")
        .unwrap();
    assert_eq!(methods, content(&responses[3]).get("result").unwrap().get("methods").unwrap());
    assert_eq!(responses[3].get("id"), Some(&text("capabilities")));
    assert_eq!(result(&responses[3]).get("isError"), Some(&Json::Bool(false)));
    let Json::Array(blocks) = result(&responses[3]).get("content").unwrap() else { panic!("no text") };
    let Json::String(serialized) = blocks[0].get("text").unwrap() else { panic!("no serialized result") };
    assert_eq!(parse(serialized).unwrap(), *content(&responses[3]));
}

#[test]
fn mcp_initialization_and_notifications_cannot_bypass_session_ownership() {
    let mut notification = tool("discarded", authoring("open", vec![("files", files())]));
    let Json::Object(fields) = &mut notification else { panic!("not an object") };
    fields.retain(|(name, _)| name != "id");
    let responses = exchange(&[
        rpc("early", "tools/list", object(Vec::new())),
        initialized(),
        initialize("2025-11-25"),
        rpc("not-ready", "tools/list", object(Vec::new())),
        initialized(),
        notification,
        tool("inspect", authoring("inspect", Vec::new())),
        initialize("2025-11-25"),
    ]);
    assert_eq!(responses.len(), 5);
    for index in [0, 2] {
        assert_eq!(responses[index].get("error").unwrap().get("code"), Some(&Json::Number(-32000.0)));
    }
    assert_eq!(content(&responses[3]).get("error").unwrap().get("code"), Some(&text("no-document")));
    assert_eq!(result(&responses[3]).get("isError"), Some(&Json::Bool(true)));
    assert_eq!(responses[4].get("error").unwrap().get("code"), Some(&Json::Number(-32600.0)));
}

fn files() -> Json {
    object(vec![
        (
            "package.dsn",
            text("desen 1\n\npackage acme/mcp\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n"),
        ),
        (
            "pages/home.dsn",
            text(
                "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n  content.text.value: \"Original\"\n",
            ),
        ),
    ])
}

fn change(value: &str) -> Json {
    object(vec![
        ("op", text("set")),
        ("target", text("pages/home.dsn#home@content.text.value")),
        ("value", text(value)),
    ])
}

#[test]
fn mcp_preview_and_stale_revision_use_the_same_core_as_direct_authoring() {
    let open = authoring("open", vec![("files", files())]);
    let preview = authoring(
        "preview",
        vec![("expected_revision", text("1")), ("commands", Json::Array(vec![change("Model")]))],
    );
    let apply = authoring("apply", vec![("expected_revision", text("1")), ("proposal", text("p1"))]);
    let stale = authoring(
        "apply",
        vec![("expected_revision", text("1")), ("commands", Json::Array(vec![change("Stale")]))],
    );
    let inspect = authoring("inspect", Vec::new());
    let requests = [open, preview, apply, stale, inspect];
    let mut messages = vec![initialize("2025-11-25"), initialized()];
    messages.extend(
        requests.iter().enumerate().map(|(index, request)| tool(&index.to_string(), request.clone())),
    );
    let responses = exchange(&messages);
    let mut core = Session::new();
    for (request, response) in requests.iter().zip(&responses[1..]) {
        assert_eq!(content(response), &core.handle(request));
    }
    assert_eq!(result(&responses[4]).get("isError"), Some(&Json::Bool(true)));
    assert_eq!(content(&responses[4]).get("error").unwrap().get("code"), Some(&text("stale-revision")));
    assert_eq!(content(&responses[5]).get("revision"), Some(&text("2")));
    assert!(content(&responses[5]).to_text().contains("Model"));
    assert!(!content(&responses[5]).to_text().contains("Stale"));
}

#[test]
fn mcp_distinguishes_rpc_errors_from_tool_execution_errors() {
    let responses = exchange(&[
        initialize("2025-11-25"),
        initialized(),
        rpc("unknown", "tools/call", object(vec![("name", text("unknown"))])),
        rpc(
            "malformed",
            "tools/call",
            object(vec![("name", text("desen_authoring")), ("arguments", text("wrong shape"))]),
        ),
        rpc(
            "input",
            "tools/call",
            object(vec![("name", text("desen_authoring")), ("arguments", object(Vec::new()))]),
        ),
        tool("core-error", authoring("unsupported", Vec::new())),
        rpc("next", "ping", object(Vec::new())),
    ]);
    for index in [1, 2] {
        assert_eq!(responses[index].get("error").unwrap().get("code"), Some(&Json::Number(-32602.0)));
    }
    for index in [3, 4] {
        assert_eq!(result(&responses[index]).get("isError"), Some(&Json::Bool(true)));
    }
    assert_eq!(content(&responses[4]).get("error").unwrap().get("code"), Some(&text("unsupported-method")));
    assert_eq!(result(&responses[5]), &object(Vec::new()));
}

#[test]
fn mcp_recovers_from_parse_and_envelope_errors_without_stdout_noise() {
    let mut bytes = b"invalid\n\xff\n{\"jsonrpc\":\"2.0\",\"id\":true,\"method\":\"ping\"}\n".to_vec();
    bytes.extend_from_slice(rpc("healthy", "ping", object(Vec::new())).to_text().as_bytes());
    let responses = exchange_bytes(&bytes);
    assert_eq!(responses.len(), 4);
    for response in &responses[..2] {
        assert_eq!(response.get("error").unwrap().get("code"), Some(&Json::Number(-32700.0)));
        assert_eq!(response.get("id"), Some(&Json::Null));
    }
    assert_eq!(responses[2].get("error").unwrap().get("code"), Some(&Json::Number(-32600.0)));
    assert_eq!(responses[3].get("id"), Some(&text("healthy")));
    assert_eq!(result(&responses[3]), &object(Vec::new()));
}

#[test]
fn mcp_preserves_safe_ids_and_rejects_numeric_identity_loss() {
    let mut input = String::new();
    let invalid_ids = [
        "9007199254740992",
        "9007199254740993",
        "-9007199254740993",
        "1.5",
        "9007199254740991.1",
        "1e0",
        "1.000000000000000000000000000001",
        "1.000000000000000000000000000001e0",
        "-0",
    ];
    for id in invalid_ids {
        input.push_str(&format!("{{\"jsonrpc\":\"2.0\",\"id\":{id},\"method\":\"ping\"}}\n"));
    }
    // A nested ID must not be confused with the top-level request identity.
    input.push_str(
        "{\"jsonrpc\":\"2.0\",\"params\":{\"_meta\":{\"id\":9007199254740993}},\"method\":\"ping\",\"id\":-9007199254740991}\n",
    );
    input.push_str("{\"jsonrpc\":\"2.0\",\"id\":9007199254740991,\"method\":\"ping\"}\n");
    input.push_str(&rpc("çağrı-😀-e\u{301}", "ping", object(Vec::new())).to_text());
    let responses = exchange_bytes(input.as_bytes());
    assert_eq!(responses.len(), invalid_ids.len() + 3);
    for response in &responses[..invalid_ids.len()] {
        assert_eq!(response.get("id"), Some(&Json::Null));
        assert_eq!(response.get("error").unwrap().get("code"), Some(&Json::Number(-32600.0)));
    }
    for (response, expected) in responses[invalid_ids.len()..].iter().zip([
        Json::Number(-9_007_199_254_740_991.0),
        Json::Number(9_007_199_254_740_991.0),
        text("çağrı-😀-e\u{301}"),
    ]) {
        assert_eq!(response.get("id"), Some(&expected));
        assert_eq!(result(response), &object(Vec::new()));
    }
}

#[test]
fn mcp_preserves_embedded_authoring_id_tokens_before_core_validation() {
    let mut input = format!(
        "{}\n{}\n{}\n",
        initialize("2025-11-25").to_text(),
        initialized().to_text(),
        tool("open", authoring("open", vec![("files", files())])).to_text()
    );
    let invalid_ids = ["9007199254740993", "1.0000000000000001", "1e0", "-0"];
    for id in invalid_ids {
        input.push_str(&r#"{"jsonrpc":"2.0","id":"unsafe-inner","method":"tools/call","params":{"name":"desen_authoring","arguments":{"request":{"api":1,"method":"apply","expected_revision":"1","commands":[{"op":"set","target":"pages/home.dsn#home@geometry.size.width","value":999}],"id":$ID}}}}"#.replace("$ID", id));
        input.push('\n');
    }
    input.push_str(&tool("inspect", authoring("inspect", Vec::new())).to_text());
    input.push('\n');
    input.push_str(r#"{"jsonrpc":"2.0","params":{"name":"desen_authoring","arguments":{"request":{"api":1,"method":"capabilities","i\u0064":9007199254740991}}},"method":"tools/call","id":"safe-inner"}"#);
    let responses = exchange_bytes(input.as_bytes());
    assert_eq!(responses.len(), invalid_ids.len() + 4);
    let revision = content(&responses[1]).get("revision").unwrap();
    for response in &responses[2..2 + invalid_ids.len()] {
        assert_eq!(response.get("id"), Some(&text("unsafe-inner")));
        assert_eq!(result(response).get("isError"), Some(&Json::Bool(true)));
        assert_eq!(content(response).get("id"), Some(&Json::Null));
        assert_eq!(content(response).get("error").unwrap().get("code"), Some(&text("invalid-request")));
        assert_eq!(content(response).get("revision"), Some(revision));
    }
    let inspected = content(&responses[2 + invalid_ids.len()]);
    assert_eq!(inspected.get("revision"), Some(revision));
    let Json::String(source) =
        inspected.get("result").unwrap().get("files").unwrap().get("pages/home.dsn").unwrap()
    else {
        panic!("page source")
    };
    assert!(source.contains("geometry.size.width: 320"));
    assert_eq!(
        content(&responses[3 + invalid_ids.len()]).get("id"),
        Some(&Json::Number(9_007_199_254_740_991.0))
    );
    assert_eq!(result(&responses[3 + invalid_ids.len()]).get("isError"), Some(&Json::Bool(false)));
}

#[test]
fn mcp_command_uses_stdio_and_accepts_no_files_or_server_arguments() {
    let help = Command::new(env!("CARGO_BIN_EXE_desen")).args(["mcp", "--help"]).output().unwrap();
    assert!(help.status.success());
    assert!(String::from_utf8(help.stdout).unwrap().contains("2025-11-25"));
    let invalid = Command::new(env!("CARGO_BIN_EXE_desen")).args(["mcp", "--port", "8000"]).output().unwrap();
    assert_eq!(invalid.status.code(), Some(2));
    assert!(invalid.stdout.is_empty());
}

#[test]
fn mcp_outline_is_the_shared_api_read() {
    let requests = [authoring("open", vec![("files", files())]), authoring("outline", Vec::new())];
    let mut messages = vec![initialize("2025-11-25"), initialized()];
    messages.extend(
        requests.iter().enumerate().map(|(index, request)| tool(&index.to_string(), request.clone())),
    );
    let responses = exchange(&messages);
    let mut core = Session::new();
    for (request, response) in requests.iter().zip(&responses[1..]) {
        assert_eq!(content(response), &core.handle(request));
    }
    assert_eq!(result(&responses[2]).get("isError"), Some(&Json::Bool(false)), "{}", responses[2].to_text());
    let outline = content(&responses[2]).get("result").unwrap();
    assert_eq!(outline.get("manifest").unwrap().get("entry"), Some(&text("home")));
    let Some(Json::Array(pages)) = outline.get("pages") else { panic!("no pages") };
    assert_eq!(pages[0].get("identity"), Some(&text("pages/home.dsn#page:home")));
}

#[test]
fn mcp_changes_is_the_shared_api_journal() {
    let requests = [
        authoring("open", vec![("files", files())]),
        authoring(
            "apply",
            vec![("expected_revision", text("1")), ("commands", Json::Array(vec![change("Model")]))],
        ),
        authoring("changes", Vec::new()),
    ];
    let mut messages = vec![initialize("2025-11-25"), initialized()];
    messages.extend(
        requests.iter().enumerate().map(|(index, request)| tool(&index.to_string(), request.clone())),
    );
    let responses = exchange(&messages);
    let mut core = Session::new();
    for (request, response) in requests.iter().zip(&responses[1..]) {
        assert_eq!(content(response), &core.handle(request));
    }
    assert_eq!(result(&responses[3]).get("isError"), Some(&Json::Bool(false)), "{}", responses[3].to_text());
    let changes = content(&responses[3]).get("result").unwrap();
    let Some(Json::Array(checkpoints)) = changes.get("checkpoints") else { panic!("no checkpoints") };
    assert_eq!(checkpoints.len(), 1);
    assert_eq!(checkpoints[0].get("sequence"), Some(&Json::Number(1.0)));
}

fn add(name: Option<&str>) -> Json {
    let mut fields = vec![
        ("op", text("add")),
        ("placement", object(vec![("at", text("inside")), ("target", text("pages/home.dsn#home"))])),
    ];
    fields.extend(name.map(|name| ("name", text(name))));
    object(fields)
}

fn work(id: &str, name: &str, arguments: Vec<(&str, Json)>) -> Json {
    rpc(id, "prompts/get", object(vec![("name", text(name)), ("arguments", object(arguments))]))
}

#[test]
fn mcp_tool_schema_requires_a_name_for_add_create_and_rename() {
    let responses =
        exchange(&[initialize("2025-11-25"), initialized(), rpc("list", "tools/list", object(Vec::new()))]);
    let Json::Array(tools) = result(&responses[1]).get("tools").unwrap() else { panic!("no tools") };
    let request = tools[0].get("inputSchema").unwrap().get("properties").unwrap().get("request").unwrap();
    let commands = request.get("properties").and_then(|properties| properties.get("commands"));
    assert!(commands.is_some(), "the request schema describes no commands: {}", request.to_text());
    let items = commands.unwrap().get("items").unwrap();
    let properties = items.get("properties").unwrap();
    let Some(Json::Array(ops)) = properties.get("op").unwrap().get("enum") else { panic!("no op enum") };
    for op in ["add", "create", "set", "move", "rename", "delete"] {
        assert!(ops.contains(&text(op)), "{op}: {}", items.to_text());
    }
    assert_eq!(properties.get("name").unwrap().get("minLength"), Some(&Json::Number(1.0)));
    let named = object(vec![
        (
            "if",
            object(vec![
                (
                    "properties",
                    object(vec![(
                        "op",
                        object(vec![(
                            "enum",
                            Json::Array(vec![text("add"), text("create"), text("rename")]),
                        )]),
                    )]),
                ),
                ("required", Json::Array(vec![text("op")])),
            ]),
        ),
        ("then", object(vec![("required", Json::Array(vec![text("name")]))])),
    ]);
    assert_eq!(items.get("allOf"), Some(&Json::Array(vec![named])), "{}", items.to_text());
}

#[test]
fn mcp_refuses_an_unnamed_add_or_create_before_the_session() {
    let edit = |method: &str, command: Json| {
        authoring(method, vec![("expected_revision", text("1")), ("commands", Json::Array(vec![command]))])
    };
    let create = object(vec![("op", text("create")), ("kind", text("template"))]);
    let responses = exchange(&[
        initialize("2025-11-25"),
        initialized(),
        tool("open", authoring("open", vec![("files", files())])),
        tool("preview", edit("preview", add(None))),
        tool("apply", edit("apply", add(None))),
        tool("empty", edit("apply", add(Some("")))),
        tool("create", edit("apply", create)),
        tool("inspect", authoring("inspect", Vec::new())),
        tool("named", edit("preview", add(Some("login-form")))),
    ]);
    for response in &responses[2..6] {
        assert_eq!(result(response).get("isError"), Some(&Json::Bool(true)), "{}", response.to_text());
        assert_eq!(content(response).get("error").unwrap().get("code"), Some(&text("invalid-tool-input")));
    }
    let inspected = content(&responses[6]);
    assert_eq!(inspected.get("revision"), content(&responses[1]).get("revision"));
    assert!(!inspected.to_text().contains("thing-"), "{}", inspected.to_text());
    assert_eq!(result(&responses[7]).get("isError"), Some(&Json::Bool(false)), "{}", responses[7].to_text());
    assert!(content(&responses[7]).to_text().contains("pages/home.dsn#home/login-form"));
}

#[test]
fn mcp_refuses_a_nameless_rename_before_the_session() {
    let rename = |name: Option<&str>| {
        let mut command = vec![("op", text("rename")), ("target", text("pages/home.dsn#home"))];
        command.extend(name.map(|name| ("name", text(name))));
        authoring(
            "apply",
            vec![("expected_revision", text("1")), ("commands", Json::Array(vec![object(command)]))],
        )
    };
    let responses = exchange(&[
        initialize("2025-11-25"),
        initialized(),
        tool("open", authoring("open", vec![("files", files())])),
        tool("nameless", rename(None)),
        tool("inspect", authoring("inspect", Vec::new())),
        tool("named", rename(Some("welcome"))),
    ]);
    let refused = content(&responses[2]);
    let code = refused.get("error").and_then(|error| error.get("code"));
    assert_eq!(code, Some(&text("invalid-tool-input")), "{}", responses[2].to_text());
    assert_eq!(result(&responses[2]).get("isError"), Some(&Json::Bool(true)));
    let (opened, inspected) = (content(&responses[1]), content(&responses[3]));
    assert_eq!(inspected.get("revision"), opened.get("revision"));
    let files = |response: &Json| response.get("result").and_then(|result| result.get("files")).cloned();
    assert_eq!(files(inspected), files(opened));
    assert_eq!(result(&responses[4]).get("isError"), Some(&Json::Bool(false)), "{}", responses[4].to_text());
    assert!(
        content(&responses[4]).to_text().contains("pages/home.dsn#welcome"),
        "{}",
        responses[4].to_text()
    );
}

#[test]
fn mcp_tool_description_carries_the_policy_the_usage_and_the_host_note() {
    let responses =
        exchange(&[initialize("2025-11-25"), initialized(), rpc("list", "tools/list", object(Vec::new()))]);
    let Json::Array(tools) = result(&responses[1]).get("tools").unwrap() else { panic!("no tools") };
    let Some(Json::String(description)) = tools[0].get("description") else { panic!("no description") };
    for phrase in [
        "Author every property as an explicit ontology property row",
        "Never put credentials in a document or a tool request",
        "Call desen_authoring with request",
        "Files are supplied by the client; this server never reads paths or saves files.",
    ] {
        assert!(description.contains(phrase), "{phrase:?} is missing: {description}");
    }
    assert!(description.starts_with("You design in Desen"), "the policy comes first: {description}");
}

#[test]
fn mcp_instructions_state_the_ontology_first_rules_and_the_modes() {
    let responses = exchange(&[initialize("2025-11-25")]);
    let Some(Json::String(instructions)) = result(&responses[0]).get("instructions") else {
        panic!("no instructions")
    };
    for phrase in [
        "kebab-case",
        "Never collect literal properties into structure.spread",
        "one template whose instances",
        "Mode `new`",
        "Mode `existing`",
        "Mode `selection`",
        "The session enforces the work scope",
    ] {
        assert!(instructions.contains(phrase), "{phrase:?} is missing: {instructions}");
    }
}

#[test]
fn mcp_answers_a_supported_requested_version_and_otherwise_its_latest() {
    for (requested, answered) in [
        ("2025-06-18", "2025-06-18"),
        ("2025-11-25", "2025-11-25"),
        ("2025-03-26", "2025-11-25"),
        ("2024-11-05", "2025-11-25"),
    ] {
        let responses = exchange(&[initialize(requested)]);
        assert_eq!(result(&responses[0]).get("protocolVersion"), Some(&text(answered)), "{requested}");
    }
}

#[test]
fn mcp_lists_the_work_prompt_and_its_required_arguments() {
    let responses = exchange(&[
        initialize("2025-11-25"),
        initialized(),
        rpc("prompts", "prompts/list", object(Vec::new())),
        rpc("cursor", "prompts/list", object(vec![("cursor", text("next"))])),
    ]);
    let capabilities = result(&responses[0]).get("capabilities").unwrap();
    assert_eq!(capabilities.get("prompts"), Some(&object(Vec::new())), "{}", capabilities.to_text());
    assert_eq!(capabilities.get("tools"), Some(&object(Vec::new())));
    let Json::Array(prompts) = result(&responses[1]).get("prompts").unwrap() else { panic!("no prompts") };
    assert_eq!(prompts.len(), 1);
    assert_eq!(prompts[0].get("name"), Some(&text("desen-work")));
    let Some(Json::Array(arguments)) = prompts[0].get("arguments") else { panic!("no arguments") };
    let required: Vec<_> = arguments
        .iter()
        .map(|argument| {
            (argument.get("name").unwrap(), argument.get("required").unwrap_or(&Json::Bool(false)))
        })
        .collect();
    assert_eq!(
        required,
        vec![
            (&text("mode"), &Json::Bool(true)),
            (&text("request"), &Json::Bool(true)),
            (&text("roots"), &Json::Bool(false)),
        ]
    );
    assert_eq!(responses[2].get("error").unwrap().get("code"), Some(&Json::Number(-32602.0)));
}

#[test]
fn mcp_work_prompt_gives_the_exact_scope_and_the_designers_request() {
    const REQUEST: &str = "Turn the panel into a \"login\" form.\nKeep the field.";
    let additions = ["template", "type", "collection", "token"].map(text).to_vec();
    let scope = object(vec![
        ("mode", text("selection")),
        ("roots", Json::Array(vec![text("pages/home.dsn#home")])),
        ("additions", Json::Array(additions)),
    ]);
    let responses = exchange(&[
        initialize("2025-11-25"),
        initialized(),
        work(
            "work",
            "desen-work",
            vec![
                ("mode", text("selection")),
                ("request", text(REQUEST)),
                ("roots", text("pages/home.dsn#home\n")),
            ],
        ),
        tool("open", authoring("open", vec![("files", files()), ("scope", scope.clone())])),
    ]);
    assert_eq!(responses[1].get("error"), None, "{}", responses[1].to_text());
    let Some(Json::Array(messages)) = result(&responses[1]).get("messages") else { panic!("no messages") };
    assert_eq!(messages.len(), 1);
    assert_eq!(messages[0].get("role"), Some(&text("user")));
    let Some(Json::String(message)) = messages[0].get("content").unwrap().get("text") else {
        panic!("no text")
    };
    assert!(message.contains(&scope.to_text()), "{message}");
    assert!(message.contains(&text(REQUEST).to_text()), "{message}");
    assert!(message.contains("Mode `selection`"), "{message}");
    assert_eq!(content(&responses[2]).get("result").unwrap().get("scope"), Some(&scope));
}

#[test]
fn mcp_work_prompt_refuses_invalid_arguments() {
    let draw = || ("request", text("Draw a login form"));
    let responses = exchange(&[
        initialize("2025-11-25"),
        initialized(),
        work("mode", "desen-work", vec![("mode", text("everything")), draw()]),
        work("no-mode", "desen-work", vec![draw()]),
        work("no-request", "desen-work", vec![("mode", text("new"))]),
        work("no-roots", "desen-work", vec![("mode", text("selection")), draw()]),
        work(
            "existing-roots",
            "desen-work",
            vec![("mode", text("existing")), draw(), ("roots", text("pages/home.dsn"))],
        ),
        work("repeated-roots", "desen-work", vec![("mode", text("new")), draw(), ("roots", text("a\na"))]),
        work("extra", "desen-work", vec![("mode", text("new")), draw(), ("page", text("pages/home.dsn"))]),
        work("number", "desen-work", vec![("mode", text("new")), ("request", Json::Number(1.0))]),
        work("unknown", "unknown", vec![("mode", text("new")), draw()]),
        work("valid", "desen-work", vec![("mode", text("new")), draw()]),
    ]);
    assert_eq!(responses.len(), 11);
    for response in &responses[1..10] {
        let code = response.get("error").and_then(|error| error.get("code"));
        assert_eq!(code, Some(&Json::Number(-32602.0)), "{}", response.to_text());
    }
    assert!(result(&responses[10]).get("messages").is_some(), "{}", responses[10].to_text());
}
