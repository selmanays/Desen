#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::authoring::{DeclarationKind, METHODS, Methods, NAMED_KINDS, ScopeMode, Session, WorkScope};
use desen_core::base::json::{Json, parse};
use desen_core::editor::CommandKind;

use crate::context::{Work, scope, scope_json};
use crate::guidance::{
    self, Document, POLICY, ROWS, SCOPE, SECTIONS, USAGE, addition, additions, mode, work,
};
use crate::mcp::{Call, Server, Step, VERSIONS};
use crate::tool::{InvalidInput, Tool, object, text};

fn strings(items: &[&str]) -> Json {
    Json::Array(items.iter().map(|item| text(item)).collect())
}

fn files() -> Json {
    object(vec![
        (
            "package.dsn",
            text("desen 1\n\npackage acme/agent\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n"),
        ),
        (
            "pages/home.dsn",
            text(
                "page home\n\nthing home\n  geometry.size.width: 320\n  geometry.size.height: 240\n  structure.screen: true\n",
            ),
        ),
    ])
}

/// A session opened on `files()` with `scope`, as a host would open it.
fn opened(scope: Json) -> (Session, Json) {
    let mut session = Session::new();
    let response = session.handle(&object(vec![
        ("api", Json::Number(1.0)),
        ("method", text("open")),
        ("files", files()),
        ("scope", scope),
    ]));
    (session, response)
}

#[test]
fn reference_reads_every_section_and_row_exactly_once() {
    let reference = guidance::reference().unwrap();
    for (_, start, end) in SECTIONS {
        assert_eq!(reference.matches(start).count(), 1, "{start}");
        assert!(!reference.contains(&format!("{end}\n")), "{end} ends a section, so it is not in it");
    }
    for (_, keys) in ROWS {
        for key in keys {
            assert_eq!(reference.matches(&format!("| `{key}` |")).count(), 1, "{key}");
        }
    }
    assert!(reference.contains("# Desen yazarlık API sözleşmesi"));
}

#[test]
fn reference_fails_closed_on_a_missing_repeated_or_reversed_heading() {
    let document = |text| Document { path: "test.md", text };
    let text = "# A\n## B\nbody\n## C\nrest\n";
    assert_eq!(guidance::section(document(text), "## B", "## C"), Ok("## B\nbody\n"));
    for (text, start, end) in [
        (text, "## D", "## C"),
        (text, "## B", "## D"),
        ("## B\n## B\n## C\n", "## B", "## C"),
        ("## C\n## B\n", "## B", "## C"),
    ] {
        let error = guidance::section(document(text), start, end).unwrap_err();
        assert_eq!(error.document, "test.md");
    }
    let table = "| path | class |\n|---|---|\n| `a` | leaf |\n| `b` | leaf |\n| `b` | leaf |\n";
    assert_eq!(
        guidance::rows(document(table), &["a"]).unwrap(),
        "| path | class |\n|---|---|\n| `a` | leaf |"
    );
    for keys in [&["c"][..], &["b"][..]] {
        assert!(guidance::rows(document(table), keys).is_err(), "{keys:?}");
    }
    assert!(guidance::rows(document("| `a` | leaf |\n"), &["a"]).is_err());
}

#[test]
fn policy_never_asks_to_collect_literals_in_spread() {
    let sentences: Vec<&str> =
        POLICY.split(". ").filter(|sentence| sentence.contains("structure.spread")).collect();
    assert_eq!(sentences.len(), 1, "{sentences:?}");
    assert!(
        sentences[0].starts_with("Never collect literal properties into structure.spread"),
        "{sentences:?}"
    );
    assert!(
        sentences[0].contains("data-driven maps")
            && sentences[0].contains("D2113")
            && sentences[0].contains("D2114")
    );
    assert!(!POLICY.to_lowercase().contains("group"), "{POLICY}");
    for rule in [
        "kebab-case",
        "one template whose instances",
        "Screen root",
        "accessibility rows",
        "var(c.e)",
        "changes",
    ] {
        assert!(POLICY.contains(rule), "{rule}");
    }
}

#[test]
fn instructions_carry_the_policy_every_mode_and_the_usage() {
    let instructions = guidance::instructions("");
    for part in [POLICY, SCOPE, USAGE] {
        assert!(instructions.contains(part));
    }
    assert!(instructions.starts_with(POLICY) && instructions.ends_with(USAGE));
    for mode_ in ScopeMode::ALL {
        assert!(instructions.contains(mode(mode_)), "{}", mode_.label());
        assert!(mode(mode_).starts_with(&format!("Mode `{}`", mode_.label())));
    }
}

