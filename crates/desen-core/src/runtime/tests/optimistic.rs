//! Existing Runtime entry points. Original BASE refuses source admission;
//! packet09 + data-fixes is the actual pre-optimistic semantic prefix.
use super::*;
use crate::compile::Program;
use desen_frame::{Request, Response, ResponsePart};

const BINDINGS: &[u8] = br#"{"desen":1,"package":"test/app","api":"https://api.example.test","data":{"rows":{"get":"/rows"},"count":{"get":"/count"}},"actions":{"change":{"post":"/change","refreshes":["rows"]}}}"#;
const CONTRACT: &str = "type Row key id\n  id: text\n  title: text\n\ndata rows(folder: text): list<Row>\ndata count(): number\naction change(): none\n";
const A: &[u8] = br#"[{"id":"a","title":"A"},{"id":"b","title":"B"}]"#;

fn launch(source: &str) -> Harness {
    let package = package("s", &[("screens/s.dsn", source), ("contract.dsn", CONTRACT)]);
    let unsupported = Program::unimplemented(&package);
    assert!(unsupported.is_empty(), "source capability admission: {unsupported:?}");
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_bindings(&package, Some(BINDINGS));
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1_000.0));
    Harness { rt, host, time: 1_000.0, launched }
}
fn ids(task: &TaskResult) -> Vec<u64> {
    task.effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Request(Request::Http(request)) => Some(request.id),
            _ => None,
        })
        .collect()
}
fn response(h: &mut Harness, request: u64, part: ResponsePart) -> TaskResult {
    h.time += 1.0;
    h.rt.response_task(&mut *h.host, h.time, &Response { request, part })
}
fn answer(h: &mut Harness, request: u64, status: u16, body: &[u8]) -> TaskResult {
    response(h, request, ResponsePart::Head { status, headers: Vec::new() });
    response(h, request, ResponsePart::Chunk { bytes: body.to_vec() });
    response(h, request, ResponsePart::End)
}
fn field(h: &mut Harness, thing: ThingRef, source: &str, name: &str) -> Value {
    let Value::Record(record) = h.source_fields(thing, source) else { panic!("source record") };
    record.get(name).cloned().unwrap_or(Value::None)
}
fn row(id: &str, title: &str) -> Value {
    Value::record(
        [(Rc::from("id"), Value::text(id)), (Rc::from("title"), Value::text(title))].into_iter().collect(),
    )
}

