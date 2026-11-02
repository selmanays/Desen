//! Existing native Harness/oracle APIs; no new snapshot field imports.
use super::*;

fn launched(source: &str) -> Harness {
    let mut h = Harness::launch(&package("s", &[("screens/s.dsn", source)]));
    assert!(h.diagnostics().is_empty());
    h
}
#[test]
fn oracle_observes_native_private_clipboard_payload() {
    let mut a = launched("thing s\n  interaction.pointer.click: copy { version: 1 }\n");
    let mut b = launched("thing s\n  interaction.pointer.click: copy { version: 2 }\n");
    let ar = a.find("screens/s.dsn#s");
    let br = b.find("screens/s.dsn#s");
    a.click(ar);
    b.click(br);
    assert_ne!(a.rt.clipboard_payload(Some("{\"version\":1}")), Value::None);
    assert_ne!(b.rt.clipboard_payload(Some("{\"version\":2}")), Value::None);
    assert_ne!(
        a.rt.oracle_observation(),
        b.rt.oracle_observation(),
        "same visible state cannot hide different real private clipboard owners"
    );
}
#[test]
fn oracle_observes_history_before_values_when_current_state_matches() {
    fn fixture(initial: u32) -> Harness {
        launched(&format!(
            "thing s\n  state.local: {{ $value = {initial} }}\n  state.history: {{ $value }}\n  interaction.pointer.click: set $value = 1\n"
        ))
    }
    let mut a = fixture(0);
    let mut b = fixture(2);
    let ar = a.find("screens/s.dsn#s");
    let br = b.find("screens/s.dsn#s");
    a.click(ar);
    b.click(br);
    assert_eq!(a.state(ar, "value"), b.state(br, "value"));
    assert_ne!(
        a.rt.oracle_observation(),
        b.rt.oracle_observation(),
        "same current value but next Undo restores a different real value"
    );
}
#[test]
fn oracle_observes_typing_merge_context_without_a_state_write() {
    let source = "thing s\n  state.local: { $text = \"\" }\n  state.history: { $text }\n";
    let mut a = launched(source);
    let mut b = launched(source);
    let ar = a.find("screens/s.dsn#s");
    a.rt.begin_task(&mut *a.host, TaskKind::Input { activation: true }, 1016.0);
    a.rt.history_input(HistoryInput::Typing { thing: ar });
    a.rt.end_task(&mut *a.host);
    b.rt.begin_task(&mut *b.host, TaskKind::Input { activation: true }, 1016.0);
    b.rt.history_input(HistoryInput::Keyboard);
    b.rt.end_task(&mut *b.host);
    assert_ne!(
        a.rt.oracle_observation(),
        b.rt.oracle_observation(),
        "the real next typing boundary depends on retained history context"
    );
}
#[test]
fn oracle_observes_selection_anchor_and_observation_does_not_move_it() {
    let source = "thing s\n\n  thing a\n\n  thing b\n";
    let mut a = launched(source);
    let mut b = launched(source);
    let ar = a.find("screens/s.dsn#s");
    let br = b.find("screens/s.dsn#s");
    let aa = a.find("screens/s.dsn#s/a");
    let bb = b.find("screens/s.dsn#s/b");
    a.rt.set_selection_anchor(ar, Some(aa));
    b.rt.set_selection_anchor(br, Some(bb));
    let before = a.rt.selection_anchor(ar);
    let snapshot = a.rt.oracle_observation();
    assert_ne!(
        snapshot,
        b.rt.oracle_observation(),
        "same selected values do not determine the next range anchor"
    );
    assert_eq!(before, a.rt.selection_anchor(ar));
    assert_eq!(snapshot, a.rt.oracle_observation());
}
#[test]
fn oracle_observes_existing_runtime_system_policy() {
    let package = package("s", &[("screens/s.dsn", "thing s\n")]);
    let context = crate::check::Context::default();
    let source =
        || Runtime::with_source_entry(&package, &[], &context, [0; 32], None, Record::new()).unwrap();
    let mut a = source();
    let mut b = source();
    a.launch(&mut NoHost, LaunchOptions::headless(7, 1_000.0));
    b.launch(&mut NoHost, LaunchOptions::headless(7, 1_000.0));
    a.configure_source_system(true);
    b.configure_source_system(false);
    assert_eq!(a.w.requests.system_allowed, Some(true));
    assert_eq!(b.w.requests.system_allowed, Some(false));
    assert_ne!(
        a.oracle_observation(),
        b.oracle_observation(),
        "actual request permission affects future invoke behavior"
    );
}
fn http(stream: bool) -> Harness {
    let contract =
        if stream { "action read(): stream<{ text: text }>\n" } else { "action read(): { text: text }\n" };
    let ty = if stream { "handle<stream<{ text: text }>>?" } else { "handle<{ text: text }>?" };
    let source = format!(
        "thing s\n  state.local: {{ $h: {ty} }}\n  interaction.pointer.click: set $h = invoke read()\n"
    );
    let p = package("s", &[("screens/s.dsn", &source), ("contract.dsn", contract)]);
    let mut h = Harness::launch(&p);
    let binding = if stream {
        br#"{"desen":1,"package":"test/app","api":"https://example.test","actions":{"read":{"get":"/read","stream":"sse"}}}"#.as_slice()
    } else {
        br#"{"desen":1,"package":"test/app","api":"https://example.test","actions":{"read":{"get":"/read"}}}"#
            .as_slice()
    };
    h.rt.set_bindings(&p, Some(binding));
    let root = h.find("screens/s.dsn#s");
    h.click(root);
    response(&mut h, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    assert!(h.diagnostics().is_empty());
    h
}
fn response(h: &mut Harness, part: desen_frame::ResponsePart) {
    h.time += 16.0;
    h.rt.response_task(&mut *h.host, h.time, &desen_frame::Response { request: 1, part });
}
#[test]
fn oracle_observes_unary_http_bytes_before_terminal_delivery() {
    let mut a = http(false);
    let mut b = http(false);
    response(&mut a, desen_frame::ResponsePart::Chunk { bytes: b"{\"text\":\"A".to_vec() });
    response(&mut b, desen_frame::ResponsePart::Chunk { bytes: b"{\"text\":\"B".to_vec() });
    assert_ne!(
        a.rt.oracle_observation(),
        b.rt.oracle_observation(),
        "same current pending handle but different real partial response bodies"
    );
}
#[test]
fn oracle_observes_partial_sse_framing_before_a_chunk_exists() {
    let mut a = http(true);
    let mut b = http(true);
    response(&mut a, desen_frame::ResponsePart::Chunk { bytes: b"data: {\"text\":\"A".to_vec() });
    response(&mut b, desen_frame::ResponsePart::Chunk { bytes: b"data: {\"text\":\"B".to_vec() });
    let before = a.rt.oracle_observation();
    assert_ne!(
        before,
        b.rt.oracle_observation(),
        "the retained SSE parser's future text is part of actual request state"
    );
    assert_eq!(before, a.rt.oracle_observation());
}
#[test]
fn oracle_observes_authored_pending_navigation_arguments_before_maintenance() {
    fn fixture(value: u32) -> Harness {
        let source = format!("thing s\n  interaction.pointer.click: navigate other {{ value: {value} }}\n");
        let p = package(
            "s",
            &[
                ("screens/s.dsn", &source),
                ("screens/other.dsn", "thing other\n  structure.parameters: { $value: number }\n"),
            ],
        );
        let mut h = Harness::launch(&p);
        let root = h.find("screens/s.dsn#s");
        h.rt.begin_task(&mut *h.host, TaskKind::Input { activation: true }, 1016.0);
        h.rt.dispatch(
            &mut *h.host,
            root,
            &Event::ontology("interaction.pointer.click").unwrap(),
            &Payload::none(),
        );
        {
            let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
            transaction::close(&mut cx, &mut h.rt.g);
        }
        assert_eq!(
            h.rt.w.pending_navigation.len(),
            1,
            "actual authored action committed before its real maintenance"
        );
        h
    }
    let a = fixture(1);
    let b = fixture(2);
    assert_ne!(
        a.rt.oracle_observation(),
        b.rt.oracle_observation(),
        "same current destination but different real pending next arguments"
    );
}