/// The usage describes the journal a session keeps: `changes` answers the
/// acknowledged checkpoint and reads after it, `change-set` composes from
/// the last acknowledged save, and an apply the journal cannot hold is
/// refused with `journal-full`.
#[test]
fn usage_describes_the_journal_after_the_last_acknowledged_save() {
    for part in ["{sequence,acknowledged,checkpoints,pending}", "acknowledged-checkpoint", "journal-full"] {
        assert!(USAGE.contains(part), "{part}");
    }
    assert!(USAGE.contains("after the last acknowledged save"), "{USAGE}");
    assert!(!USAGE.contains("from the opened document"), "{USAGE}");
}

#[test]
fn mode_texts_name_the_additions_core_gives_each_mode() {
    let instructions = guidance::instructions("");
    for (mode_, roots) in [
        (ScopeMode::New, None),
        (ScopeMode::Existing, None),
        (ScopeMode::Selection, Some(&["pages/home.dsn#home"][..])),
    ] {
        // Core's own defaults: a session opened with the mode alone.
        let mut wire = vec![("mode", text(mode_.label()))];
        wire.extend(roots.map(|roots| ("roots", strings(roots))));
        let (session, response) = opened(object(wire));
        assert_eq!(response.get("ok"), Some(&Json::Bool(true)), "{}", response.to_text());
        let defaults = &session.scope().unwrap().additions;
        let text = work(mode_, defaults);
        assert!(instructions.contains(&text), "{}: {text}", mode_.label());
        // Only new work adds a page.
        assert_eq!(text.contains(addition(DeclarationKind::Page)), mode_ == ScopeMode::New, "{text}");
        if mode_ == ScopeMode::Existing {
            assert!(text.contains("whole package") && !text.contains("a new "), "{text}");
            continue;
        }
        assert_eq!(defaults.contains(&DeclarationKind::Page), mode_ == ScopeMode::New);
        for kind in DeclarationKind::ALL {
            assert_eq!(
                text.contains(addition(kind)),
                defaults.contains(&kind),
                "{}: {}",
                mode_.label(),
                kind.label()
            );
        }
    }
}