#[test]
fn optimistic_whole_write_after_load_start_survives_that_load_only() {
    let mut h = launch(
        "thing s\n  data.binding: { $counter = count() }\n  interaction.pointer.click: [set $counter.value = 7, reload $counter]\n  interaction.pointer.double-click: set $counter.value = 8\n  interaction.pointer.context: reload $counter\n",
    );
    let s = h.find("screens/s.dsn#s");
    answer(&mut h, 1, 200, b"3");
    let (_, task) = h.click(s);
    assert_eq!(field(&mut h, s, "counter", "value"), Value::Number(7.0));
    assert_eq!(ids(&task), [2]);
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(field(&mut h, s, "counter", "value"), Value::Number(8.0));
    answer(&mut h, 2, 200, b"9");
    assert_eq!(
        field(&mut h, s, "counter", "value"),
        Value::Number(8.0),
        "the changed overlay version was not settled when load 2 began"
    );
    let (_, task) = h.fire(s, "interaction.pointer.context", Payload::none());
    assert_eq!(ids(&task), [3]);
    answer(&mut h, 3, 200, b"10");
    assert_eq!(field(&mut h, s, "counter", "value"), Value::Number(10.0));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn optimistic_key_remove_binds_action_and_coalesces_deferred_reloads() {
    let mut h = launch(
        "thing s\n  state.local: { $h: handle<none>? }\n  data.binding: { $rows = rows(folder: \"inbox\") }\n  interaction.pointer.click: [remove { id: \"a\", title: \"A\" } from $rows.value, set $h = invoke change(), reload $rows]\n  interaction.pointer.context: reload $rows\n",
    );
    let s = h.find("screens/s.dsn#s");
    answer(&mut h, 1, 200, A);
    let (_, task) = h.click(s);
    assert_eq!(field(&mut h, s, "rows", "value"), Value::list(vec![row("b", "B")]));
    assert_eq!(ids(&task), [2], "the action is sent, while full source load waits for it");
    let (_, task) = h.fire(s, "interaction.pointer.context", Payload::none());
    assert!(ids(&task).is_empty(), "repeated reloads coalesce behind the same entry dependency");
    let task = answer(&mut h, 2, 500, b"");
    assert_eq!(ids(&task), [3], "failure is terminal and refreshes joins the already deferred reload");
    assert_eq!(field(&mut h, s, "rows", "value"), Value::list(vec![row("b", "B")]));
    answer(&mut h, 3, 200, A);
    assert_eq!(field(&mut h, s, "rows", "value"), Value::list(vec![row("a", "A"), row("b", "B")]));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn optimistic_gated_insert_moves_with_the_first_bound_argument_tuple() {
    let mut h = launch(
        "thing s\n  state.local: { $folder: text?, $h: handle<none>? }\n  data.binding: { $rows = rows(folder: $folder) }\n  interaction.pointer.click: [add { id: \"local\", title: \"Draft\" } to $rows.value, set $h = invoke change(), set $folder = \"inbox\"]\n",
    );
    let s = h.find("screens/s.dsn#s");
    assert!(ids(&h.launched).is_empty());
    let (_, task) = h.click(s);
    assert_eq!(ids(&task), [1]);
    assert_eq!(field(&mut h, s, "rows", "value"), Value::list(vec![row("local", "Draft")]));
    assert_eq!(field(&mut h, s, "rows", "status"), Value::symbol("ready"));
    let task = answer(&mut h, 1, 200, b"");
    assert_eq!(ids(&task), [2]);
    assert_eq!(field(&mut h, s, "rows", "value"), Value::list(vec![row("local", "Draft")]));
    answer(&mut h, 2, 200, br#"[{"id":"local","title":"Saved"}]"#);
    assert_eq!(field(&mut h, s, "rows", "value"), Value::list(vec![row("local", "Saved")]));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn failed_reload_keeps_the_keyed_overlay_and_explicit_retry_reconciles_it() {
    let mut h = launch(
        "thing s\n  data.binding: { $rows = rows(folder: \"inbox\") }\n  interaction.pointer.click: [set $rows.value[id: \"a\"].title = \"Edited\", add { id: \"c\", title: \"C\" } to $rows.value, reload $rows]\n  interaction.pointer.context: reload $rows\n",
    );
    let s = h.find("screens/s.dsn#s");
    answer(&mut h, 1, 200, A);
    let (_, task) = h.click(s);
    assert_eq!(ids(&task), [2]);
    let expected = Value::list(vec![row("a", "Edited"), row("b", "B"), row("c", "C")]);
    assert_eq!(field(&mut h, s, "rows", "value"), expected);
    response(&mut h, 2, ResponsePart::Error { reason: desen_frame::NetworkFailure::Network });
    assert_eq!(field(&mut h, s, "rows", "value"), expected);
    let (_, task) = h.fire(s, "interaction.pointer.context", Payload::none());
    assert_eq!(ids(&task), [3]);
    answer(&mut h, 3, 200, A);
    assert_eq!(field(&mut h, s, "rows", "value"), Value::list(vec![row("a", "A"), row("b", "B")]));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn optimistic_write_and_action_in_a_failed_handler_roll_back_together() {
    let mut h = launch(
        "thing s\n  state.local: { $h: handle<none>?, $numbers: list<number> = [0] }\n  data.binding: { $rows = rows(folder: \"inbox\") }\n  interaction.pointer.click: [set $rows.value[id: \"a\"].title = \"Lost\", set $h = invoke change(), set $numbers[4] = 1]\n  interaction.pointer.context: reload $rows\n",
    );
    let s = h.find("screens/s.dsn#s");
    answer(&mut h, 1, 200, A);
    let (_, task) = h.click(s);
    assert!(task.effects.is_empty());
    assert_eq!(field(&mut h, s, "rows", "value"), Value::list(vec![row("a", "A"), row("b", "B")]));
    assert_eq!(h.state(s, "h"), Value::None);
    let (_, task) = h.fire(s, "interaction.pointer.context", Payload::none());
    assert_eq!(ids(&task).len(), 1, "a rolled-back action cannot retain an overlay dependency");
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7002")));
}

#[test]
fn optimistic_entries_stay_with_their_bound_tuple_when_arguments_change() {
    let mut h = launch(
        "thing s\n  state.local: { $folder = \"a\" }\n  data.binding: { $rows = rows(folder: $folder) }\n  interaction.pointer.click: set $rows.value = [{ id: \"local\", title: \"A edit\" }]\n  interaction.pointer.double-click: set $folder = \"b\"\n  interaction.pointer.context: set $folder = \"a\"\n",
    );
    let s = h.find("screens/s.dsn#s");
    answer(&mut h, 1, 200, A);
    h.click(s);
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(ids(&task), [2]);
    assert_eq!(field(&mut h, s, "rows", "value"), Value::list(Vec::new()));
    answer(&mut h, 2, 200, br#"[{"id":"b","title":"B tuple"}]"#);
    let (_, task) = h.fire(s, "interaction.pointer.context", Payload::none());
    assert_eq!(ids(&task), [3]);
    assert_eq!(field(&mut h, s, "rows", "value"), Value::list(vec![row("local", "A edit")]));
    answer(&mut h, 3, 200, A);
    assert_eq!(field(&mut h, s, "rows", "value"), Value::list(vec![row("a", "A"), row("b", "B")]));
    assert!(h.diagnostics().is_empty());
}
