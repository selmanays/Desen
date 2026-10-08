use super::*;
use desen_frame::Request;
use desen_frame::message::{DataPart, DataReply, File, ReplyValue};

fn run(source: &str) -> Harness {
    Harness::launch(&package("s", &[("screens/s.dsn", source)]))
}

fn file(name: &str, bytes: &[u8]) -> ReplyValue {
    ReplyValue::File(File {
        reference: 1,
        name: name.to_string(),
        mime_type: "text/plain".to_string(),
        size: bytes.len() as u64,
        bytes: Some(bytes.to_vec()),
    })
}

fn reply(h: &mut Harness, request: u64, part: DataPart) -> TaskResult {
    h.time += 16.0;
    h.rt.data_task(&mut *h.host, h.time, &DataReply { request, part })
}

#[test]
fn file_request_arguments_live_fields_and_terminal_delivery() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: set $h = invoke system.file.open(multiple: true, accept: [\".dsn\"])\n  network.response($h): [set $seen = event.status, set $files = event.result ?? [], increment $responses]\n  content.text.value: \"{$h.id}:{$h.status}\"\n  state.local: { $h: handle<list<file>>?, $seen: symbol = pending, $files: list<file> = [], $responses = 0 }\n",
    );
    let s = h.find("screens/s.dsn#s");
    let (_, task) = h.click(s);
    assert_eq!(
        task.effects,
        [Effect::Request(Request::FileOpen { id: 1, multiple: true, accept: vec![".dsn".to_string()] })]
    );
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("h1:pending"));
    reply(&mut h, 1, DataPart::End { value: ReplyValue::List(vec![file("one.dsn", b"thing one\n")]) });
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("h1:success"));
    assert_eq!(h.state(s, "seen"), Value::symbol("success"));
    let Value::List(files) = h.state(s, "files") else { panic!() };
    let Value::File(file) = &files[0] else { panic!() };
    assert_eq!(file.name(), "one.dsn");
    assert_eq!(file.bytes(), b"thing one\n");
    reply(&mut h, 1, DataPart::Cancelled);
    assert_eq!(h.state(s, "responses"), Value::Number(1.0));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn directory_request_delivers_relative_file_map() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: set $h = invoke system.directory.open()\n  network.response($h): set $files = event.result ?? {}\n  state.local: { $h: handle<map<file>>?, $files: map<file> = {} }\n",
    );
    let s = h.find("screens/s.dsn#s");
    let (_, task) = h.click(s);
    assert_eq!(task.effects, [Effect::Request(Request::DirectoryOpen { id: 1 })]);
    reply(
        &mut h,
        1,
        DataPart::End {
            value: ReplyValue::Record(vec![("screens/one.dsn".to_string(), file("one.dsn", b"thing one\n"))]),
        },
    );
    let Value::Record(files) = h.state(s, "files") else { panic!() };
    assert!(matches!(files.get("screens/one.dsn"), Some(Value::File(_))));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn gesture_denial_is_a_follow_up_with_pending_visible_first() {
    let mut h = run(
        "thing s\n  lifecycle.mount: [set $h = invoke system.directory.open(), set $before = $h.status]\n  network.response($h): set $error = event.error.kind ?? \"\"\n  state.local: { $h: handle<map<file>>?, $before: symbol = success, $error: symbol | text = \"\" }\n",
    );
    let s = h.find("screens/s.dsn#s");
    assert!(h.launched.effects.is_empty());
    assert_eq!(h.state(s, "before"), Value::symbol("pending"));
    assert_eq!(h.state(s, "error"), Value::symbol("denied"));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7102")));
}

#[test]
fn same_transaction_cancel_suppresses_request_and_delivers_once() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: [set $h = invoke system.directory.open(), cancel $h, set $now = $h.status]\n  network.response($h): [set $seen = event.status, increment $responses]\n  state.local: { $h: handle<map<file>>?, $now: symbol = pending, $seen: symbol = pending, $responses = 0 }\n",
    );
    let s = h.find("screens/s.dsn#s");
    let (_, task) = h.click(s);
    assert!(task.effects.is_empty());
    assert_eq!(h.state(s, "now"), Value::symbol("cancelled"));
    assert_eq!(h.state(s, "seen"), Value::symbol("cancelled"));
    reply(&mut h, 1, DataPart::End { value: ReplyValue::Record(vec![]) });
    assert_eq!(h.state(s, "responses"), Value::Number(1.0));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn failed_savepoints_restore_invoke_and_cancel_effects() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: [set $h = invoke system.directory.open(), set $items[5] = 1]\n  interaction.pointer.double-click: set $h = invoke system.directory.open()\n  interaction.pointer.context: [cancel $h, set $items[5] = 1]\n  network.response($h): set $seen = event.status\n  state.local: { $h: handle<map<file>>?, $items: list<number> = [0], $seen: symbol = pending }\n",
    );
    let s = h.find("screens/s.dsn#s");
    let (_, failed) = h.click(s);
    assert!(failed.effects.is_empty());
    assert_eq!(h.state(s, "h"), Value::None);
    let (_, started) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(started.effects, [Effect::Request(Request::DirectoryOpen { id: 2 })]);
    let (_, cancelled) = h.fire(s, "interaction.pointer.context", Payload::none());
    assert!(cancelled.effects.is_empty());
    reply(&mut h, 2, DataPart::End { value: ReplyValue::Record(vec![]) });
    assert_eq!(h.state(s, "seen"), Value::symbol("success"));
    assert_eq!(h.diagnostics().iter().filter(|d| d.starts_with("R7002")).count(), 2);
}

