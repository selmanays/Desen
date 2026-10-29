//! Existing public runtime entry points. BASE refuses source capability
//! before lifecycle assertions; that refusal is NOT behavioral RED evidence.

use super::*;
use crate::compile::Program;
use crate::value::Record;
use desen_frame::{HttpBody, Request, Response, ResponsePart};

const CONTRACT: &str = "data items(folder: text): list<number>\naction change(): none\n";
const BINDINGS: &[u8] = br#"{ "desen": 1, "package": "test/app", "api": "https://api.example.test", "data": { "items": { "get": "/items", "params": { "folder": "query" } } }, "actions": { "change": { "post": "/change", "refreshes": ["items"] } } }"#;
const SOURCE: &str = "thing s\n  state.local: { $folder: text?, $h: handle<none>? }\n  data.binding: { $items = items(folder: $folder) }\n  content.text.value: \"{$items.status}:{$items.reloading}\"\n  interaction.pointer.click: set $folder = \"inbox\"\n  interaction.pointer.double-click: reload $items\n  interaction.pointer.context: set $folder = \"other\"\n  interaction.pointer.move: set $h = invoke change()\n";

fn bound(source: &str) -> Harness {
    let package = package("s", &[("screens/s.dsn", source), ("contract.dsn", CONTRACT)]);
    let unsupported = Program::unimplemented(&package);
    assert!(unsupported.is_empty(), "source capability admission: {unsupported:?}");
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_bindings(&package, Some(BINDINGS));
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1_000.0));
    Harness { rt, host, time: 1_000.0, launched }
}
fn reply(h: &mut Harness, request: u64, part: ResponsePart) -> TaskResult {
    h.time += 16.0;
    h.rt.response_task(&mut *h.host, h.time, &Response { request, part })
}
fn complete(h: &mut Harness, id: u64, status: u16, body: &[u8]) {
    reply(h, id, ResponsePart::Head { status, headers: Vec::new() });
    reply(h, id, ResponsePart::Chunk { bytes: body.to_vec() });
    reply(h, id, ResponsePart::End);
}
fn source(h: &mut Harness, thing: ThingRef) -> Record {
    let Value::Record(fields) = h.source_fields(thing, "items") else { panic!("source record missing") };
    (*fields).clone()
}
fn http_ids(task: &TaskResult) -> Vec<u64> {
    task.effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Request(Request::Http(request)) => Some(request.id),
            _ => None,
        })
        .collect()
}

