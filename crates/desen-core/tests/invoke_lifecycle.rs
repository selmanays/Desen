//! Contract action lifecycle through the engine's existing shell protocol.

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
    "desen 1\n\npackage test/actions\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
const CONTRACT: &str =
    "data rows(query: text, tag: text?): list<number>\naction save(value: number): number\n";
const BINDINGS: &str = r#"{"desen":1,"package":"test/actions","api":"https://example.test","data":{"rows":{"get":"/rows","result":"/data"}},"actions":{"save":{"post":"/save","refreshes":["rows"]}}}"#;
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

fn http(result: &TickOutput) -> Vec<HttpRequest> {
    requests(result).into_iter().cloned().collect()
}

fn cancelled(result: &TickOutput, id: u64) -> bool {
    result.requests.contains(&Request::HttpCancel { id })
}

fn answer(runtime: &mut Engine, id: u64, status: u16, bytes: &[u8]) -> TickOutput {
    response(runtime, id, 11.0, ResponsePart::Head { status, headers: Vec::new() });
    response(runtime, id, 11.0, ResponsePart::Chunk { bytes: bytes.to_vec() });
    response(runtime, id, 12.0, ResponsePart::End)
}

#[test]
fn invoke_creates_a_live_handle_before_commit_and_delivers_a_fragmented_response() {
    let (mut engine, out) = start(
        "  state.local: { $saving: handle<number>?, $pending: desen::HandleStatus?, $events: list<number> = [] }\n  \
         state.derived: { $alias = $saving, $status = $alias.status, $result = $alias.result, $id = $alias.id }\n  \
         lifecycle.create: [set $saving = invoke save(value: 7), set $pending = $saving.status]\n  \
         network.response($saving): if event.result != none then add event.result to $events\n",
        Some(BINDINGS),
    );
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(state(&mut engine, "pending"), Value::symbol("pending"));
    assert_eq!(state(&mut engine, "status"), Value::symbol("pending"));
    assert_eq!(state(&mut engine, "id"), Value::text("h1"));
    let request = http(&out).remove(0);
    assert_eq!(request.url, "https://example.test/save");
    assert_eq!(request.method, desen_frame::HttpMethod::Post);
    response(&mut engine, request.id, 3.0, ResponsePart::Head { status: 200, headers: Vec::new() });
    response(&mut engine, request.id, 4.0, ResponsePart::Chunk { bytes: b"4".to_vec() });
    assert_eq!(state(&mut engine, "status"), Value::symbol("pending"));
    response(&mut engine, request.id, 5.0, ResponsePart::Chunk { bytes: b"2".to_vec() });
    response(&mut engine, request.id, 6.0, ResponsePart::End);
    assert_eq!(state(&mut engine, "status"), Value::symbol("success"));
    assert_eq!(state(&mut engine, "result"), Value::Number(42.0));
    assert_eq!(state(&mut engine, "events"), Value::list(vec![Value::Number(42.0)]));
    answer(&mut engine, request.id, 200, b"99");
    assert_eq!(state(&mut engine, "events"), Value::list(vec![Value::Number(42.0)]));
}

#[test]
fn terminal_actions_refresh_each_mounted_source_and_not_required_none_arguments() {
    let (mut engine, out) = start(
        "  state.local: { $missing: text?, $saving: handle<number>? }\n  \
         data.binding: { $one = rows(query: \"one\"), $two = rows(query: \"two\"), $gated = rows(query: $missing) }\n  \
         lifecycle.create: set $saving = invoke save(value: 7)\n",
        Some(BINDINGS),
    );
    let initial = http(&out);
    assert_eq!(initial.len(), 3);
    let action = initial.iter().find(|r| r.url.ends_with("/save")).unwrap();
    let out = answer(&mut engine, action.id, 500, b"{}");
    let refreshed = http(&out);
    assert_eq!(refreshed.len(), 2);
    for old in initial.iter().filter(|r| r.id != action.id) {
        assert!(cancelled(&out, old.id));
        assert!(refreshed.iter().any(|r| r.url == old.url && r.id != old.id));
    }
}