#[test]
fn subscribers_follow_current_cell_and_detach_without_cancelling_owner_request() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: set $h = invoke system.directory.open()\n  network.response($h): increment $responses\n  state.local: { $h: handle<map<file>>?, $responses = 0, $open = true }\n\n  thing picker\n    existence.mounted: $open\n    interaction.pointer.click: [stop, set $h = invoke system.directory.open(), set $open = false]\n    network.response($h): increment $responses by 100\n",
    );
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    let picker = h.find("screens/s.dsn#s/picker");
    let (_, task) = h.click(picker);
    assert_eq!(task.effects, [Effect::Request(Request::DirectoryOpen { id: 2 })]);
    assert!(h.rt.find("screens/s.dsn#s/picker").is_none());
    reply(&mut h, 1, DataPart::End { value: ReplyValue::Record(vec![]) });
    assert_eq!(h.state(s, "responses"), Value::Number(0.0));
    reply(&mut h, 2, DataPart::End { value: ReplyValue::Record(vec![]) });
    assert_eq!(h.state(s, "responses"), Value::Number(1.0));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn explicit_cancel_aborts_committed_request_and_ignores_late_reply() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: set $h = invoke system.file.open()\n  interaction.pointer.double-click: cancel $h\n  network.response($h): [set $seen = event.status, increment $responses]\n  state.local: { $h: handle<list<file>>?, $seen: symbol = pending, $responses = 0 }\n",
    );
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(task.effects, [Effect::Request(Request::RequestCancel { id: 1 })]);
    reply(&mut h, 1, DataPart::End { value: ReplyValue::List(vec![]) });
    assert_eq!(h.state(s, "seen"), Value::symbol("cancelled"));
    assert_eq!(h.state(s, "responses"), Value::Number(1.0));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn reply_keys_are_normalized_and_file_references_keep_identity() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: set $h = invoke system.directory.open()\n  network.response($h): set $files = event.result ?? {}\n  state.local: { $h: handle<map<file>>?, $files: map<file> = {} }\n",
    );
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    let same = file("cafe\u{301}.dsn", b"thing cafe\n");
    reply(
        &mut h,
        1,
        DataPart::End {
            value: ReplyValue::Record(vec![
                ("pages/cafe\u{301}.dsn".to_string(), same.clone()),
                ("same.dsn".to_string(), same),
            ]),
        },
    );
    let Value::Record(files) = h.state(s, "files") else { panic!() };
    assert_eq!(files.get("pages/café.dsn"), files.get("same.dsn"));
    let Some(Value::File(file)) = files.get("pages/café.dsn") else { panic!() };
    assert_eq!(file.name(), "café.dsn");
    assert!(h.diagnostics().is_empty());
}

#[test]
fn reply_key_normalization_collisions_fail_without_partial_results() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: set $h = invoke system.directory.open()\n  network.response($h): [set $seen = event.status, set $error = event.error.kind ?? \"\"]\n  state.local: { $h: handle<map<file>>?, $seen: symbol = pending, $error: symbol | text = \"\" }\n",
    );
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    let same = file("café.dsn", b"thing cafe\n");
    reply(
        &mut h,
        1,
        DataPart::End {
            value: ReplyValue::Record(vec![
                ("cafe\u{301}.dsn".to_string(), same.clone()),
                ("café.dsn".to_string(), same),
            ]),
        },
    );
    assert_eq!(h.state(s, "seen"), Value::symbol("error"));
    assert_eq!(h.state(s, "error"), Value::symbol("network"));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7303")));
}

#[test]
fn open_handle_limit_rejects_only_the_excess_request_in_a_follow_up() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: each range(0, 65) as $i do set $h = invoke system.directory.open()\n  network.response($h): set $error = event.error.kind ?? \"\"\n  state.local: { $h: handle<map<file>>?, $error: symbol | text = \"\" }\n",
    );
    let s = h.find("screens/s.dsn#s");
    let (_, task) = h.click(s);
    assert_eq!(task.effects.len(), 64);
    assert_eq!(task.effects.last(), Some(&Effect::Request(Request::DirectoryOpen { id: 64 })));
    assert_eq!(h.state(s, "error"), Value::symbol("network"));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7208")));
}
