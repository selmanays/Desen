//! Source lifecycle through the engine's existing shell protocol.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/environment.rs"]
mod test_host;

use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply};
use desen_core::value::Value;
use desen_frame::{
    HttpRequest, Launch, Load, Message, MessageBody, Request, Response, ResponsePart, TickOutput,
};

const MANIFEST: &str =
    "desen 1\n\npackage test/sources\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
const CONTRACT: &str = "data rows(query: text, tag: text?): list<number>\n";
const BINDINGS: &str = r#"{"desen":1,"package":"test/sources","api":"https://example.test","data":{"rows":{"get":"/rows","result":"/data"}}}"#;
const ROOT: &str = "screens/app.dsn#app";

fn start(body: &str, bindings: Option<&str>) -> (Engine, TickOutput) {
    start_with(body, bindings, &[])
}

fn start_with(body: &str, bindings: Option<&str>, extra: &[(&str, &str)]) -> (Engine, TickOutput) {
    start_contract(body, bindings, extra, CONTRACT)
}

fn start_contract(
    body: &str,
    bindings: Option<&str>,
    extra: &[(&str, &str)],
    contract: &str,
) -> (Engine, TickOutput) {
    let page = format!("page work\n\nthing app\n  structure.screen: true\n{body}");
    let archive = Archive::from_entries(
        [("package.dsn", MANIFEST), ("contract.dsn", contract), ("pages/work.dsn", &page)]
            .into_iter()
            .chain(extra.iter().copied())
            .map(|(path, text)| Entry { path: path.into(), bytes: text.as_bytes().to_vec() })
            .collect(),
    )
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let load = Load { archive, hash: None, bindings: bindings.map(|s| s.as_bytes().to_vec()) };
    let Reply::Load(result) = engine.send(Message { t: 0.0, body: MessageBody::Load(load) }) else {
        panic!()
    };
    assert!(result.ok, "{:#?}", result.diagnostics);
    engine.send(Message {
        t: 1.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: test_host::environment(),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    });
    let out = tick(&mut engine, 2.0);
    (engine, out)
}

fn tick(engine: &mut Engine, time: f64) -> TickOutput {
    let Reply::Tick(out) = engine.send(Message { t: time, body: MessageBody::Tick }) else { panic!() };
    *out
}

fn requests(out: &TickOutput) -> Vec<&HttpRequest> {
    out.requests.iter().filter_map(|r| if let Request::Http(r) = r { Some(r) } else { None }).collect()
}

fn response(engine: &mut Engine, id: u64, time: f64, part: ResponsePart) -> TickOutput {
    engine.send(Message { t: time, body: MessageBody::Response(Response { request: id, part }) });
    tick(engine, time)
}

fn state(engine: &mut Engine, name: &str) -> Value {
    engine.state(ROOT, name).unwrap()
}

