//! Existing Runtime protocol. Semantic preimage: packet10 + packet12;
//! original Git BASE stops at explicit source capability admission.
use super::*;
use desen_frame::{Request, Response, ResponsePart};

const CONTRACT: &str =
    "type Row key id\n  id: text\n  title: text\n\ndata rows(): list<Row>\naction change(): none\n";
const BINDINGS: &[u8] = br#"{"desen":1,"package":"test/app","api":"https://api.example.test","data":{"rows":{"get":"/rows"}},"actions":{"change":{"post":"/change","refreshes":["rows"]}}}"#;
fn launch(source: &str) -> Harness {
    let package = package("s", &[("screens/s.dsn", source), ("contract.dsn", CONTRACT)]);
    assert!(crate::compile::Program::unimplemented(&package).is_empty(), "source capability admission");
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_bindings(&package, Some(BINDINGS));
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1000.0));
    Harness { rt, host, launched, time: 1000.0 }
}
fn row(id: &str) -> Value {
    Value::record(
        [(Rc::from("id"), Value::text(id)), (Rc::from("title"), Value::text(id))].into_iter().collect(),
    )
}
fn rows(h: &mut Harness, s: ThingRef) -> Value {
    let Value::Record(fields) = h.source_fields(s, "rows") else { panic!("source record") };
    fields.get("value").cloned().unwrap_or(Value::None)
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
fn answer(h: &mut Harness, id: u64, status: u16, bytes: &[u8]) -> TaskResult {
    for part in
        [ResponsePart::Head { status, headers: Vec::new() }, ResponsePart::Chunk { bytes: bytes.to_vec() }]
    {
        h.time += 1.0;
        h.rt.response_task(&mut *h.host, h.time, &Response { request: id, part });
    }
    h.time += 1.0;
    h.rt.response_task(&mut *h.host, h.time, &Response { request: id, part: ResponsePart::End })
}

#[test]
fn inserted_anchor_dependencies_keep_a_new_insert_before_an_older_insert() {
    let mut h = launch(
        "thing s\n  state.local: { $h: handle<none>? }\n  data.binding: { $rows = rows() }\n  interaction.pointer.click: [add { id: \"x\", title: \"x\" } to $rows.value at 1, set $h = invoke change()]\n  interaction.pointer.double-click: [add { id: \"y\", title: \"y\" } to $rows.value at 1, reload $rows]\n",
    );
    let s = h.find("screens/s.dsn#s");
    answer(&mut h, 1, 200, br#"[{"id":"a","title":"a"},{"id":"b","title":"b"}]"#);
    let (_, task) = h.click(s);
    assert_eq!(ids(&task), [2]);
    assert_eq!(rows(&mut h, s), Value::list(vec![row("a"), row("x"), row("b")]));
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(
        rows(&mut h, s),
        Value::list(vec![row("a"), row("y"), row("x"), row("b")]),
        "x's new after=y dependency must be replayed after y, before the base b"
    );
    assert!(ids(&task).is_empty(), "changing x's anchor retains its original pending action dependency");
    assert_eq!(ids(&answer(&mut h, 2, 500, b"")), [3]);
    assert_eq!(rows(&mut h, s), Value::list(vec![row("a"), row("y"), row("x"), row("b")]));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn renaming_an_optimistic_insert_keeps_its_pending_action_dependency() {
    let mut h = launch(
        "thing s\n  state.local: { $h: handle<none>? }\n  data.binding: { $rows = rows() }\n  interaction.pointer.click: [add { id: \"x\", title: \"x\" } to $rows.value, set $h = invoke change()]\n  interaction.pointer.double-click: [set $rows.value[id: \"x\"].id = \"y\", reload $rows]\n",
    );
    let s = h.find("screens/s.dsn#s");
    answer(&mut h, 1, 200, b"[]");
    let (_, task) = h.click(s);
    assert_eq!(ids(&task), [2]);
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    let renamed = Value::record(
        [(Rc::from("id"), Value::text("y")), (Rc::from("title"), Value::text("x"))].into_iter().collect(),
    );
    assert_eq!(rows(&mut h, s), Value::list(vec![renamed.clone()]));
    assert!(ids(&task).is_empty(), "the renamed insert must still wait for the action bound to x");
    let task = answer(&mut h, 2, 200, b"");
    assert_eq!(ids(&task), [3], "terminal action releases exactly one deferred reload");
    assert_eq!(rows(&mut h, s), Value::list(vec![renamed]));
    answer(&mut h, 3, 200, b"[]");
    assert_eq!(
        rows(&mut h, s),
        Value::list(Vec::new()),
        "the settled renamed entry retires only after that full load succeeds"
    );
    assert!(h.diagnostics().is_empty());
}