#[test]
fn cancel_is_immediate_its_delivery_follows_the_task_and_same_transaction_never_sends() {
    let (mut engine, out) = start(
        "  state.local: { $saving: handle<number>?, $immediate: desen::HandleStatus?, $steps: list<text> = [] }\n  \
         lifecycle.create: [set $saving = invoke save(value: 7), cancel $saving, set $immediate = $saving.status, add \"body\" to $steps]\n  \
         network.response($saving): add \"response {event.status}\" to $steps\n",
        Some(BINDINGS),
    );
    assert!(out.requests.is_empty(), "{:?}", out.requests);
    assert_eq!(state(&mut engine, "immediate"), Value::symbol("cancelled"));
    assert_eq!(
        state(&mut engine, "steps"),
        Value::list(vec![Value::text("body"), Value::text("response cancelled")])
    );
    let body = "  layout.flow: free\n  geometry.size.width: 300\n  geometry.size.height: 100\n  \
                state.local: { $saving: handle<number>?, $events = 0 }\n  data.binding: { $rows = rows(query: \"one\") }\n  \
                lifecycle.create: set $saving = invoke save(value: 7)\n  network.response($saving): increment $events\n  \
                thing cancel\n    geometry.position: absolute\n    geometry.position.x: 0\n    geometry.position.y: 0\n    geometry.size.width: 100\n    geometry.size.height: 30\n    interaction.pointer.click: cancel $saving\n";
    let (mut engine, out) = start(body, Some(BINDINGS));
    let initial = http(&out);
    let action = initial.iter().find(|r| r.url.ends_with("/save")).unwrap().id;
    let source = initial.iter().find(|r| r.id != action).unwrap().id;
    let out = click(&mut engine, "cancel");
    assert!(cancelled(&out, action));
    assert!(cancelled(&out, source));
    assert_eq!(http(&out).len(), 1);
    assert_eq!(state(&mut engine, "events"), Value::Number(1.0));
    assert!(http(&answer(&mut engine, action, 200, b"99")).is_empty());
    assert_eq!(state(&mut engine, "events"), Value::Number(1.0));
    let out = click(&mut engine, "cancel");
    assert!(http(&out).is_empty() && !out.requests.iter().any(|r| matches!(r, Request::HttpCancel { .. })));
    assert_eq!(state(&mut engine, "events"), Value::Number(1.0));
}