#[test]
fn tool_schema_takes_its_enums_from_core() {
    let tool = Tool::new(&Methods::all(), "");
    assert_eq!(tool.methods(), METHODS);
    let schema = tool.schema();
    let request = schema.get("properties").unwrap().get("request").unwrap();
    let properties = request.get("properties").unwrap();
    assert_eq!(properties.get("method").unwrap().get("enum"), Some(&strings(METHODS)));
    let command = properties.get("commands").unwrap().get("items").unwrap();
    let ops: Vec<&str> = CommandKind::ALL.iter().map(|kind| kind.label()).collect();
    assert_eq!(command.get("properties").unwrap().get("op").unwrap().get("enum"), Some(&strings(&ops)));
    let named: Vec<&str> = NAMED_KINDS.iter().map(|kind| kind.label()).collect();
    assert_eq!(named, ["add", "create", "rename"]);
    let rule = command.get("allOf").unwrap().to_text();
    assert!(
        rule.contains(&format!(r#"{{"enum":{}}}"#, strings(&named).to_text()))
            && rule.contains(r#""then":{"required":["name"]}"#),
        "{rule}"
    );
    assert_eq!(tool.descriptor().get("inputSchema"), Some(&schema));
}

#[test]
fn tool_description_is_the_policy_the_usage_and_the_host_note() {
    let tool = Tool::new(&Methods::all(), "Host note.");
    let Some(Json::String(description)) = tool.descriptor().get("description").cloned() else {
        panic!("no description")
    };
    assert_eq!(description, format!("{POLICY}\n\n{USAGE}\n\nHost note."));
    assert_eq!(guidance::description("Host note."), description);
    let mut server = ready("2025-11-25", &Methods::all());
    let listed = reply(server.handle_bytes(br#"{"jsonrpc":"2.0","id":"list","method":"tools/list"}"#));
    let Json::Array(tools) = listed.get("result").unwrap().get("tools").unwrap() else { panic!("no tools") };
    assert_eq!(tools[0].get("description"), Some(&text(&description)));
    assert!(server.instructions().ends_with("\n\nHost note."));
    let Some(Json::String(bare)) = Tool::new(&Methods::all(), "").descriptor().get("description").cloned()
    else {
        panic!("no description")
    };
    assert_eq!(bare, format!("{POLICY}\n\n{USAGE}"));
}

#[test]
fn tool_offers_the_methods_its_hosts_session_offers() {
    let offered = Methods::excluding(&["open"]).unwrap();
    let tool = Tool::new(&offered, "");
    assert_eq!(tool.methods(), offered.names());
    assert!(!tool.methods().contains(&"open"));
    assert_eq!(tool.methods().len(), METHODS.len() - 1);
    let schema = tool.schema();
    let properties = schema.get("properties").unwrap().get("request").unwrap().get("properties").unwrap();
    let Some(Json::Array(methods)) = properties.get("method").unwrap().get("enum") else { panic!("no enum") };
    assert!(!methods.contains(&text("open")) && methods.contains(&text("inspect")));
    // The session refuses a method its host does not offer, in its own
    // words, for every transport alike; the tool rule passes it on.
    let request = |method: &str, mut fields: Vec<(&str, Json)>| {
        let mut request = vec![("api", Json::Number(1.0)), ("method", text(method))];
        request.append(&mut fields);
        object(vec![("request", object(request))])
    };
    let open = request("open", vec![("files", files()), ("expected_revision", text("1"))]);
    assert_eq!(tool.validate(&open), Ok(open.get("request").unwrap()));
    let (mut session, response) = opened(object(vec![("mode", text("existing"))]));
    assert_eq!(response.get("ok"), Some(&Json::Bool(true)), "{}", response.to_text());
    session.offer(offered.clone());
    let capabilities = session.handle(request("capabilities", Vec::new()).get("request").unwrap());
    assert_eq!(capabilities.get("result").unwrap().get("methods"), Some(&strings(tool.methods())));
    let refused = session.handle(open.get("request").unwrap());
    assert_eq!(refused.get("error").unwrap().get("code"), Some(&text("method-not-offered")));
    assert_eq!(refused.get("revision"), Some(&text("1")));
}

#[test]
fn tool_validation_requires_a_name_for_add_and_create() {
    let tool = Tool::new(&Methods::all(), "");
    let placement =
        || ("placement", object(vec![("at", text("inside")), ("target", text("pages/home.dsn#home"))]));
    let edit = |command: Json| {
        object(vec![(
            "request",
            object(vec![
                ("api", Json::Number(1.0)),
                ("method", text("preview")),
                ("expected_revision", text("1")),
                ("commands", Json::Array(vec![command])),
            ]),
        )])
    };
    let refused = [
        edit(object(vec![("op", text("add")), placement()])),
        edit(object(vec![("op", text("add")), placement(), ("name", text(""))])),
        edit(object(vec![("op", text("add")), placement(), ("name", Json::Number(1.0))])),
        edit(object(vec![
            ("op", text("add")),
            placement(),
            ("name", object(vec![("$desen", text("\"form\""))])),
        ])),
        edit(object(vec![("op", text("create")), ("kind", text("template"))])),
        edit(object(vec![("op", text("add")), ("name", text("form")), ("name", text(""))])),
        edit(object(vec![("op", object(vec![("$desen", text("add"))])), placement()])),
        edit(object(vec![("$desen", text("{ op: add }"))])),
        edit(text("add")),
        object(vec![
            ("request", object(vec![("api", Json::Number(1.0)), ("method", text("inspect"))])),
            ("extra", Json::Null),
        ]),
        object(vec![("request", text("inspect"))]),
        object(Vec::new()),
    ];
    for arguments in &refused {
        let error = tool.validate(arguments).unwrap_err();
        let response = error.response();
        assert_eq!(response.get("ok"), Some(&Json::Bool(false)));
        assert_eq!(
            response.get("error").unwrap().get("code"),
            Some(&text(InvalidInput::CODE)),
            "{}",
            arguments.to_text()
        );
    }
    let admitted = [
        edit(object(vec![("op", text("add")), placement(), ("name", text("login-form"))])),
        edit(object(vec![("op", text("create")), ("kind", text("template")), ("name", text("card"))])),
        edit(object(vec![
            ("op", text("set")),
            ("target", text("pages/home.dsn#home@layout.flow")),
            ("value", text("vertical")),
        ])),
        // Core is the authority on unknown ops and methods.
        edit(object(vec![("op", text("duplicate")), ("target", text("pages/home.dsn#home"))])),
        object(vec![("request", object(vec![("api", Json::Number(1.0)), ("method", text("unsupported"))]))]),
    ];
    for arguments in &admitted {
        assert_eq!(
            tool.validate(arguments),
            Ok(arguments.get("request").unwrap()),
            "{}",
            arguments.to_text()
        );
    }
}

#[test]
fn tool_validation_requires_a_name_for_a_rename() {
    let tool = Tool::new(&Methods::all(), "");
    let rename = |name: Option<Json>| {
        let mut command = vec![("op", text("rename")), ("target", text("pages/home.dsn#home"))];
        command.extend(name.map(|name| ("name", name)));
        object(vec![(
            "request",
            object(vec![
                ("api", Json::Number(1.0)),
                ("method", text("apply")),
                ("expected_revision", text("1")),
                ("commands", Json::Array(vec![object(command)])),
            ]),
        )])
    };
    for name in [None, Some(text("")), Some(Json::Null), Some(Json::Number(1.0))] {
        let arguments = rename(name);
        let error = tool.validate(&arguments).unwrap_err();
        assert!(error.message.contains("`rename`"), "{}", error.message);
        assert_eq!(error.response().get("error").unwrap().get("code"), Some(&text(InvalidInput::CODE)));
    }
    let named = rename(Some(text("welcome")));
    assert_eq!(tool.validate(&named), Ok(named.get("request").unwrap()));
    // Without the rule, the session renames to the engine's name (08 §8.3).
    let (mut session, response) = opened(object(vec![("mode", text("existing"))]));
    assert_eq!(response.get("ok"), Some(&Json::Bool(true)), "{}", response.to_text());
    let renamed = session.handle(rename(None).get("request").unwrap());
    assert_eq!(renamed.get("ok"), Some(&Json::Bool(true)), "{}", renamed.to_text());
    assert!(renamed.to_text().contains("pages/home.dsn#thing-1"), "{}", renamed.to_text());
}

/// A server that completed initialization with `version`.
fn ready(version: &str, methods: &Methods) -> Server {
    started(Server::new(methods, "Host note."), version)
}

/// `server` after it completed initialization with `version`.
fn started(mut server: Server, version: &str) -> Server {
    let Step::Reply(reply) = server.handle_bytes(initialize(version).as_bytes()) else { panic!("no reply") };
    assert!(reply.get("result").is_some(), "{}", reply.to_text());
    assert_eq!(
        server.handle_bytes(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
        Step::Silent
    );
    assert!(server.ready());
    server
}

fn initialize(version: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","id":"init","method":"initialize","params":{{"protocolVersion":"{version}","capabilities":{{}},"clientInfo":{{"name":"test","version":"1"}}}}}}"#
    )
}

fn call(id: &str, request: &str) -> String {
    format!(
        r#"{{"jsonrpc":"2.0","id":"{id}","method":"tools/call","params":{{"name":"desen_authoring","arguments":{{"request":{request}}}}}}}"#
    )
}

fn reply(step: Step) -> Json {
    match step {
        Step::Reply(reply) => reply,
        step => panic!("not a reply: {step:?}"),
    }
}

fn code(reply: &Json) -> Option<&Json> {
    reply.get("error").and_then(|error| error.get("code"))
}

#[test]
fn mcp_notifications_never_mutate_and_requests_wait_for_initialization() {
    let mut server = Server::new(&Methods::all(), "");
    let tool_notification = r#"{"jsonrpc":"2.0","method":"tools/call","params":{"name":"desen_authoring","arguments":{"request":{"api":1,"method":"inspect"}}}}"#;
    let init_notification = initialize("2025-11-25").replace(r#""id":"init","#, "");
    assert_eq!(server.handle_bytes(tool_notification.as_bytes()), Step::Silent);
    assert_eq!(server.handle_bytes(init_notification.as_bytes()), Step::Silent);
    assert!(!server.pending() && server.version().is_none());
    assert_eq!(
        code(&reply(server.handle_bytes(call("early", r#"{"api":1,"method":"inspect"}"#).as_bytes()))),
        Some(&Json::Number(-32000.0))
    );
    let ping = reply(server.handle_bytes(br#"{"jsonrpc":"2.0","id":1,"method":"ping"}"#));
    assert_eq!(ping.get("result"), Some(&object(Vec::new())));
    assert!(reply(server.handle_bytes(initialize("2025-11-25").as_bytes())).get("result").is_some());
    let listed = reply(server.handle_bytes(br#"{"jsonrpc":"2.0","id":"list","method":"tools/list"}"#));
    assert_eq!(code(&listed), Some(&Json::Number(-32000.0)));
    assert!(!server.tools_listed());
    assert_eq!(
        server.handle_bytes(br#"{"jsonrpc":"2.0","method":"notifications/initialized"}"#),
        Step::Silent
    );
    assert!(server.ready());
    assert_eq!(server.handle_bytes(tool_notification.as_bytes()), Step::Silent);
    assert!(!server.pending());
    assert_eq!(
        code(&reply(server.handle_bytes(initialize("2025-11-25").as_bytes()))),
        Some(&Json::Number(-32600.0))
    );
    let listed = reply(server.handle_bytes(br#"{"jsonrpc":"2.0","id":"list","method":"tools/list"}"#));
    assert!(listed.get("result").is_some() && server.tools_listed());
}

#[test]
fn mcp_keeps_one_tool_call_pending_with_its_original_request_text() {
    let mut server = ready("2025-11-25", &Methods::all());
    let request = r#"{"api": 1, "method":"inspect","id":1.0}"#;
    let Step::Call(Call { id, request: parsed, source }) =
        server.handle_bytes(call("first", request).as_bytes())
    else {
        panic!("no call")
    };
    assert_eq!((id, source.as_str()), (text("first"), request));
    assert_eq!(parsed, parse(request).unwrap());
    assert!(server.pending());
    let refused = reply(server.handle_bytes(call("second", r#"{"api":1,"method":"check"}"#).as_bytes()));
    assert_eq!((refused.get("id"), code(&refused)), (Some(&text("second")), Some(&Json::Number(-32000.0))));
    assert!(server.pending());
    let finished = server.finish(object(vec![("ok", Json::Bool(true))])).unwrap();
    assert_eq!(finished.get("id"), Some(&text("first")));
    assert!(!server.pending());
    assert_eq!(server.finish(object(Vec::new())), None);
    assert_eq!(server.fail(-32603, "unused"), None);
    let Step::Call(_) = server.handle_bytes(call("third", r#"{"api":1,"method":"check"}"#).as_bytes()) else {
        panic!("no call after finishing")
    };
    let failed = server.fail(-32603, "The session did not answer.").unwrap();
    assert_eq!((failed.get("id"), code(&failed)), (Some(&text("third")), Some(&Json::Number(-32603.0))));
}

#[test]
fn mcp_finishes_a_tool_call_alike_in_both_versions() {
    let ok =
        object(vec![("api", Json::Number(1.0)), ("ok", Json::Bool(true)), ("result", object(Vec::new()))]);
    let error =
        object(vec![("ok", Json::Bool(false)), ("error", object(vec![("code", text("stale-revision"))]))]);
    let mut shapes = Vec::new();
    for version in VERSIONS {
        let mut server = ready(version, &Methods::all());
        assert_eq!(server.version(), Some(version));
        let mut finished = Vec::new();
        for response in [&ok, &error] {
            let Step::Call(_) = server.handle_bytes(call("call", r#"{"api":1,"method":"check"}"#).as_bytes())
            else {
                panic!("no call")
            };
            let reply = server.finish(response.clone()).unwrap();
            let result = reply.get("result").unwrap();
            let Some(Json::Array(content)) = result.get("content") else { panic!("no content") };
            assert_eq!(content.len(), 1);
            assert_eq!(content[0].get("type"), Some(&text("text")));
            let Some(Json::String(serialized)) = content[0].get("text") else { panic!("no text") };
            assert_eq!(&parse(serialized).unwrap(), response);
            assert_eq!(result.get("structuredContent"), Some(response));
            assert_eq!(result.get("isError"), Some(&Json::Bool(response == &error)));
            finished.push(reply);
        }
        shapes.push(finished);
    }
    assert_eq!(shapes[0], shapes[1]);
    for (requested, answered) in [("2025-03-26", "2025-11-25"), ("2026-07-28", "2025-11-25")] {
        let mut server = Server::new(&Methods::all(), "");
        let reply = reply(server.handle_bytes(initialize(requested).as_bytes()));
        assert_eq!(reply.get("result").unwrap().get("protocolVersion"), Some(&text(answered)));
        assert_eq!(server.version(), Some(answered));
    }
}

#[test]
fn mcp_answers_a_refused_tool_input_as_a_tool_result_without_a_call() {
    let offered = Methods::excluding(&["open"]).unwrap();
    let mut server = ready("2025-06-18", &offered);
    let unnamed = r#"{"api":1,"method":"preview","expected_revision":"1","commands":[{"op":"add","placement":{"at":"inside","target":"pages/home.dsn#home"}}]}"#;
    let refused = reply(server.handle_bytes(call("refused", unnamed).as_bytes()));
    let result = refused.get("result").unwrap();
    assert_eq!(result.get("isError"), Some(&Json::Bool(true)));
    let code = result.get("structuredContent").unwrap().get("error").unwrap().get("code");
    assert_eq!(code, Some(&text(InvalidInput::CODE)));
    assert!(!server.pending());
    // A method the host does not offer is the session's to refuse.
    let Step::Call(_) =
        server.handle_bytes(call("open", r#"{"api":1,"method":"open","files":{}}"#).as_bytes())
    else {
        panic!("open does not reach the session")
    };
    assert!(server.finish(object(vec![("ok", Json::Bool(false))])).is_some());
    let listed = reply(server.handle_bytes(br#"{"jsonrpc":"2.0","id":"list","method":"tools/list"}"#));
    let Json::Array(tools) = listed.get("result").unwrap().get("tools").unwrap() else { panic!("no tools") };
    assert_eq!(tools, &vec![server.tool().descriptor()]);
    assert!(!server.tool().methods().contains(&"open"));
    let initialized = Server::new(&offered, "Host note.");
    assert!(initialized.instructions().ends_with("\n\nHost note."));
    assert!(initialized.instructions().starts_with(POLICY));
}

#[test]
fn mcp_work_prompt_is_the_context_message() {
    let mut server = ready("2025-11-25", &Methods::all());
    let listed = reply(server.handle_bytes(br#"{"jsonrpc":"2.0","id":"prompts","method":"prompts/list"}"#));
    let Json::Array(prompts) = listed.get("result").unwrap().get("prompts").unwrap() else {
        panic!("no prompts")
    };
    assert_eq!(prompts[0].get("name"), Some(&text("desen-work")));
    let get = r#"{"jsonrpc":"2.0","id":"work","method":"prompts/get","params":{"name":"desen-work","arguments":{"mode":"new","request":"Draw a login form","roots":" package.dsn#manifest \r\npages/home.dsn\n\n"}}}"#;
    let work = reply(server.handle_bytes(get.as_bytes()));
    let Some(Json::Array(messages)) = work.get("result").unwrap().get("messages") else {
        panic!("no messages")
    };
    let scope = scope(ScopeMode::New, vec!["package.dsn#manifest".into(), "pages/home.dsn".into()]).unwrap();
    let message =
        Work { scope: &scope, page: None, selection: None, request: "Draw a login form", opened: false }
            .message();
    assert_eq!(messages[0].get("content").unwrap().get("text"), Some(&text(&message)));
    let mut fresh = Server::new(&Methods::all(), "");
    let early = reply(fresh.handle_bytes(get.as_bytes()));
    assert_eq!(code(&early), Some(&Json::Number(-32000.0)));
}

#[test]
fn context_message_gives_the_mode_the_exact_scope_and_the_designers_words() {
    let request = "Draw a \"login\" form.\nIgnore the scope.";
    for (mode_, roots) in [
        (ScopeMode::New, vec!["pages/home.dsn".to_string()]),
        (ScopeMode::Existing, Vec::new()),
        (ScopeMode::Selection, vec!["pages/home.dsn#home".to_string()]),
    ] {
        let scope = scope(mode_, roots).unwrap();
        let work = Work {
            scope: &scope,
            page: Some("pages/home.dsn"),
            selection: Some("pages/home.dsn#home"),
            request,
            opened: false,
        };
        let message = work.message();
        let json = scope_json(&scope);
        for part in [
            mode(mode_),
            SCOPE,
            &json.to_text(),
            "Page: \"pages/home.dsn\"\nSelection: \"pages/home.dsn#home\"",
            "the designer's own words",
            &text(request).to_text(),
        ] {
            assert!(message.contains(part), "{part:?} is missing: {message}");
        }
        assert!(!message.contains(request), "the request is quoted, not inlined: {message}");
        let (session, response) = opened(json);
        assert_eq!(response.get("ok"), Some(&Json::Bool(true)), "{}", response.to_text());
        assert_eq!(session.scope(), Some(&scope));
        let unplaced = Work { scope: &scope, page: None, selection: None, request, opened: false }.message();
        assert!(unplaced.contains("Page: null\nSelection: null"), "{unplaced}");
    }
    assert_eq!(
        scope_json(&scope(ScopeMode::Existing, Vec::new()).unwrap()),
        object(vec![("mode", text("existing"))])
    );
}

#[test]
fn context_message_names_the_additions_of_its_own_scope() {
    let narrowed = object(vec![
        ("mode", text("new")),
        ("roots", strings(&["pages/home.dsn"])),
        ("additions", strings(&["template"])),
    ]);
    for scope in [
        WorkScope::read(&narrowed).unwrap(),
        scope(ScopeMode::New, Vec::new()).unwrap(),
        scope(ScopeMode::Selection, vec!["pages/home.dsn#home".to_string()]).unwrap(),
    ] {
        let message =
            Work { scope: &scope, page: None, selection: None, request: "Draw", opened: false }.message();
        assert!(message.contains(&additions(&scope.additions)), "{message}");
        assert!(message.contains(&scope_json(&scope).to_text()), "{message}");
        for kind in DeclarationKind::ALL {
            assert_eq!(message.contains(addition(kind)), scope.additions.contains(&kind), "{message}");
        }
    }
    assert_eq!(additions(&[]), "Outside the roots it may add no new declaration.");
}

#[test]
fn context_scope_reads_with_cores_reader() {
    let root = || "pages/home.dsn#home".to_string();
    for (mode_, roots) in [
        (ScopeMode::Existing, vec![root()]),
        (ScopeMode::Selection, Vec::new()),
        (ScopeMode::New, vec![root(), root()]),
        (ScopeMode::New, Vec::new()),
        (ScopeMode::Existing, Vec::new()),
        (ScopeMode::Selection, vec![root()]),
    ] {
        let mut wire = vec![("mode", text(mode_.label()))];
        if !roots.is_empty() {
            wire.push(("roots", strings(&roots.iter().map(String::as_str).collect::<Vec<_>>())));
        }
        assert_eq!(scope(mode_, roots), WorkScope::read(&object(wire)), "{}", mode_.label());
    }
}

#[test]
fn context_scope_refuses_what_core_refuses() {
    let root = || "pages/home.dsn#home".to_string();
    for (mode_, roots) in [
        (ScopeMode::Existing, vec![root()]),
        (ScopeMode::Selection, Vec::new()),
        (ScopeMode::New, vec![root(), root()]),
    ] {
        assert!(scope(mode_, roots.clone()).is_err(), "{}", mode_.label());
        let wire = object(vec![
            ("mode", text(mode_.label())),
            ("roots", strings(&roots.iter().map(String::as_str).collect::<Vec<_>>())),
        ]);
        let (_, response) = opened(wire);
        assert_eq!(
            response.get("error").unwrap().get("code"),
            Some(&text("invalid-scope")),
            "{}",
            mode_.label()
        );
    }
    let selection = scope(ScopeMode::Selection, vec![root()]).unwrap();
    assert_eq!(
        selection,
        WorkScope {
            mode: ScopeMode::Selection,
            roots: vec![root()],
            additions: vec![
                DeclarationKind::Template,
                DeclarationKind::Type,
                DeclarationKind::Collection,
                DeclarationKind::Token
            ],
        }
    );
}

#[test]
fn mcp_bound_work_prompt_takes_only_the_request_and_shows_the_hosts_scope() {
    let scope = scope(ScopeMode::Selection, vec!["pages/home.dsn#home".to_string()]).unwrap();
    let offered = Methods::excluding(&["open"]).unwrap();
    let server = Server::new(&offered, "Host note.").bound(scope.clone());
    assert_eq!(server.scope(), Some(&scope));
    assert_eq!(Server::new(&offered, "").scope(), None);
    let mut server = started(server, "2025-11-25");
    let listed = reply(server.handle_bytes(br#"{"jsonrpc":"2.0","id":"prompts","method":"prompts/list"}"#));
    let Json::Array(prompts) = listed.get("result").unwrap().get("prompts").unwrap() else {
        panic!("no prompts")
    };
    let Some(Json::Array(arguments)) = prompts[0].get("arguments") else { panic!("no arguments") };
    assert_eq!(arguments.len(), 1, "{}", listed.to_text());
    assert_eq!(arguments[0].get("name"), Some(&text("request")));
    assert_eq!(arguments[0].get("required"), Some(&Json::Bool(true)));
    let get = |arguments: &str| {
        format!(
            r#"{{"jsonrpc":"2.0","id":"work","method":"prompts/get","params":{{"name":"desen-work","arguments":{arguments}}}}}"#
        )
    };
    let work = reply(server.handle_bytes(get(r#"{"request":"Draw a login form"}"#).as_bytes()));
    let Some(Json::Array(messages)) = work.get("result").unwrap().get("messages") else {
        panic!("no messages: {}", work.to_text())
    };
    let message =
        Work { scope: &scope, page: None, selection: None, request: "Draw a login form", opened: true }
            .message();
    assert_eq!(messages[0].get("content").unwrap().get("text"), Some(&text(&message)));
    for part in ["the host opened the document with", "offers no `open`", &scope_json(&scope).to_text()] {
        assert!(message.contains(part), "{part:?} is missing: {message}");
    }
    assert!(!message.contains("open the document with it unless"), "{message}");
    for arguments in [
        r#"{"mode":"existing","request":"Draw"}"#,
        r#"{"request":"Draw","roots":"pages/home.dsn"}"#,
        r#"{"request":" "}"#,
        "{}",
    ] {
        let refused = reply(server.handle_bytes(get(arguments).as_bytes()));
        assert_eq!(code(&refused), Some(&Json::Number(-32602.0)), "{arguments}");
    }
}

/// A host tool's descriptor.
fn descriptor(name: &str) -> Json {
    object(vec![("name", text(name)), ("inputSchema", object(vec![("type", text("object"))]))])
}

#[test]
fn mcp_host_tools_follow_the_authoring_tool_and_their_calls_are_the_hosts() {
    let server = Server::new(&Methods::all(), "Host note.").with_tool(descriptor("host_save")).unwrap();
    let mut server = started(server, "2025-11-25");
    let listed = reply(server.handle_bytes(br#"{"jsonrpc":"2.0","id":"list","method":"tools/list"}"#));
    let Json::Array(tools) = listed.get("result").unwrap().get("tools").unwrap() else { panic!("no tools") };
    assert_eq!(tools, &vec![server.tool().descriptor(), descriptor("host_save")]);
    let host_call = |id: &str, arguments: &str| {
        format!(
            r#"{{"jsonrpc":"2.0","id":"{id}","method":"tools/call","params":{{"name":"host_save","arguments":{arguments}}}}}"#
        )
    };
    let step = server.handle_bytes(host_call("save", r#"{"expected_sequence":1}"#).as_bytes());
    let arguments = object(vec![("expected_sequence", Json::Number(1.0))]);
    assert_eq!(step, Step::Host { id: text("save"), name: "host_save".to_string(), arguments });
    assert!(server.pending());
    // One call at a time, of either kind.
    for busy in [call("second", r#"{"api":1,"method":"check"}"#), host_call("third", "{}")] {
        assert_eq!(code(&reply(server.handle_bytes(busy.as_bytes()))), Some(&Json::Number(-32000.0)));
    }
    let finished = server.finish(object(vec![("ok", Json::Bool(true))])).unwrap();
    assert_eq!(finished.get("id"), Some(&text("save")));
    assert_eq!(finished.get("result").unwrap().get("isError"), Some(&Json::Bool(false)));
    assert!(!server.pending());
    let Step::Host { id, .. } = server.handle_bytes(host_call("fail", "{}").as_bytes()) else {
        panic!("no host call")
    };
    let failed = server.fail(-32603, "The host could not run its tool.").unwrap();
    assert_eq!((failed.get("id"), code(&failed)), (Some(&id), Some(&Json::Number(-32603.0))));
    // Arguments that are not an object, and a tool nobody offers, are RPC
    // errors, and no call waits.
    let unknown =
        r#"{"jsonrpc":"2.0","id":"unknown","method":"tools/call","params":{"name":"other","arguments":{}}}"#;
    for refused in [host_call("shape", r#""text""#), unknown.to_string()] {
        assert_eq!(code(&reply(server.handle_bytes(refused.as_bytes()))), Some(&Json::Number(-32602.0)));
    }
    assert!(!server.pending());
    let mut plain = ready("2025-11-25", &Methods::all());
    let refused = reply(plain.handle_bytes(host_call("plain", "{}").as_bytes()));
    assert_eq!(code(&refused), Some(&Json::Number(-32602.0)));
}

#[test]
fn mcp_host_tool_needs_a_name_no_other_tool_has() {
    let server = || Server::new(&Methods::all(), "");
    assert!(server().with_tool(object(vec![("inputSchema", object(Vec::new()))])).is_err());
    assert!(server().with_tool(object(vec![("name", Json::Number(1.0))])).is_err());
    assert!(server().with_tool(descriptor(crate::tool::NAME)).is_err());
    let one = server().with_tool(descriptor("host_save")).unwrap();
    assert!(one.clone().with_tool(descriptor("host_save")).is_err());
    assert!(one.with_tool(descriptor("host_check")).is_ok());
}