#[test]
fn source_gate_load_and_reload_preserve_base_and_explicit_retry() {
    let mut h = bound(SOURCE);
    let s = h.find("screens/s.dsn#s");
    assert!(http_ids(&h.launched).is_empty());
    assert_eq!(source(&mut h, s).get("status"), Some(&Value::symbol("empty")));
    let (_, task) = h.click(s);
    assert_eq!(http_ids(&task), [1]);
    let Effect::Request(Request::Http(request)) = &task.effects[0] else { panic!() };
    assert_eq!(request.url, "https://api.example.test/items?folder=inbox");
    assert_eq!(request.body, None::<HttpBody>);
    complete(&mut h, 1, 200, b"[1,2]");
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(http_ids(&task), [2]);
    let fields = source(&mut h, s);
    assert_eq!(fields.get("value"), Some(&Value::list(vec![Value::Number(1.0), Value::Number(2.0)])));
    assert_eq!(fields.get("status"), Some(&Value::symbol("ready")));
    assert_eq!(fields.get("reloading"), Some(&Value::Boolean(true)));
    let task = reply(&mut h, 2, ResponsePart::Error { reason: desen_frame::NetworkFailure::Network });
    assert!(http_ids(&task).is_empty(), "no automatic retry");
    let fields = source(&mut h, s);
    assert_eq!(fields.get("status"), Some(&Value::symbol("ready")));
    assert_eq!(fields.get("reloading"), Some(&Value::Boolean(false)));
    assert!(matches!(fields.get("error"), Some(Value::Record(_))));
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(http_ids(&task), [3]);
    complete(&mut h, 3, 200, b"[]");
    let fields = source(&mut h, s);
    assert_eq!(fields.get("status"), Some(&Value::symbol("empty")));
    assert_eq!(fields.get("error"), Some(&Value::None));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn source_tuple_change_and_reload_cancel_old_ids_and_discard_late_answers() {
    let mut h = bound(SOURCE);
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    let (_, task) = h.fire(s, "interaction.pointer.context", Payload::none());
    assert_eq!(
        task.effects
            .iter()
            .filter_map(|e| match e {
                Effect::Request(Request::HttpCancel { id }) => Some(*id),
                _ => None,
            })
            .collect::<Vec<_>>(),
        [1]
    );
    assert_eq!(http_ids(&task), [2]);
    complete(&mut h, 1, 200, b"[99]");
    assert_eq!(source(&mut h, s).get("status"), Some(&Value::symbol("loading")));
    complete(&mut h, 2, 200, b"[2]");
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(http_ids(&task), [3]);
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(http_ids(&task), [4]);
    assert!(task.effects.contains(&Effect::Request(Request::HttpCancel { id: 3 })));
    complete(&mut h, 3, 200, b"[88]");
    assert_eq!(source(&mut h, s).get("reloading"), Some(&Value::Boolean(true)));
    complete(&mut h, 4, 200, b"[4]");
    assert_eq!(source(&mut h, s).get("value"), Some(&Value::list(vec![Value::Number(4.0)])));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn source_refreshes_on_action_failure_without_sharing_requests() {
    let two = SOURCE.replace(
        "$items = items(folder: $folder)",
        "$items = items(folder: $folder), $other = items(folder: $folder)",
    );
    let mut h = bound(&two);
    let s = h.find("screens/s.dsn#s");
    let (_, task) = h.click(s);
    assert_eq!(http_ids(&task), [1, 2]);
    complete(&mut h, 1, 200, b"[1]");
    complete(&mut h, 2, 200, b"[2]");
    let (_, task) = h.fire(s, "interaction.pointer.move", Payload::none());
    assert_eq!(http_ids(&task), [3]);
    reply(&mut h, 3, ResponsePart::Head { status: 500, headers: Vec::new() });
    let task = reply(&mut h, 3, ResponsePart::End);
    assert_eq!(http_ids(&task), [4, 5]);
    assert_eq!(source(&mut h, s).get("reloading"), Some(&Value::Boolean(true)));
}

#[test]
fn source_reload_in_failed_handler_rolls_back_cancellation_and_request() {
    let design = SOURCE
        .replace(
            "interaction.pointer.double-click: reload $items",
            "interaction.pointer.double-click: [reload $items, set $list[4] = 1]",
        )
        .replace("$h: handle<none>?", "$h: handle<none>?, $list: list<number> = [0]");
    let mut h = bound(&design);
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    complete(&mut h, 1, 200, b"[1]");
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert!(task.effects.is_empty());
    assert_eq!(source(&mut h, s).get("reloading"), Some(&Value::Boolean(false)));
    assert_eq!(source(&mut h, s).get("value"), Some(&Value::list(vec![Value::Number(1.0)])));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7002")));
}

#[test]
fn source_unmount_cancels_pending_request_and_remount_uses_new_id() {
    let design = "thing s\n  state.local: { $shown = true }\n  interaction.pointer.click: toggle $shown\n  thing feed\n    existence.mounted: $shown\n    data.binding: { $items = items(folder: \"inbox\") }\n";
    let mut h = bound(design);
    let root = h.find("screens/s.dsn#s");
    assert_eq!(http_ids(&h.launched), [1]);
    let (_, task) = h.click(root);
    assert!(task.effects.contains(&Effect::Request(Request::HttpCancel { id: 1 })));
    let _ = reply(&mut h, 1, ResponsePart::Head { status: 200, headers: Vec::new() });
    let _ = reply(&mut h, 1, ResponsePart::Chunk { bytes: b"[99]".to_vec() });
    let task = reply(&mut h, 1, ResponsePart::End);
    assert!(task.effects.is_empty());
    let (_, task) = h.click(root);
    assert_eq!(http_ids(&task), [2]);
    complete(&mut h, 2, 200, b"[2]");
    let feed = h.find("screens/s.dsn#s/feed");
    assert_eq!(source(&mut h, feed).get("value"), Some(&Value::list(vec![Value::Number(2.0)])));
    assert!(h.diagnostics().is_empty());
}