#[test]
fn a_source_starts_before_local_initializers_and_accepts_one_fragmented_response() {
    let (mut engine, out) = start(
        "  data.binding: { $rows = rows(query: \"a\") }\n  state.local: { $initial: desen::LoadStatus = $rows.status }\n  state.derived: { $alias = $rows, $status = $alias.status, $value = $alias.value, $error = $alias.error }\n",
        Some(BINDINGS),
    );
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(state(&mut engine, "initial"), Value::symbol("loading"));
    assert_eq!(state(&mut engine, "value"), Value::list(Vec::new()));
    let [request] = requests(&out)[..] else { panic!("{:?}", out.requests) };
    assert_eq!(request.url, "https://example.test/rows?query=a");
    let id = request.id;
    response(&mut engine, id, 3.0, ResponsePart::Head { status: 200, headers: Vec::new() });
    response(&mut engine, id, 4.0, ResponsePart::Chunk { bytes: br#"{"data":[1,"#.to_vec() });
    assert_eq!(state(&mut engine, "status"), Value::symbol("loading"));
    response(&mut engine, id, 5.0, ResponsePart::Chunk { bytes: b"2]}".to_vec() });
    let out = response(&mut engine, id, 6.0, ResponsePart::End);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(state(&mut engine, "status"), Value::symbol("ready"));
    assert_eq!(state(&mut engine, "value"), Value::list(vec![Value::Number(1.0), Value::Number(2.0)]));
    assert_eq!(state(&mut engine, "error"), Value::None);
    assert!(requests(&tick(&mut engine, 7.0)).is_empty());
}

#[test]
fn independent_entries_issue_independent_requests_and_shape_failures_are_source_state() {
    let (mut engine, out) = start(
        "  data.binding: { $left = rows(query: \"a\"), $right = rows(query: \"a\") }\n  state.derived: { $leftStatus = $left.status, $leftError = $left.error, $rightStatus = $right.status, $rightValue = $right.value }\n",
        Some(BINDINGS),
    );
    let ids: Vec<_> = requests(&out).iter().map(|r| r.id).collect();
    assert_eq!(ids.len(), 2);
    assert_ne!(ids[0], ids[1]);
    for (id, bytes) in [(ids[0], br#"{"data":["wrong"]}"#.as_slice()), (ids[1], br#"{"data":[]}"#.as_slice())]
    {
        response(&mut engine, id, 3.0, ResponsePart::Head { status: 200, headers: Vec::new() });
        response(&mut engine, id, 4.0, ResponsePart::Chunk { bytes: bytes.to_vec() });
        response(&mut engine, id, 5.0, ResponsePart::End);
    }
    assert_eq!(state(&mut engine, "leftStatus"), Value::symbol("error"));
    let Value::Record(error) = state(&mut engine, "leftError") else { panic!() };
    assert_eq!(error.get("kind"), Some(&Value::symbol("shape")));
    assert_eq!(state(&mut engine, "rightStatus"), Value::symbol("empty"));
    assert_eq!(state(&mut engine, "rightValue"), Value::list(Vec::new()));
}

#[test]
fn unbound_sources_report_errors_without_inventing_a_request() {
    let (mut engine, out) = start(
        "  data.binding: { $rows = rows(query: \"a\") }\n  state.derived: { $status = $rows.status, $error = $rows.error }\n",
        None,
    );
    assert!(requests(&out).is_empty());
    assert_eq!(state(&mut engine, "status"), Value::symbol("error"));
    let Value::Record(error) = state(&mut engine, "error") else { panic!() };
    assert_eq!(error.get("kind"), Some(&Value::symbol("unbound")));
    assert!(out.diagnostics.iter().any(|d| d.code == "R7302"));
}

use desen_core::syntax::document::Package;

fn package(body: &str, extra: &[(&str, &str)]) -> Package {
    let page = format!("page work\n\nthing app\n  structure.screen: true\n{body}");
    let mut files: Vec<_> =
        [("package.dsn", MANIFEST), ("contract.dsn", CONTRACT), ("pages/work.dsn", &page)]
            .into_iter()
            .chain(extra.iter().copied())
            .map(|(name, text)| (name.to_string(), text.as_bytes().to_vec()))
            .collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let (package, diagnostics) = desen_core::syntax::parse_package(&files);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    let package = package.unwrap();
    let diagnostics = desen_core::check::check_package(&package);
    assert!(diagnostics.iter().all(|d| !d.is_error()), "{diagnostics:?}");
    package
}

fn runtime(body: &str, extra: &[(&str, &str)]) -> (Engine, TickOutput) {
    let mut authored = String::from("  geometry.size.width: 800\n  geometry.size.height: 600\n");
    let mut child = 0;
    for line in body.lines() {
        authored.push_str(line);
        authored.push('\n');
        if line.starts_with("  thing ") {
            authored.push_str(&format!("    geometry.position: absolute\n    geometry.position.x: {}\n    geometry.position.y: 10\n    geometry.size.width: 70\n    geometry.size.height: 30\n", child * 90));
            child += 1;
        }
    }
    start_with(&authored, Some(BINDINGS), extra)
}

fn http(result: &TickOutput) -> Vec<HttpRequest> {
    requests(result).into_iter().cloned().collect()
}

fn cancelled(result: &TickOutput, id: u64) -> bool {
    result.requests.contains(&Request::HttpCancel { id })
}

fn read(runtime: &mut Engine, identity: &str, name: &str) -> Value {
    runtime.state(identity, name).unwrap()
}

fn click(runtime: &mut Engine, name: &str) -> TickOutput {
    use desen_frame::{Input, InputKind, Modifiers, Point, PointerInput, PointerPhase, PointerType};
    let thing = runtime.find(&format!("{ROOT}/{name}")).unwrap();
    let bounds = runtime.bounds(thing).unwrap();
    for (id, kind) in [(1, PointerPhase::Down), (2, PointerPhase::Up)] {
        runtime.send(Message {
            t: 10.0,
            body: MessageBody::Input(Input {
                id,
                kind: InputKind::Pointer(PointerInput {
                    kind,
                    pointer: 1,
                    pointer_type: PointerType::Mouse,
                    button: Some(desen_frame::PointerButton::Primary),
                    buttons: Vec::new(),
                    position: Point { x: (bounds.x + 5.0) as f32, y: (bounds.y + 5.0) as f32 },
                    pressure: 0.0,
                    modifiers: Modifiers::default(),
                }),
            }),
        });
    }
    tick(runtime, 10.0)
}

fn answer(runtime: &mut Engine, id: u64, status: u16, bytes: &[u8]) -> TickOutput {
    response(runtime, id, 11.0, ResponsePart::Head { status, headers: Vec::new() });
    response(runtime, id, 11.0, ResponsePart::Chunk { bytes: bytes.to_vec() });
    response(runtime, id, 12.0, ResponsePart::End)
}

#[test]
fn tuple_gating_change_and_stale_answers_preserve_declaration_identity() {
    let (mut runtime, started) = runtime(
        "  data.binding: { $rows = rows(query: $query, tag: $tag) }\n  state.local: { $query: text?, $tag: text? }\n  state.derived: { $status = $rows.status, $value = $rows.value }\n\n  thing begin\n    interaction.pointer.click: set $query = \"a\"\n\n  thing change\n    interaction.pointer.click: set $query = \"b\"\n\n  thing same\n    interaction.pointer.click: set $query = \"b\"\n\n  thing tag\n    interaction.pointer.click: set $tag = \"x\"\n\n  thing clear\n    interaction.pointer.click: set $query = none\n",
        &[],
    );
    assert!(http(&started).is_empty());
    assert_eq!(read(&mut runtime, ROOT, "status"), Value::symbol("empty"));
    let reference = read(&mut runtime, ROOT, "rows");
    let first = http(&click(&mut runtime, "begin")).remove(0);
    assert_eq!(first.url, "https://example.test/rows?query=a");
    let changed = click(&mut runtime, "change");
    assert!(cancelled(&changed, first.id));
    let second = http(&changed).remove(0);
    assert_ne!(first.id, second.id);
    assert!(http(&click(&mut runtime, "same")).is_empty());
    answer(&mut runtime, first.id, 200, br#"{"data":[99]}"#);
    assert_eq!(read(&mut runtime, ROOT, "status"), Value::symbol("loading"));
    answer(&mut runtime, second.id, 200, br#"{"data":[2]}"#);
    assert_eq!(read(&mut runtime, ROOT, "value"), Value::list(vec![Value::Number(2.0)]));
    let tagged = http(&click(&mut runtime, "tag")).remove(0);
    assert_eq!(tagged.url, "https://example.test/rows?query=b&tag=x");
    let cleared = click(&mut runtime, "clear");
    assert!(cancelled(&cleared, tagged.id));
    assert!(http(&cleared).is_empty());
    assert_eq!(read(&mut runtime, ROOT, "status"), Value::symbol("empty"));
    assert_eq!(read(&mut runtime, ROOT, "rows"), reference);
    assert!(tick(&mut runtime, 15.0).diagnostics.is_empty());
}

#[test]
fn reload_preserves_a_successful_base_and_restores_flags_on_failure() {
    let (mut runtime, started) = runtime(
        "  data.binding: { $rows = rows(query: \"a\") }\n  state.derived: { $status = $rows.status, $value = $rows.value, $error = $rows.error, $reloading = $rows.reloading }\n\n  thing refresh\n    interaction.pointer.click: reload $rows\n",
        &[],
    );
    let first = http(&started).remove(0);
    answer(&mut runtime, first.id, 200, br#"{"data":[3]}"#);
    let refresh = http(&click(&mut runtime, "refresh")).remove(0);
    assert_eq!(read(&mut runtime, ROOT, "value"), Value::list(vec![Value::Number(3.0)]));
    assert_eq!(read(&mut runtime, ROOT, "status"), Value::symbol("ready"));
    assert_eq!(read(&mut runtime, ROOT, "reloading"), Value::Boolean(true));
    answer(&mut runtime, refresh.id, 503, br#"{"message":"Offline"}"#);
    assert_eq!(read(&mut runtime, ROOT, "status"), Value::symbol("ready"));
    assert_eq!(read(&mut runtime, ROOT, "value"), Value::list(vec![Value::Number(3.0)]));
    assert_eq!(read(&mut runtime, ROOT, "reloading"), Value::Boolean(false));
    let Value::Record(error) = read(&mut runtime, ROOT, "error") else { panic!() };
    assert_eq!(error.get("code"), Some(&Value::Number(503.0)));
    let replacement = http(&click(&mut runtime, "refresh")).remove(0);
    answer(&mut runtime, replacement.id, 200, br#"{"data":[]}"#);
    assert_eq!(read(&mut runtime, ROOT, "status"), Value::symbol("empty"));
    assert_eq!(read(&mut runtime, ROOT, "error"), Value::None);
    assert!(tick(&mut runtime, 15.0).diagnostics.is_empty());
}

#[test]
fn actual_unmount_cancels_and_remount_ignores_the_previous_generation() {
    let (mut runtime, started) = runtime(
        "  state.local: { $mounted = true }\n\n  thing toggle\n    interaction.pointer.click: toggle $mounted\n\n  thing loader\n    existence.mounted: $mounted\n    data.binding: { $rows = rows(query: \"a\") }\n    state.derived: { $status = $rows.status, $value = $rows.value }\n",
        &[],
    );
    let path = format!("{ROOT}/loader");
    let first = http(&started).remove(0);
    let source = read(&mut runtime, &path, "rows");
    let removed = click(&mut runtime, "toggle");
    assert!(cancelled(&removed, first.id));
    assert!(runtime.find(&path).is_none());
    let second = http(&click(&mut runtime, "toggle")).remove(0);
    assert_ne!(read(&mut runtime, &path, "rows"), source);
    answer(&mut runtime, first.id, 200, br#"{"data":[99]}"#);
    assert_eq!(read(&mut runtime, &path, "status"), Value::symbol("loading"));
    answer(&mut runtime, second.id, 200, br#"{"data":[4]}"#);
    assert_eq!(read(&mut runtime, &path, "value"), Value::list(vec![Value::Number(4.0)]));
    assert!(tick(&mut runtime, 15.0).diagnostics.is_empty());
}

#[test]
fn source_references_pass_through_template_parameters_and_react_to_response() {
    let (mut runtime, started) = runtime(
        "  data.binding: { $rows = rows(query: \"a\") }\n\n  thing reader\n    items: $rows\n    structure.instance: reader\n",
        &[(
            "templates/reader.dsn",
            "thing reader\n  structure.template: true\n  structure.parameters: { $items: source<list<number>> }\n  state.derived: { $count = count($items.value), $status = $items.status }\n",
        )],
    );
    let path = format!("{ROOT}/reader");
    assert_eq!(read(&mut runtime, &path, "count"), Value::Number(0.0));
    let first = http(&started).remove(0);
    answer(&mut runtime, first.id, 200, br#"{"data":[1,2,3]}"#);
    assert_eq!(read(&mut runtime, &path, "count"), Value::Number(3.0));
    assert_eq!(read(&mut runtime, &path, "status"), Value::symbol("ready"));
    assert!(tick(&mut runtime, 15.0).diagnostics.is_empty());
}

#[test]
fn lifecycle_create_changes_arguments_before_the_first_request() {
    let (mut runtime, started) = runtime(
        "  data.binding: { $rows = rows(query: $query) }\n  state.local: { $query = \"before\" }\n  lifecycle.create: set $query = \"after\"\n",
        &[],
    );
    let requests = http(&started);
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].url, "https://example.test/rows?query=after");
    assert!(tick(&mut runtime, 15.0).diagnostics.is_empty());
}

#[test]
fn optimistic_writes_remain_explicitly_unsupported_while_record_fields_work() {
    let package = package(
        "  data.binding: { $rows = rows(query: \"a\") }\n  interaction.pointer.click: set $rows.value = [2]\n",
        &[],
    );
    let unsupported = desen_core::compile::Program::unimplemented(&package);
    assert!(
        unsupported.iter().any(|d| d.code == "R7403" && d.message.contains("Optimistic")),
        "{unsupported:?}"
    );
    let (mut runtime, _) = runtime(
        "  state.local: { $record: { value: list<number> } = { value: [1] } }\n\n  thing edit\n    interaction.pointer.click: set $record.value = [2]\n",
        &[],
    );
    click(&mut runtime, "edit");
    let Value::Record(record) = read(&mut runtime, ROOT, "record") else { panic!() };
    assert_eq!(record.get("value"), Some(&Value::list(vec![Value::Number(2.0)])));
}

#[test]
fn a_failed_action_rolls_back_reload_and_keeps_the_original_request_live() {
    let (mut engine, started) = runtime(
        "  data.binding: { $rows = rows(query: \"a\") }\n  state.local: { $zero = 0, $n = 1 }\n  state.derived: { $value = $rows.value }\n\n  thing fail\n    interaction.pointer.click: [reload $rows, set $n = 1 / $zero]\n",
        &[],
    );
    let first = http(&started).remove(0);
    let failed = click(&mut engine, "fail");
    assert!(http(&failed).is_empty());
    assert!(!cancelled(&failed, first.id));
    assert!(failed.diagnostics.iter().any(|d| d.code == "R7004"), "{:?}", failed.diagnostics);
    answer(&mut engine, first.id, 200, br#"{"data":[7]}"#);
    assert_eq!(read(&mut engine, ROOT, "value"), Value::list(vec![Value::Number(7.0)]));
}

#[test]
fn keyed_reorder_keeps_sources_and_response_can_drive_reconciliation() {
    let (mut engine, started) = runtime(
        "  state.local: { $keys: list<number> = [1, 2] }\n\n  thing reverse\n    interaction.pointer.click: set $keys = [2, 1]\n\n  thing loader\n    structure.each: $keys as $key key $key\n    data.binding: { $rows = rows(query: \"{$key}\") }\n    state.derived: { $value = $rows.value }\n\n    thing result\n      structure.each: $rows.value as $item key $item\n      state.local: { $seen: number = $item }\n",
        &[],
    );
    let requests = http(&started);
    assert_eq!(requests.len(), 2);
    let path = format!("{ROOT}/loader[1]");
    let reference = read(&mut engine, &path, "rows");
    let reordered = click(&mut engine, "reverse");
    assert!(http(&reordered).is_empty());
    assert!(!requests.iter().any(|r| cancelled(&reordered, r.id)));
    assert_eq!(read(&mut engine, &path, "rows"), reference);
    let request = requests.iter().find(|r| r.url.ends_with("query=1")).unwrap();
    answer(&mut engine, request.id, 200, br#"{"data":[8,9]}"#);
    assert_eq!(read(&mut engine, &format!("{path}/result[8]"), "seen"), Value::Number(8.0));
    assert_eq!(read(&mut engine, &format!("{path}/result[9]"), "seen"), Value::Number(9.0));
}

#[test]
fn a_transport_error_finishes_the_source_and_a_gated_reload_does_nothing() {
    let (mut engine, started) = runtime(
        "  data.binding: { $rows = rows(query: $query) }\n  state.local: { $query: text? = \"a\" }\n  state.derived: { $status = $rows.status, $error = $rows.error }\n\n  thing clear\n    interaction.pointer.click: set $query = none\n\n  thing refresh\n    interaction.pointer.click: reload $rows\n",
        &[],
    );
    let id = http(&started).remove(0).id;
    response(&mut engine, id, 3.0, ResponsePart::Error { reason: desen_frame::NetworkFailure::Network });
    assert_eq!(read(&mut engine, ROOT, "status"), Value::symbol("error"));
    let Value::Record(error) = read(&mut engine, ROOT, "error") else { panic!() };
    assert_eq!(error.get("kind"), Some(&Value::symbol("network")));
    click(&mut engine, "clear");
    let refreshed = click(&mut engine, "refresh");
    assert!(http(&refreshed).is_empty());
    assert_eq!(read(&mut engine, ROOT, "status"), Value::symbol("empty"));
    assert_eq!(read(&mut engine, ROOT, "error"), Value::None);
}

#[test]
fn source_argument_failures_keep_the_previous_request_and_value() {
    let (mut engine, started) = runtime(
        "  data.binding: { $rows = rows(query: \"{1 / $divisor}\") }\n  state.local: { $divisor = 1 }\n  state.derived: { $status = $rows.status, $value = $rows.value }\n\n  thing fail\n    interaction.pointer.click: set $divisor = 0\n",
        &[],
    );
    let first = http(&started).remove(0);
    let failed = click(&mut engine, "fail");
    assert!(http(&failed).is_empty());
    assert!(!cancelled(&failed, first.id));
    assert!(failed.diagnostics.iter().any(|d| d.code == "R7004"), "{:?}", failed.diagnostics);
    answer(&mut engine, first.id, 200, br#"{"data":[6]}"#);
    assert_eq!(read(&mut engine, ROOT, "value"), Value::list(vec![Value::Number(6.0)]));
}

#[test]
fn source_references_have_identity_and_cannot_be_forged_from_field_records() {
    let (mut engine, _) = runtime(
        "  data.binding: { $left = rows(query: \"a\"), $right = rows(query: \"a\") }\n  state.derived: { $same = $left == $left, $different = $left == $right }\n",
        &[],
    );
    assert_eq!(read(&mut engine, ROOT, "same"), Value::Boolean(true));
    assert_eq!(read(&mut engine, ROOT, "different"), Value::Boolean(false));
    let types = desen_core::types::engine::EngineTypes::new();
    let value = Value::record(
        [
            ("value".into(), Value::list(Vec::new())),
            ("status".into(), Value::symbol("empty")),
            ("error".into(), Value::None),
            ("more".into(), Value::Boolean(false)),
            ("reloading".into(), Value::Boolean(false)),
            ("paging".into(), Value::Boolean(false)),
        ]
        .into_iter()
        .collect(),
    );
    let ty = desen_core::types::Type::Source(Box::new(desen_core::types::Type::list(
        desen_core::types::Type::Number,
    )));
    assert!(desen_core::eval::convert(value, &ty, &types).is_err());
}

#[test]
fn a_source_response_over_live_cells_rolls_back_and_explicit_reload_recovers() {
    let grow = vec!["set $text = \"{$text}{$text}\""; 20].join(", ");
    let many = vec!["$text"; 94].join(", ");
    let body = format!(
        "  layout.flow: free\n  geometry.size.width: 300\n  geometry.size.height: 100\n  \
         state.local: {{ $text = \"x\", $held: list<text> = [] }}\n  \
         lifecycle.create: [{grow}, set $held = [{many}]]\n  \
         data.binding: {{ $rows = rows(query: \"a\") }}\n  \
         state.derived: {{ $status = $rows.status, $value = $rows.value, $error = $rows.error }}\n  \
         thing retry\n    geometry.position: absolute\n    geometry.position.x: 0\n    geometry.position.y: 0\n    geometry.size.width: 100\n    geometry.size.height: 30\n    \
         interaction.pointer.click: [set $held = [], reload $rows]\n"
    );
    let (mut engine, out) =
        start_contract(&body, Some(BINDINGS), &[], "data rows(query: text, tag: text?): list<text>\n");
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let first = http(&out)[0].id;
    let large = format!("{{\"data\":[\"{}\"]}}", "x".repeat(1_048_576));
    let out = answer(&mut engine, first, 200, large.as_bytes());
    assert!(out.diagnostics.iter().any(|d| d.code == "R7206"), "{:?}", out.diagnostics);
    assert_eq!(state(&mut engine, "status"), Value::symbol("loading"));
    assert_eq!(state(&mut engine, "value"), Value::list(Vec::new()));
    assert_eq!(state(&mut engine, "error"), Value::None);
    // A consumed external response is not replayed after rollback.
    assert!(answer(&mut engine, first, 200, br#"{"data":["late"]}"#).diagnostics.is_empty());
    assert_eq!(state(&mut engine, "status"), Value::symbol("loading"));
    let out = click(&mut engine, "retry");
    let next = http(&out)[0].id;
    assert_ne!(first, next);
    let out = answer(&mut engine, next, 200, br#"{"data":["recovered"]}"#);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(state(&mut engine, "status"), Value::symbol("ready"));
    assert_eq!(state(&mut engine, "value"), Value::list(vec![Value::text("recovered")]));
}
