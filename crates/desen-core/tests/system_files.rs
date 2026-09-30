//! Ordinary file system handles through the public shell protocol.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#[path = "support/environment.rs"]
mod test_host;
use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply};
use desen_core::value::Value;
use desen_frame::{
    DataErrorKind, DataPart, DataReply, File, Input, InputKind, Launch, Load, Message, MessageBody,
    Modifiers, Point, PointerButton, PointerInput, PointerPhase, PointerType, ReplyValue, Request,
    TickOutput,
};
const ROOT: &str = "screens/app.dsn#app";
fn start(body: &str, click: &str, bindings: Option<&str>) -> (Engine, TickOutput) {
    let page = format!(
        "page work\n\nthing app\n  structure.screen: true\n  geometry.size.width: 300\n  geometry.size.height: 100\n  layout.flow: free\n{body}\n  thing act\n    geometry.position: absolute\n    geometry.position.x: 0\n    geometry.position.y: 0\n    geometry.size.width: 100\n    geometry.size.height: 40\n    interaction.pointer.click: {click}\n"
    );
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/files\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n"
                .to_vec(),
        },
        Entry { path: "pages/work.dsn".into(), bytes: page.into_bytes() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(loaded) = engine.send(Message {
        t: 0.0,
        body: MessageBody::Load(Load {
            archive,
            hash: None,
            bindings: bindings.map(|s| s.as_bytes().to_vec()),
        }),
    }) else {
        panic!()
    };
    assert!(loaded.ok, "{:?}", loaded.diagnostics);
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
    let out = tick(&mut engine);
    (engine, out)
}
fn tick(engine: &mut Engine) -> TickOutput {
    let Reply::Tick(out) = engine.send(Message { t: 10.0, body: MessageBody::Tick }) else { panic!() };
    *out
}
fn click(engine: &mut Engine) -> TickOutput {
    let bounds = engine.bounds(engine.find(&format!("{ROOT}/act")).unwrap()).unwrap();
    for (id, kind) in [(1, PointerPhase::Down), (2, PointerPhase::Up)] {
        engine.send(Message {
            t: 10.0,
            body: MessageBody::Input(Input {
                id,
                kind: InputKind::Pointer(PointerInput {
                    kind,
                    pointer: 1,
                    pointer_type: PointerType::Mouse,
                    button: Some(PointerButton::Primary),
                    buttons: Vec::new(),
                    position: Point { x: (bounds.x + 5.0) as f32, y: (bounds.y + 5.0) as f32 },
                    pressure: 0.0,
                    modifiers: Modifiers::default(),
                }),
            }),
        });
    }
    let mut out = tick(engine);
    out.requests.retain(|request| !matches!(request, Request::Cursor { .. }));
    out
}
fn data(engine: &mut Engine, id: u64, part: DataPart) -> TickOutput {
    engine.send(Message { t: 11.0, body: MessageBody::Data(DataReply { request: id, part }) });
    tick(engine)
}
fn state(engine: &mut Engine, name: &str) -> Value {
    engine.state(ROOT, name).unwrap()
}
fn fields() -> &'static str {
    "  state.local: { $h: handle<none>?, $inside: desen::HandleStatus?, $events = 0 }\n  state.derived: { $status = $h.status, $error = $h.error, $progress = $h.progress }\n  network.response($h): increment $events\n"
}
#[test]
fn file_open_defaults_and_actual_shell_file_metadata_reach_the_design() {
    let (mut engine, _) = start(
        "  state.local: { $h: handle<list<file>>?, $inside: desen::HandleStatus?, $events = 0 }\n  state.derived: { $result = $h.result, $size = $h.result[0].size, $name = $h.result[0].name, $image = $h.result[0].image, $picked = $h.result[0], $parsed = $picked != none ? parse-package({ \"package.dsn\": $picked }) : none }\n  network.response($h): increment $events\n",
        "[set $h = invoke system.file.open(), set $inside = $h.status]",
        None,
    );
    let out = click(&mut engine);
    let [Request::FileOpen { id, multiple, accept }] = out.requests.as_slice() else {
        panic!("{:?}", out.requests)
    };
    assert!(!multiple && accept.is_empty());
    assert_eq!(state(&mut engine, "inside"), Value::symbol("pending"));
    let id = *id;
    let file = File {
        reference: 13,
        name: "large.dsn".into(),
        mime_type: "text/plain".into(),
        size: 16_777_217,
        bytes: None,
    };
    data(&mut engine, id, DataPart::End { value: ReplyValue::List(vec![ReplyValue::File(file)]) });
    assert_eq!(state(&mut engine, "size"), Value::Number(16_777_217.0));
    assert_eq!(state(&mut engine, "name"), Value::text("large.dsn"));
    assert!(engine.state(ROOT, "image").is_none(), "unavailable bytes cannot prove a non-image file");
    assert!(engine.state(ROOT, "parsed").is_none(), "unavailable bytes cannot become an empty document");
    assert_eq!(state(&mut engine, "events"), Value::Number(1.0));
    data(&mut engine, id, DataPart::Cancelled);
    assert_eq!(state(&mut engine, "events"), Value::Number(1.0));
}
#[test]
fn text_save_bytes_progress_and_terminal_delivery_use_the_same_handle() {
    let (mut engine, _) = start(
        fields(),
        "[set $h = invoke system.file.save(name: \"é.dsn\", content: \"Türkçe\"), set $inside = $h.status]",
        None,
    );
    let out = click(&mut engine);
    let [Request::FileSave { id, name, content, url }] = out.requests.as_slice() else {
        panic!("{:?}", out.requests)
    };
    assert_eq!((name.as_str(), content.as_deref(), url), ("é.dsn", Some("Türkçe".as_bytes()), &None));
    let id = *id;
    data(
        &mut engine,
        id,
        DataPart::Update { value: ReplyValue::Record(vec![("progress".into(), ReplyValue::Number(0.5))]) },
    );
    assert_eq!(state(&mut engine, "progress"), Value::Number(0.5));
    assert_eq!(state(&mut engine, "status"), Value::symbol("pending"));
    assert_eq!(state(&mut engine, "events"), Value::Number(0.0));
    data(&mut engine, id, DataPart::End { value: ReplyValue::None });
    assert_eq!(state(&mut engine, "status"), Value::symbol("success"));
    assert_eq!(state(&mut engine, "progress"), Value::Number(0.5));
    assert_eq!(state(&mut engine, "events"), Value::Number(1.0));
    data(&mut engine, id, DataPart::Error { kind: DataErrorKind::Network, message: "late".into() });
    assert_eq!(state(&mut engine, "status"), Value::symbol("success"));
}
#[test]
fn gesture_denial_has_a_follow_up_and_never_opens_a_platform_picker() {
    let body = format!(
        "{}  lifecycle.create: [set $h = invoke system.file.save(name: \"a\", content: \"b\"), set $inside = $h.status]\n",
        fields()
    );
    let (mut engine, out) = start(&body, "cancel $h", None);
    assert!(out.requests.is_empty());
    assert!(out.diagnostics.iter().any(|d| d.code == "R7102"));
    assert_eq!(state(&mut engine, "inside"), Value::symbol("pending"));
    assert_eq!(state(&mut engine, "status"), Value::symbol("error"));
    let Value::Record(error) = state(&mut engine, "error") else { panic!() };
    assert_eq!(error.get("kind"), Some(&Value::symbol("denied")));
    assert_eq!(state(&mut engine, "events"), Value::Number(1.0));
}
#[test]
fn same_transaction_cancel_suppresses_the_request_and_late_data_is_ignored() {
    let (mut engine, _) =
        start(fields(), "[set $h = invoke system.file.save(name: \"a\", content: \"b\"), cancel $h]", None);
    let out = click(&mut engine);
    assert!(out.requests.is_empty());
    assert_eq!(state(&mut engine, "status"), Value::symbol("cancelled"));
    assert_eq!(state(&mut engine, "events"), Value::Number(1.0));
    let (mut engine, _) = start(
        fields(),
        "[if $h == none then set $h = invoke system.file.save(name: \"a\", content: \"b\") else cancel $h]",
        None,
    );
    let out = click(&mut engine);
    let [Request::FileSave { id, .. }] = out.requests.as_slice() else { panic!() };
    let id = *id;
    let out = click(&mut engine);
    assert_eq!(out.requests, vec![Request::RequestCancel { id }]);
    assert_eq!(state(&mut engine, "status"), Value::symbol("cancelled"));
    data(&mut engine, id, DataPart::End { value: ReplyValue::None });
    assert_eq!(state(&mut engine, "status"), Value::symbol("cancelled"));
    assert_eq!(state(&mut engine, "events"), Value::Number(1.0));
}
#[test]
fn save_requires_one_source_and_enforces_https_and_the_app_media_allowlist() {
    for (args, binding, code) in [
        ("name: \"a\"", None, "R7005"),
        ("name: \"a\", content: \"x\", url: \"https://allowed.test/x\"", None, "R7005"),
        ("name: \"a\", url: \"http://allowed.test/x\"", None, "R7102"),
        (
            "name: \"a\", url: \"https://other.test/x\"",
            Some(r#"{"desen":1,"package":"test/files","media":["https://allowed.test"]}"#),
            "R7102",
        ),
    ] {
        let (mut engine, _) = start(fields(), &format!("set $h = invoke system.file.save({args})"), binding);
        let out = click(&mut engine);
        assert!(out.requests.is_empty(), "{:?}", out.requests);
        assert!(out.diagnostics.iter().any(|d| d.code == code), "{:?}", out.diagnostics);
        assert_eq!(state(&mut engine, "status"), Value::symbol("error"));
    }
    let (mut engine, _) = start(
        fields(),
        "set $h = invoke system.file.save(name: \"a\", url: \"https://allowed.test/x\")",
        Some(r#"{"desen":1,"package":"test/files","media":["https://allowed.test"]}"#),
    );
    let out = click(&mut engine);
    assert!(
        matches!(out.requests.as_slice(),[Request::FileSave {url:Some(url),content:None,..}] if url=="https://allowed.test/x")
    );
}
#[test]
fn shell_cancel_and_error_are_distinct_terminal_states_and_rollback_sends_nothing() {
    for part in [
        DataPart::Cancelled,
        DataPart::Error { kind: DataErrorKind::Unsupported, message: "no picker".into() },
    ] {
        let (mut engine, _) =
            start(fields(), "set $h = invoke system.file.save(name: \"a\", content: \"b\")", None);
        let out = click(&mut engine);
        let [Request::FileSave { id, .. }] = out.requests.as_slice() else { panic!() };
        let status = if part == DataPart::Cancelled { "cancelled" } else { "error" };
        data(&mut engine, *id, part);
        assert_eq!(state(&mut engine, "status"), Value::symbol(status));
        assert_eq!(state(&mut engine, "events"), Value::Number(1.0));
    }
    let body = fields().replace("$events = 0", "$events = 0, $n = 0");
    // A failed savepoint must drop the handle and its queued effect.
    let (mut engine, _) =
        start(&body, "[set $h = invoke system.file.save(name: \"a\", content: \"b\"), set $n = 1 / 0]", None);
    let out = click(&mut engine);
    assert!(out.requests.is_empty());
    assert_eq!(state(&mut engine, "h"), Value::None);
    assert_eq!(state(&mut engine, "n"), Value::Number(0.0));
}

#[test]
fn a_selected_files_actual_bytes_parse_and_its_reference_stays_stable() {
    let (mut engine, _) = start(
        "  state.local: { $h: handle<list<file>>?, $old: file? }\n  state.derived: { $picked = $h.result[0], $parsed = $picked != none ? parse-package({ \"package.dsn\": $picked }).document.manifest.name : none, $same = $old == $picked }\n",
        "[set $old = $h.result[0], set $h = invoke system.file.open()]",
        None,
    );
    let bytes = b"desen 1\n\npackage test/opened\n  version: \"0.0.0\"\n  engine: \"1.0\"\n".to_vec();
    let file = File {
        reference: 22,
        name: "selected.dsn".into(),
        mime_type: "text/plain".into(),
        size: bytes.len() as u64,
        bytes: Some(bytes),
    };
    for iteration in 0..2 {
        let out = click(&mut engine);
        let [Request::FileOpen { id, .. }] = out.requests.as_slice() else { panic!() };
        data(
            &mut engine,
            *id,
            DataPart::End { value: ReplyValue::List(vec![ReplyValue::File(file.clone())]) },
        );
        assert_eq!(state(&mut engine, "parsed"), Value::text("opened"));
        assert_eq!(state(&mut engine, "same"), Value::Boolean(iteration == 1));
    }
}

#[test]
fn creator_unmount_keeps_the_system_handle_and_parent_subscription_alive() {
    let body = fields().replace("$events = 0", "$events = 0, $shown = true");
    let (mut engine, _) = start(
        &body,
        "[set $h = invoke system.file.save(name: \"a\", content: \"b\"), set $shown = false]\n    existence.mounted: $shown",
        None,
    );
    let out = click(&mut engine);
    let [Request::FileSave { id, .. }] = out.requests.as_slice() else { panic!("{:?}", out.requests) };
    assert_eq!(state(&mut engine, "shown"), Value::Boolean(false));
    data(&mut engine, *id, DataPart::End { value: ReplyValue::None });
    assert_eq!(state(&mut engine, "status"), Value::symbol("success"));
    assert_eq!(state(&mut engine, "events"), Value::Number(1.0));
}

fn save_picked_file(file: File) -> (Engine, TickOutput) {
    let body = fields()
        .replace("$h: handle<none>?", "$h: handle<none>?, $open: handle<list<file>>?")
        .replace("$status = $h.status", "$picked = $open.result[0], $status = $h.status");
    let (mut engine, _) = start(
        &body,
        "if $picked == none then set $open = invoke system.file.open() else set $h = invoke system.file.save(name: \"chosen.bin\", content: $picked)",
        None,
    );
    let opened = click(&mut engine);
    let [Request::FileOpen { id, .. }] = opened.requests.as_slice() else { panic!("{:?}", opened.requests) };
    data(&mut engine, *id, DataPart::End { value: ReplyValue::List(vec![ReplyValue::File(file)]) });
    let saved = click(&mut engine);
    (engine, saved)
}

#[test]
fn file_save_preserves_the_selected_files_exact_binary_bytes() {
    let bytes = vec![0, 255, 128, 10, 13, 0, 7];
    let (mut engine, out) = save_picked_file(File {
        reference: 88,
        name: "source.bin".into(),
        mime_type: String::new(),
        size: bytes.len() as u64,
        bytes: Some(bytes.clone()),
    });
    let [Request::FileSave { id, name, content, url }] = out.requests.as_slice() else {
        panic!("{:?}", out.requests)
    };
    assert_eq!(name, "chosen.bin");
    assert_eq!(content.as_ref(), Some(&bytes));
    assert_eq!(url, &None);
    data(&mut engine, *id, DataPart::End { value: ReplyValue::None });
    assert_eq!(state(&mut engine, "status"), Value::symbol("success"));
}

#[test]
fn file_save_refuses_unavailable_content_instead_of_writing_empty_bytes() {
    let (mut engine, out) = save_picked_file(File {
        reference: 89,
        name: "opaque.bin".into(),
        mime_type: String::new(),
        size: 16_777_217,
        bytes: None,
    });
    assert!(out.requests.is_empty(), "{:?}", out.requests);
    assert!(out.diagnostics.iter().any(|diagnostic| diagnostic.code == "R7005"), "{:?}", out.diagnostics);
    assert_eq!(state(&mut engine, "status"), Value::symbol("error"));
}