#[test]
fn a_failed_handler_rolls_back_invoke_and_cancel() {
    let (mut engine, out) = start(
        "  state.local: { $saving: handle<number>?, $discarded: handle<number>?, $n = 0 }\n  \
         lifecycle.create: set $saving = invoke save(value: 1)\n  \
         lifecycle.mount: [cancel $saving, set $discarded = invoke save(value: 2), set $n = 1 / 0]\n  \
         state.derived: { $status = $saving.status, $result = $saving.result }\n",
        Some(BINDINGS),
    );
    assert_eq!(http(&out).len(), 1, "{:?}", out.requests);
    assert!(!cancelled(&out, http(&out)[0].id));
    assert_eq!(state(&mut engine, "discarded"), Value::None);
    assert_eq!(state(&mut engine, "status"), Value::symbol("pending"));
    answer(&mut engine, http(&out)[0].id, 200, b"9");
    assert_eq!(state(&mut engine, "result"), Value::Number(9.0));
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

#[test]
fn only_the_first_64_open_actions_send_and_overflow_fails_in_a_follow_up() {
    let (mut engine, out) = start(
        "  state.local: { $handles: list<handle<number>> = [], $inside: desen::HandleStatus? }\n  \
         lifecycle.create: [each range(65) as $i do [let $h = invoke save(value: $i), add $h to $handles], set $inside = $handles[64].status]\n  \
         state.derived: { $first = $handles[0].status, $last = $handles[64].status, $error = $handles[64].error }\n",
        Some(BINDINGS),
    );
    assert_eq!(http(&out).len(), 64);
    assert!(out.diagnostics.iter().any(|d| d.code == "R7208"));
    assert_eq!(state(&mut engine, "inside"), Value::symbol("pending"));
    assert_eq!(state(&mut engine, "first"), Value::symbol("pending"));
    assert_eq!(state(&mut engine, "last"), Value::symbol("error"));
    let Value::Record(error) = state(&mut engine, "error") else { panic!() };
    assert_eq!(error.get("kind"), Some(&Value::symbol("network")));
}

#[test]
fn unmount_does_not_cancel_actions_and_subscriptions_read_the_current_handle() {
    let body = "  layout.flow: free\n  geometry.size.width: 300\n  geometry.size.height: 100\n  \
                state.local: { $shown = true, $saving: handle<number>?, $other: handle<number>?, $events: list<number> = [] }\n  \
                state.derived: { $chosen = $saving, $status = $saving.status }\n  \
                network.response($chosen): if event.result != none then add event.result to $events\n  \
                thing creator\n    existence.mounted: $shown\n    lifecycle.create: [set $saving = invoke save(value: 1), set $other = invoke save(value: 2)]\n  \
                thing switch\n    geometry.position: absolute\n    geometry.position.x: 0\n    geometry.position.y: 0\n    geometry.size.width: 100\n    geometry.size.height: 30\n    \
                interaction.pointer.click: [set $shown = false, set $saving = $other]\n";
    let (mut engine, out) = start(body, Some(BINDINGS));
    let calls = http(&out);
    assert_eq!(calls.len(), 2);
    let out = click(&mut engine, "switch");
    assert!(
        http(&out).is_empty() && !out.requests.iter().any(|r| matches!(r, Request::HttpCancel { .. })),
        "{:?}",
        out.requests
    );
    assert!(engine.find(&format!("{ROOT}/creator")).is_none());
    answer(&mut engine, calls[0].id, 200, b"1");
    assert_eq!(state(&mut engine, "events"), Value::list(Vec::new()));
    answer(&mut engine, calls[1].id, 200, b"2");
    assert_eq!(state(&mut engine, "events"), Value::list(vec![Value::Number(2.0)]));
    assert_eq!(state(&mut engine, "status"), Value::symbol("success"));
}

#[test]
fn unbound_and_shape_failures_are_live_handle_errors() {
    let body = "  state.local: { $saving: handle<number>?, $seen: desen::HandleStatus? }\n  \
                lifecycle.create: set $saving = invoke save(value: 1)\n  \
                network.response($saving): set $seen = event.status\n  \
                state.derived: { $status = $saving.status, $error = $saving.error }\n";
    let (mut engine, out) = start(body, None);
    assert!(out.requests.is_empty());
    assert!(out.diagnostics.iter().any(|d| d.code == "R7302"));
    assert_eq!(state(&mut engine, "seen"), Value::symbol("error"));
    let Value::Record(error) = state(&mut engine, "error") else { panic!() };
    assert_eq!(error.get("kind"), Some(&Value::symbol("unbound")));
    let (mut engine, out) = start(body, Some(BINDINGS));
    let out = answer(&mut engine, http(&out)[0].id, 200, b"\"wrong\"");
    assert!(out.diagnostics.iter().any(|d| d.code == "R7301"));
    assert_eq!(state(&mut engine, "status"), Value::symbol("error"));
    let Value::Record(error) = state(&mut engine, "error") else { panic!() };
    assert_eq!(error.get("kind"), Some(&Value::symbol("shape")));
    let (mut engine, out) = start(body, Some(BINDINGS));
    response(
        &mut engine,
        http(&out)[0].id,
        3.0,
        ResponsePart::Error { reason: desen_frame::NetworkFailure::Network },
    );
    assert_eq!(state(&mut engine, "seen"), Value::symbol("error"));
    let Value::Record(error) = state(&mut engine, "error") else { panic!() };
    assert_eq!(error.get("kind"), Some(&Value::symbol("network")));
}

#[test]
fn a_handle_result_counts_once_while_referenced_and_is_released_with_the_last_reference() {
    let grow = vec!["set $text = \"{$text}{$text}\""; 20].join(", ");
    let many = vec!["$text"; 94].join(", ");
    let body = format!(
        "  layout.flow: free\n  geometry.size.width: 300\n  geometry.size.height: 100\n  \
         state.local: {{ $text = \"x\", $held: list<text> = [], $saving: handle<text>?, $alias: handle<text>? }}\n  \
         lifecycle.create: [{grow}, set $held = [{many}], set $saving = invoke save(value: 1), set $alias = $saving]\n  \
         state.derived: {{ $status = $saving.status, $result = $saving.result }}\n  \
         thing retry\n    geometry.position: absolute\n    geometry.position.x: 0\n    geometry.position.y: 0\n    geometry.size.width: 100\n    geometry.size.height: 30\n    \
         interaction.pointer.click: [set $held[0] = \"x\", cancel $saving, set $saving = invoke save(value: 2), set $alias = $saving]\n  \
         thing clear\n    geometry.position: absolute\n    geometry.position.x: 110\n    geometry.position.y: 0\n    geometry.size.width: 100\n    geometry.size.height: 30\n    \
         interaction.pointer.click: [set $saving = none, set $alias = none, set $held[0] = $text]\n"
    );
    let contract = "data rows(query: text, tag: text?): list<number>\naction save(value: number): text\n";
    let (mut engine, out) = start_contract(&body, Some(BINDINGS), &[], contract);
    let large = format!("\"{}\"", "x".repeat(1_048_576));
    let out = answer(&mut engine, http(&out)[0].id, 200, large.as_bytes());
    assert!(out.diagnostics.iter().any(|d| d.code == "R7206"), "{:?}", out.diagnostics);
    assert_eq!(state(&mut engine, "status"), Value::symbol("pending"));
    assert_eq!(state(&mut engine, "result"), Value::None);
    let out = click(&mut engine, "retry");
    let out = answer(&mut engine, http(&out)[0].id, 200, large.as_bytes());
    assert!(!out.diagnostics.iter().any(|d| d.code == "R7206"), "{:?}", out.diagnostics);
    assert_eq!(state(&mut engine, "status"), Value::symbol("success"));
    let out = click(&mut engine, "clear");
    assert!(!out.diagnostics.iter().any(|d| d.code == "R7206"));
    assert_eq!(state(&mut engine, "saving"), Value::None);
}

#[test]
fn subscription_delivery_is_tree_ordered_with_template_before_instance_and_emits_last() {
    let template = "thing observer\n  structure.template: true\n  structure.parameters: { $h: handle<number>?, $log: bind list<text> }\n  network.response($h): add \"template\" to $log\n";
    let body = "  state.local: { $saving: handle<number>?, $steps: list<text> = [] }\n  \
                events.custom: [done]\n  events.on.done: add \"emit\" to $steps\n  \
                lifecycle.create: set $saving = invoke save(value: 1)\n  \
                network.response($saving): [add \"root\" to $steps, emit done]\n  \
                thing first\n    h: $saving\n    log: $steps\n    structure.instance: observer\n    network.response($saving): add \"instance\" to $steps\n  \
                thing last\n    network.response($saving): add \"last\" to $steps\n";
    let (mut engine, out) = start_with(body, Some(BINDINGS), &[("templates/observer.dsn", template)]);
    answer(&mut engine, http(&out)[0].id, 200, b"3");
    assert_eq!(
        state(&mut engine, "steps"),
        Value::list(["root", "template", "instance", "last", "emit"].into_iter().map(Value::text).collect())
    );
}

#[test]
fn a_nonencodable_argument_errors_at_commit_and_never_sends() {
    let body = "  state.local: { $saving: handle<none>?, $inside: desen::HandleStatus?, $seen: desen::HandleStatus? }\n  \
                state.derived: { $error = $saving.error }\n  \
                lifecycle.create: [set $saving = invoke save(value: 10%), set $inside = $saving.status]\n  \
                network.response($saving): set $seen = event.status\n";
    let (mut engine, out) = start_contract(
        body,
        Some(BINDINGS),
        &[],
        "data rows(query: text, tag: text?): list<number>\naction save(value: length): none\n",
    );
    assert!(http(&out).is_empty());
    assert!(out.diagnostics.iter().any(|d| d.code == "R7301"));
    assert_eq!(state(&mut engine, "inside"), Value::symbol("pending"));
    assert_eq!(state(&mut engine, "seen"), Value::symbol("error"));
    let Value::Record(error) = state(&mut engine, "error") else { panic!() };
    assert_eq!(error.get("kind"), Some(&Value::symbol("shape")));
}

#[test]
fn only_real_handle_references_cast_and_identity_does_not_equal_fields() {
    let (mut engine, out) = start(
        "  state.local: { $one: handle<number>?, $two: handle<number>?, $alias: handle<number>? }\n  \
         lifecycle.create: [set $one = invoke save(value: 1), set $two = invoke save(value: 1), set $alias = $one]\n",
        Some(BINDINGS),
    );
    assert_eq!(http(&out).len(), 2);
    assert_eq!(state(&mut engine, "one"), state(&mut engine, "alias"));
    assert_ne!(state(&mut engine, "one"), state(&mut engine, "two"));
    let ty = desen_core::types::Type::Handle(Box::new(desen_core::types::Type::Number));
    let types = desen_core::check::engine_types();
    assert!(desen_core::eval::convert(state(&mut engine, "one"), &ty, &types).is_ok());
    let fake = Value::record(
        [
            ("id", Value::text("h1")),
            ("status", Value::symbol("pending")),
            ("result", Value::None),
            ("error", Value::None),
            ("last", Value::None),
            ("progress", Value::None),
        ]
        .into_iter()
        .map(|(k, v)| (std::rc::Rc::from(k), v))
        .collect(),
    );
    assert!(desen_core::eval::convert(fake, &ty, &types).is_err());
}
