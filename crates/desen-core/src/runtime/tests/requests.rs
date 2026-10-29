use super::*;
use desen_frame::message::{DataErrorKind, DataPart, DataReply, File, ReplyValue};
use desen_frame::{Request, StoreFile, StoreOperation};

fn run(source: &str) -> Harness {
    Harness::launch(&package("s", &[("screens/s.dsn", source)]))
}

fn launch_address() -> Effect {
    Effect::Request(Request::Navigation {
        operation: desen_frame::NavigationOperation::Replace,
        url: None,
        input: None,
    })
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
fn authored_copy_commits_plain_text_and_canonical_json_with_private_payload() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: copy { title: \"Türkçe\\n\", items: [true, none, 2] }\n  interaction.pointer.double-click: copy \"desen pull test/card\"\n",
    );
    let s = h.find("screens/s.dsn#s");
    let json = "{\"title\":\"Türkçe\\n\",\"items\":[true,null,2]}";
    h.rt.begin_task(&mut *h.host, TaskKind::Input { activation: true }, h.time + 1.0);
    h.rt.dispatch(&mut *h.host, s, &Event::ontology("interaction.pointer.click").unwrap(), &Payload::none());
    assert_eq!(h.rt.clipboard_payload(Some(json)), Value::None, "copy does not escape before commit");
    let task = h.rt.end_task(&mut *h.host);
    assert_eq!(task.effects, [Effect::Request(Request::ClipboardWrite { text: json.to_string() })]);
    assert_eq!(
        h.rt.clipboard_payload(Some(json)),
        record(&[
            ("title", Value::text("Türkçe\n")),
            ("items", Value::list(vec![Value::Boolean(true), Value::None, Value::Number(2.0)]))
        ])
    );
    assert_eq!(h.rt.clipboard_payload(Some("external text")), Value::None);
    assert_eq!(h.rt.clipboard_payload(None), Value::None);
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(
        task.effects,
        [Effect::Request(Request::ClipboardWrite { text: "desen pull test/card".to_string() })]
    );
    assert_eq!(
        h.rt.clipboard_payload(Some(json)),
        Value::None,
        "a plain-text copy replaces private JSON data"
    );
    assert!(h.diagnostics().is_empty());
}

#[test]
fn authored_copy_without_activation_writes_nothing_and_keeps_private_payload() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: copy { id: 7 }\n  interaction.pointer.double-click: copy \"blocked\"\n",
    );
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    let (_, task) = h.rt.dispatch_event(
        &mut *h.host,
        TaskKind::Input { activation: false },
        h.time + 1.0,
        s,
        &Event::ontology("interaction.pointer.double-click").unwrap(),
        &Payload::none(),
    );
    assert!(task.effects.is_empty());
    assert_eq!(h.rt.clipboard_payload(Some("{\"id\":7}")), record(&[("id", Value::Number(7.0))]));
    assert!(h.diagnostics().iter().any(|diagnostic| diagnostic.starts_with("R7102")));
}

#[test]
fn authored_copy_failed_savepoint_restores_shell_effects_and_private_payload() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: copy { id: 7 }\n  interaction.pointer.double-click: [copy { id: 8 }, set $items[5] = 1]\n  state.local: { $items: list<number> = [0] }\n",
    );
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert!(task.effects.is_empty());
    assert_eq!(h.rt.clipboard_payload(Some("{\"id\":7}")), record(&[("id", Value::Number(7.0))]));
    assert_eq!(h.rt.clipboard_payload(Some("{\"id\":8}")), Value::None);
    assert!(h.diagnostics().iter().any(|diagnostic| diagnostic.starts_with("R7002")));
}

#[test]
fn authored_copy_private_payload_never_crosses_running_package_ownership() {
    let mut a = run("thing s\n  interaction.pointer.click: copy { secret: \"private\" }\n");
    let root = a.find("screens/s.dsn#s");
    a.click(root);
    let mut package =
        package("s", &[("screens/s.dsn", "thing s\n  content.text.value: \"other package\"\n")]);
    package.manifest.owner = "other".to_string();
    let b = Harness::launch(&package);
    assert_eq!(b.rt.clipboard_payload(Some("{\"secret\":\"private\"}")), Value::None);
    assert_ne!(a.rt.clipboard_payload(Some("{\"secret\":\"private\"}")), Value::None);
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
    assert_eq!(file.bytes(), Some(&b"thing one\n"[..]));
    reply(&mut h, 1, DataPart::Cancelled);
    assert_eq!(h.state(s, "responses"), Value::Number(1.0));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn file_save_text_commits_utf8_and_delivers_a_none_result_once() {
    let source = "thing s\n  interaction.pointer.click: set $h = invoke system.file.save(name: \"çizim.dsn\", content: \"thing çizim\\n\")\n  network.response($h): [set $seen = event.status, set $result = event.result, increment $responses]\n  content.text.value: \"{$h.status}\"\n  state.local: { $h: handle<none>?, $seen: symbol = pending, $result: any = 1, $responses = 0 }\n";
    let checked = crate::check::check_package(&package("s", &[("screens/s.dsn", source)]));
    assert!(checked.iter().all(|d| d.code != "R7403"), "{checked:?}");
    let mut h = run(source);
    let s = h.find("screens/s.dsn#s");
    let (_, task) = h.click(s);
    assert_eq!(
        task.effects,
        [Effect::Request(Request::FileSave {
            id: 1,
            name: "çizim.dsn".to_string(),
            content: Some("thing çizim\n".as_bytes().to_vec()),
            url: None,
        })]
    );
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("pending"));
    reply(&mut h, 1, DataPart::End { value: ReplyValue::None });
    assert_eq!(h.state(s, "seen"), Value::symbol("success"));
    assert_eq!(h.state(s, "result"), Value::None);
    reply(&mut h, 1, DataPart::Cancelled);
    assert_eq!(h.state(s, "responses"), Value::Number(1.0));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn file_save_preserves_binary_file_bytes_and_name() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: set $pick = invoke system.file.open()\n  network.response($pick): set $files = event.result ?? []\n  interaction.pointer.double-click: set $save = invoke system.file.save(name: $files[0].name, content: $files[0])\n  network.response($save): set $seen = event.status\n  state.local: { $pick: handle<list<file>>?, $files: list<file> = [], $save: handle<none>?, $seen: symbol = pending }\n",
    );
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    let bytes = [0x50, 0x4b, 0xff, 0x00, 0xc3, 0x28];
    reply(&mut h, 1, DataPart::End { value: ReplyValue::List(vec![file("project.zip", &bytes)]) });
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(
        task.effects,
        [Effect::Request(Request::FileSave {
            id: 2,
            name: "project.zip".to_string(),
            content: Some(bytes.to_vec()),
            url: None,
        })]
    );
    reply(&mut h, 2, DataPart::End { value: ReplyValue::None });
    assert_eq!(h.state(s, "seen"), Value::symbol("success"));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn file_save_download_checks_media_origins_and_exposes_live_progress() {
    let source = "thing s\n  interaction.pointer.click: [set $h = invoke system.file.save(name: \"archive.zip\", url: \"HTTPS://cdn.example.test:443/export?a=1#download\"), set $before = $h.status]\n  network.response($h): [set $error = event.error.kind ?? \"\", increment $responses]\n  content.text.value: \"{$h.status}:{$h.progress}\"\n  state.local: { $h: handle<none>?, $before: symbol = success, $error: symbol | text = \"\", $responses = 0 }\n";
    let package = package("s", &[("screens/s.dsn", source)]);
    for (bindings, allowed) in [
        (None, true),
        (Some(r#"{"desen":1,"package":"test/app"}"#), true),
        (Some(r#"{"desen":1,"package":"test/app","media":[]}"#), false),
        (Some(r#"{"desen":1,"package":"test/app","media":["https://CDN.example.test/"]}"#), true),
        (Some(r#"{"desen":1,"package":"test/app","media":["https://cdn.example.test:443"]}"#), true),
        (Some(r#"{"desen":1,"package":"test/app","media":["https://cdn.example.test:8443"]}"#), false),
        (Some(r#"{"desen":1,"package":"test/app","media":["https://cdn.example.test.evil"]}"#), false),
        (Some(r#"{"desen":1,"package":"test/app","media":"https://cdn.example.test"}"#), false),
    ] {
        let mut h = Harness::launch(&package);
        h.rt.set_bindings(&package, bindings.map(str::as_bytes));
        let s = h.find("screens/s.dsn#s");
        let (_, task) = h.click(s);
        assert_eq!(h.state(s, "before"), Value::symbol("pending"), "{bindings:?}");
        if !allowed {
            assert!(task.effects.is_empty(), "{bindings:?}");
            assert_eq!(h.state(s, "error"), Value::symbol("denied"), "{bindings:?}");
            assert!(h.diagnostics().iter().any(|d| d.starts_with("R7102")));
            continue;
        }
        assert_eq!(
            task.effects,
            [Effect::Request(Request::FileSave {
                id: 1,
                name: "archive.zip".to_string(),
                content: None,
                url: Some("HTTPS://cdn.example.test:443/export?a=1#download".to_string()),
            })],
            "{bindings:?}"
        );
        for progress in [0.25, f64::NAN, 2.0] {
            reply(
                &mut h,
                1,
                DataPart::Update {
                    value: ReplyValue::Record(vec![("progress".to_string(), ReplyValue::Number(progress))]),
                },
            );
            assert_eq!(h.leaf(s, "content.text.value"), Value::text("pending:0.25"));
            assert_eq!(h.state(s, "responses"), Value::Number(0.0));
        }
        reply(&mut h, 1, DataPart::End { value: ReplyValue::None });
        assert_eq!(h.leaf(s, "content.text.value"), Value::text("success:"));
        assert_eq!(h.state(s, "responses"), Value::Number(1.0));
        assert!(h.diagnostics().is_empty());
    }
}

#[test]
fn file_save_requires_one_text_source_and_a_text_name() {
    for arguments in [
        "name: \"a\"",
        "name: \"a\", content: \"text\", url: \"https://example.test/a\"",
        "name: \"a\", content: none, url: none",
        "name: \"a\", content: 1",
        "name: \"a\", url: 1",
        "name: none, content: \"text\"",
        "content: \"text\"",
    ] {
        let mut h = run(&format!(
            "thing s\n  interaction.pointer.click: set $h = invoke system.file.save({arguments})\n  state.local: {{ $h: handle<none>? }}\n"
        ));
        let s = h.find("screens/s.dsn#s");
        let (_, task) = h.click(s);
        assert!(task.effects.is_empty(), "{arguments}");
        assert_eq!(h.state(s, "h"), Value::None, "{arguments}");
        assert!(h.diagnostics().iter().any(|d| d.starts_with("R7005")), "{arguments}");
    }
}

#[test]
fn file_save_denies_insecure_urls_and_missing_gestures_in_a_follow_up() {
    for url in [
        "http://example.test/archive.zip",
        "ftp://example.test/archive.zip",
        "https://",
        "https://user@example.test/archive.zip",
        "https://example.test:65536/archive.zip",
    ] {
        let mut h = run(&format!(
            "thing s\n  interaction.pointer.click: [set $h = invoke system.file.save(name: \"archive.zip\", url: \"{url}\"), set $before = $h.status]\n  network.response($h): set $error = event.error.kind ?? \"\"\n  state.local: {{ $h: handle<none>?, $before: symbol = success, $error: symbol | text = \"\" }}\n"
        ));
        let s = h.find("screens/s.dsn#s");
        let (_, task) = h.click(s);
        assert!(task.effects.is_empty(), "{url}");
        assert_eq!(h.state(s, "before"), Value::symbol("pending"), "{url}");
        assert_eq!(h.state(s, "error"), Value::symbol("denied"), "{url}");
        assert!(h.diagnostics().iter().any(|d| d.starts_with("R7102")));
    }
    let mut h = run(
        "thing s\n  lifecycle.mount: [set $h = invoke system.file.save(name: \"a.txt\", content: \"text\"), set $before = $h.status]\n  network.response($h): set $error = event.error.kind ?? \"\"\n  state.local: { $h: handle<none>?, $before: symbol = success, $error: symbol | text = \"\" }\n",
    );
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.launched.effects, [launch_address()]);
    assert_eq!(h.state(s, "before"), Value::symbol("pending"));
    assert_eq!(h.state(s, "error"), Value::symbol("denied"));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7102")));
}

#[test]
fn file_save_loopback_downloads_require_the_matching_media_origin() {
    for (url, media, allowed) in [
        ("http://127.0.0.1:8000/export", None, true),
        ("http://localhost:8000/export", None, true),
        ("http://[::1]:8000/export", None, true),
        ("http://127.0.0.1:8000/export", Some(r#"["http://127.0.0.1:8000"]"#), true),
        ("http://localhost/export", Some(r#"["http://LOCALHOST:80"]"#), true),
        ("http://127.0.0.1:8000/export", Some("[]"), false),
        ("http://127.0.0.1:8000/export", Some(r#"["https://127.0.0.1:8000"]"#), false),
        ("http://127.0.0.1:8000/export", Some(r#"["http://127.0.0.1:8001"]"#), false),
        ("http://localhost.evil:8000/export", None, false),
        ("http://user@127.0.0.1:8000/export", None, false),
        ("http://@127.0.0.1:8000/export", None, false),
        ("http://example.test/export", None, false),
    ] {
        let package = package(
            "s",
            &[(
                "screens/s.dsn",
                &format!(
                    "thing s\n  interaction.pointer.click: set $h = invoke system.file.save(name: \"archive.zip\", url: \"{url}\")\n  network.response($h): set $error = event.error.kind ?? \"\"\n  state.local: {{ $h: handle<none>?, $error: symbol | text = \"\" }}\n"
                ),
            )],
        );
        let mut h = Harness::launch(&package);
        let bindings = media.map(|media| format!(r#"{{"desen":1,"package":"test/app","media":{media}}}"#));
        h.rt.set_bindings(&package, bindings.as_deref().map(str::as_bytes));
        let s = h.find("screens/s.dsn#s");
        let (_, task) = h.click(s);
        if allowed {
            assert_eq!(
                task.effects,
                [Effect::Request(Request::FileSave {
                    id: 1,
                    name: "archive.zip".into(),
                    content: None,
                    url: Some(url.into())
                })],
                "{url} {media:?}"
            );
            assert!(h.diagnostics().is_empty());
        } else {
            assert!(task.effects.is_empty(), "{url} {media:?}");
            assert_eq!(h.state(s, "error"), Value::symbol("denied"));
            assert!(h.diagnostics().iter().any(|diagnostic| diagnostic.starts_with("R7102")));
        }
    }
}

#[test]
fn file_save_cancellation_and_rollback_follow_the_general_request_lifecycle() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: [set $h = invoke system.file.save(name: \"a.txt\", content: \"a\"), cancel $h]\n  interaction.pointer.double-click: set $h = invoke system.file.save(name: \"b.txt\", content: \"b\")\n  interaction.pointer.context: [set $h = invoke system.file.save(name: \"c.txt\", content: \"c\"), set $items[5] = 1]\n  network.response($h): [set $seen = event.status, increment $responses]\n  state.local: { $h: handle<none>?, $seen: symbol = pending, $responses = 0, $items: list<number> = [0] }\n",
    );
    let s = h.find("screens/s.dsn#s");
    let (_, task) = h.click(s);
    assert!(task.effects.is_empty());
    assert_eq!(h.state(s, "seen"), Value::symbol("cancelled"));
    assert_eq!(h.state(s, "responses"), Value::Number(1.0));
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert_eq!(
        task.effects,
        [Effect::Request(Request::FileSave {
            id: 2,
            name: "b.txt".to_string(),
            content: Some(b"b".to_vec()),
            url: None,
        })]
    );
    let owner = h.state(s, "h");
    let (_, task) = h.fire(s, "interaction.pointer.context", Payload::none());
    assert!(task.effects.is_empty());
    assert_eq!(h.state(s, "h"), owner);
    reply(&mut h, 2, DataPart::End { value: ReplyValue::None });
    assert_eq!(h.state(s, "seen"), Value::symbol("success"));
    assert_eq!(h.state(s, "responses"), Value::Number(2.0));
    assert_eq!(h.diagnostics().iter().filter(|d| d.starts_with("R7002")).count(), 1);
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
    assert_eq!(h.launched.effects, [launch_address()]);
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

#[test]
fn granted_store_writes_run_in_background_and_report_revision_conflicts() {
    let mut h = run(
        "thing s\n  lifecycle.mount: set $h = invoke system.store.write(store: \"capability\", revision: \"head\", files: { \"pages/one.dsn\": \"thing one\\n\" }, label: \"Named point\")\n  network.response($h): set $error = event.error.kind ?? \"\"\n  state.local: { $h: handle<any>?, $error: symbol | text = \"\" }\n",
    );
    let s = h.find("screens/s.dsn#s");
    assert_eq!(
        h.launched.effects,
        [
            Effect::Request(Request::Store {
                id: 1,
                operation: StoreOperation::Write,
                store: Some("capability".to_string()),
                prefix: None,
                revision: Some("head".to_string()),
                label: Some("Named point".to_string()),
                files: vec![StoreFile { path: "pages/one.dsn".to_string(), bytes: b"thing one\n".to_vec() }],
            }),
            launch_address()
        ]
    );
    reply(
        &mut h,
        1,
        DataPart::Error { kind: DataErrorKind::Conflict, message: "The head changed.".to_string() },
    );
    assert_eq!(h.state(s, "error"), Value::symbol("conflict"));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn store_create_without_gesture_is_denied_and_cancelled_write_ignores_receipt() {
    let mut h = run(
        "thing s\n  lifecycle.mount: set $h = invoke system.store.create(prefix: \"document.desen\", files: {})\n  interaction.pointer.click: [set $h = invoke system.store.write(store: \"capability\", revision: \"head\", files: {}), cancel $h]\n  network.response($h): [set $seen = event.status, increment $responses]\n  state.local: { $h: handle<any>?, $seen: symbol = pending, $responses = 0 }\n",
    );
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.launched.effects, [launch_address()]);
    assert_eq!(h.state(s, "seen"), Value::symbol("error"));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7102")));
    let (_, task) = h.click(s);
    assert!(task.effects.is_empty());
    assert_eq!(h.state(s, "seen"), Value::symbol("cancelled"));
    reply(
        &mut h,
        2,
        DataPart::End {
            value: ReplyValue::Record(vec![("revision".into(), ReplyValue::Text("later".into()))]),
        },
    );
    assert_eq!(h.state(s, "responses"), Value::Number(2.0));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn store_write_preserves_selected_file_bytes_without_interpreting_the_contents() {
    let mut h = run(
        "thing s\n  interaction.pointer.click: set $picking = invoke system.directory.open()\n  network.response($picking): if event.status == success then set $writing = invoke system.store.write(store: \"capability\", revision: \"head\", files: event.result ?? {})\n  state.local: { $picking: handle<map<file>>?, $writing: handle<any>? }\n",
    );
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    let task = reply(
        &mut h,
        1,
        DataPart::End {
            value: ReplyValue::Record(vec![("assets/font.bin".into(), file("font.bin", &[0, 255, 1]))]),
        },
    );
    assert_eq!(
        task.effects,
        [Effect::Request(Request::Store {
            id: 2,
            operation: StoreOperation::Write,
            store: Some("capability".into()),
            prefix: None,
            revision: Some("head".into()),
            label: None,
            files: vec![StoreFile { path: "assets/font.bin".into(), bytes: vec![0, 255, 1] }],
        })]
    );
    assert!(h.diagnostics().is_empty());
}

const SUBMIT_CONTRACT: &str = "action submit(value: number): { value: number }\n  errors: [rejected]\n";
const SUBMIT_BINDINGS: &str = r#"{ "desen": 1, "package": "test/app", "api": "https://example.test/", "actions": { "submit": { "post": "/submit", "errors": { "rejected": [409] } } } }"#;

fn bound(source: &str, bindings: Option<&[u8]>) -> Harness {
    let package = package("s", &[("screens/s.dsn", source), ("contract.dsn", SUBMIT_CONTRACT)]);
    let mut h = Harness::launch(&package);
    // The helper package is test/app, independent from any editor package.
    h.rt.set_bindings(&package, bindings);
    h
}

fn http_reply(h: &mut Harness, request: u64, part: desen_frame::ResponsePart) -> TaskResult {
    h.time += 16.0;
    h.rt.response_task(&mut *h.host, h.time, &desen_frame::Response { request, part })
}

const SUBMIT_SOURCE: &str = "thing s\n  interaction.pointer.click: set $h = invoke submit(value: 7)\n  network.response($h): [set $seen = event.status, set $error = event.error.kind ?? \"\", set $code = event.error.code ?? 0, if event.status == success and event.result != none then set $value = event.result.value, increment $responses]\n  state.local: { $h: handle<{ value: number }>?, $seen: symbol = pending, $error: symbol | text = \"\", $code = 0, $value = 0, $responses = 0 }\n";

#[test]
fn contract_action_uses_binding_adapter_and_typed_http_terminal_deliveries() {
    let mut h = bound(SUBMIT_SOURCE, Some(SUBMIT_BINDINGS.as_bytes()));
    let s = h.find("screens/s.dsn#s");
    let (_, task) = h.click(s);
    let [Effect::Request(Request::Http(request))] = task.effects.as_slice() else {
        panic!("{:?}", task.effects)
    };
    assert_eq!(request.url, "https://example.test/submit");
    assert_eq!(request.body, Some(desen_frame::HttpBody::Bytes(b"{\"value\":7}".to_vec())));
    assert_eq!(request.id, 1);
    http_reply(&mut h, 1, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    http_reply(&mut h, 1, desen_frame::ResponsePart::Chunk { bytes: b"{\"value\":9}".to_vec() });
    http_reply(&mut h, 1, desen_frame::ResponsePart::End);
    assert_eq!(h.state(s, "value"), Value::Number(9.0));
    assert_eq!(h.state(s, "seen"), Value::symbol("success"));
    h.click(s);
    http_reply(&mut h, 2, desen_frame::ResponsePart::Head { status: 409, headers: vec![] });
    http_reply(&mut h, 2, desen_frame::ResponsePart::Chunk { bytes: b"{\"message\":\"Changed\"}".to_vec() });
    http_reply(&mut h, 2, desen_frame::ResponsePart::End);
    assert_eq!(h.state(s, "error"), Value::symbol("rejected"));
    assert_eq!(h.state(s, "code"), Value::Number(409.0));
    assert_eq!(h.state(s, "responses"), Value::Number(2.0));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn contract_action_missing_binding_and_invalid_response_fail_without_values() {
    let mut h = bound(SUBMIT_SOURCE, None);
    let s = h.find("screens/s.dsn#s");
    let (_, task) = h.click(s);
    assert!(task.effects.is_empty());
    assert_eq!(h.state(s, "error"), Value::symbol("unbound"));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7302")));
    let mut h = bound(SUBMIT_SOURCE, Some(SUBMIT_BINDINGS.as_bytes()));
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    http_reply(&mut h, 1, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    http_reply(&mut h, 1, desen_frame::ResponsePart::Chunk { bytes: b"{\"value\":\"wrong\"}".to_vec() });
    http_reply(&mut h, 1, desen_frame::ResponsePart::End);
    assert_eq!(h.state(s, "error"), Value::symbol("shape"));
    assert_eq!(h.state(s, "value"), Value::Number(0.0));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7301")));
    h.click(s);
    http_reply(&mut h, 2, desen_frame::ResponsePart::End);
    assert_eq!(h.state(s, "error"), Value::symbol("network"));
}

#[test]
fn http_cancel_obeys_transaction_rollback_and_discards_late_parts() {
    let source = "thing s\n  interaction.pointer.click: [set $h = invoke submit(value: 7), cancel $h]\n  interaction.pointer.double-click: set $h = invoke submit(value: 8)\n  interaction.pointer.context: [cancel $h, set $items[4] = 1]\n  interaction.pointer.move: cancel $h\n  network.response($h): [set $seen = event.status, increment $responses]\n  state.local: { $h: handle<{ value: number }>?, $seen: symbol = pending, $responses = 0, $items: list<number> = [0] }\n";
    let mut h = bound(source, Some(SUBMIT_BINDINGS.as_bytes()));
    let s = h.find("screens/s.dsn#s");
    let (_, task) = h.click(s);
    assert!(task.effects.is_empty());
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert!(matches!(task.effects.as_slice(), [Effect::Request(Request::Http(request))] if request.id == 2));
    let (_, failed) = h.fire(s, "interaction.pointer.context", Payload::none());
    assert!(failed.effects.is_empty());
    let (_, cancelled) = h.fire(s, "interaction.pointer.move", Payload::none());
    assert_eq!(cancelled.effects, [Effect::Request(Request::HttpCancel { id: 2 })]);
    http_reply(&mut h, 2, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    http_reply(&mut h, 2, desen_frame::ResponsePart::Chunk { bytes: b"{\"value\":9}".to_vec() });
    http_reply(&mut h, 2, desen_frame::ResponsePart::End);
    assert_eq!(h.state(s, "seen"), Value::symbol("cancelled"));
    assert_eq!(h.state(s, "responses"), Value::Number(2.0));
    assert_eq!(h.diagnostics().iter().filter(|d| d.starts_with("R7002")).count(), 1);
}

#[test]
fn contract_file_results_keep_binary_bytes_and_reject_bad_base64() {
    let source = "thing s\n  interaction.pointer.click: set $h = invoke download()\n  network.response($h): [set $error = event.error.kind ?? \"\", if event.status == success then set $received = event.result]\n  state.local: { $h: handle<file>?, $received: file?, $error: symbol | text = \"\" }\n";
    let package = package("s", &[("screens/s.dsn", source), ("contract.dsn", "action download(): file\n")]);
    let bindings = br#"{ "desen": 1, "package": "test/app", "api": "https://example.test/", "actions": { "download": { "get": "/file" } } }"#;
    let mut h = Harness::launch(&package);
    h.rt.set_bindings(&package, Some(bindings));
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    http_reply(&mut h, 1, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    http_reply(
        &mut h,
        1,
        desen_frame::ResponsePart::Chunk {
            bytes: br#"{"name":"raw.bin","type":"application/octet-stream","data":"AP8="}"#.to_vec(),
        },
    );
    http_reply(&mut h, 1, desen_frame::ResponsePart::End);
    let Value::File(file) = h.state(s, "received") else { panic!("a decoded immutable file") };
    assert_eq!(file.bytes(), Some(&[0, 255][..]));
    h.click(s);
    http_reply(&mut h, 2, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    http_reply(
        &mut h,
        2,
        desen_frame::ResponsePart::Chunk { bytes: br#"{"name":"raw.bin","type":"","data":"AP9="}"#.to_vec() },
    );
    http_reply(&mut h, 2, desen_frame::ResponsePart::End);
    assert_eq!(h.state(s, "error"), Value::symbol("shape"));
    assert_eq!(h.state(s, "received"), Value::File(file));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7301")));
}

/// A page that keeps a directory handle in a state and gives it to a
/// drawing through `expand`'s scope; it also reads the handle's result.
/// The large list leaves the drawing room to be kept.
const HANDLE_PAGE: &str = r##"page app

thing app
  structure.screen: true
  layout.flow: vertical
  state.local: { $h: handle<map<file>>? }
  state.derived: {
    $parsed = parse-package({ package.dsn: "desen 1\n\npackage test/inner\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: inner\n", "pages/inner.dsn": "page inner\n\nthing inner\n  structure.screen: true\n  state.local: \{ $h: handle<map<file>>? \}\n  state.derived: \{ $held = $h == none ? \"none\" : \"held\" \}\n  content.text.value: $held\n" }),
    $problems = count($parsed.diagnostics) + count(check($parsed.document).diagnostics),
    $drawn = expand($parsed.document, "pages/inner.dsn#inner", { environment: {}, modes: {}, arguments: {}, states: { "pages/inner.dsn#inner@state.local:$h": $h }, data: {}, statuses: {}, forced: {}, now: time("2026-01-01T00:00:00Z"), seed: 0 }),
    $innerShows = $drawn[0].properties["content.text.value"],
    $files = $h.result,
    $ballast = range(100000),
  }

  thing open
    interaction.pointer.click: set $h = invoke system.directory.open()

  thing drop
    interaction.pointer.click: set $h = none
"##;

/// A file a request delivered lives as long as something holds it: when the
/// page lets the handle go, a drawing that `expand` keeps for the old scope
/// does not keep the request, its result or the files' bytes (08 §9.1: a
/// kept drawing changes no result). The drawing itself may come back only
/// by opening its tree again.
#[test]
fn a_kept_drawing_does_not_keep_the_files_of_a_handle_the_page_let_go() {
    let mut h = Harness::launch(&package("app", &[("pages/app.dsn", HANDLE_PAGE)]));
    let root = h.find("screens/app.dsn#app");
    let (open, drop_handle) = (h.find("screens/app.dsn#app/open"), h.find("screens/app.dsn#app/drop"));
    let read = |h: &mut Harness| {
        h.state(root, "ballast");
        h.state(root, "innerShows")
    };
    assert_eq!(h.state(root, "problems"), Value::Number(0.0), "the inner package checks clean");
    assert_eq!(read(&mut h), Value::text("none"));
    h.click(open);
    assert_eq!(read(&mut h), Value::text("held"));
    let delivered = |reference: u64, name: &str, bytes: &[u8]| {
        let file = ReplyValue::File(File {
            reference,
            name: name.to_string(),
            mime_type: "application/octet-stream".to_string(),
            size: bytes.len() as u64,
            bytes: Some(bytes.to_vec()),
        });
        (name.to_string(), file)
    };
    let files =
        ReplyValue::Record(vec![delivered(11, "a.bin", &[1, 2, 3]), delivered(12, "b.bin", &[4, 5, 6])]);
    reply(&mut h, 1, DataPart::End { value: files });
    assert_eq!(read(&mut h), Value::text("held"), "the drawing holds the handle");
    // Only weak references to the delivered files stay with the test.
    let weak: Vec<crate::value::WeakFileRef> = match h.state(root, "files") {
        Value::Record(record) => record
            .iter()
            .map(|(_, value)| match value {
                Value::File(file) => file.downgrade(),
                other => panic!("a file, got {other:?}"),
            })
            .collect(),
        other => panic!("the handle's files, got {other:?}"),
    };
    assert_eq!(weak.len(), 2);
    assert!(weak.iter().all(|w| w.upgrade().is_some()), "the page holds its files");
    h.click(drop_handle);
    assert_eq!(h.state(root, "files"), Value::None);
    assert_eq!(read(&mut h), Value::text("none"));
    assert!(weak.iter().all(|w| w.upgrade().is_none()), "a file outlived the handle the page let go");
    assert!(h.diagnostics().is_empty(), "{:#?}", h.diagnostics());
}

#[test]
fn multipart_http_body_reaches_host_and_typed_response_ignores_late_cancelled_parts() {
    let source = "thing s\n  interaction.pointer.click: set $pick = invoke system.file.open()\n  network.response($pick): if event.status == success and event.result != none then set $h = invoke upload(content: event.result, copies: event.result, meta: { title: \"hello\" }, absent: none)\n  interaction.pointer.context: cancel $h\n  network.response($h): [set $seen = event.status, if event.status == success and event.result != none then set $ok = event.result.ok, increment $responses]\n  state.local: { $pick: handle<list<file>>?, $h: handle<{ ok: boolean }>?, $seen: symbol = pending, $ok = false, $responses = 0 }\n";
    let contract = "action upload(content: list<file>, copies: list<file>, meta: { title: text }, absent: text?): { ok: boolean }\n";
    let package = package("s", &[("screens/s.dsn", source), ("contract.dsn", contract)]);
    let bindings = br#"{ "desen": 1, "package": "test/app", "api": "https://api.example.test", "actions": { "upload": { "post": "/files", "body": "multipart", "fields": { "meta.title": "label" } } } }"#;
    let mut h = Harness::launch(&package);
    h.rt.set_bindings(&package, Some(bindings));
    let s = h.find("screens/s.dsn#s");
    for (pick, upload, cancel) in [(1, 2, false), (3, 4, true)] {
        h.click(s);
        h.time += 16.0;
        let task = h.rt.data_task(
            &mut *h.host,
            h.time,
            &desen_frame::DataReply {
                request: pick,
                part: desen_frame::DataPart::End {
                    value: desen_frame::ReplyValue::List(vec![desen_frame::ReplyValue::File(
                        desen_frame::File {
                            reference: pick,
                            name: "a.bin".into(),
                            mime_type: "application/octet-stream".into(),
                            size: 3,
                            bytes: Some(vec![0, 255, 7]),
                        },
                    )]),
                },
            },
        );
        let [Effect::Request(Request::Http(request))] = task.effects.as_slice() else {
            panic!("multipart request missing: {:?}", task.effects)
        };
        assert_eq!(request.id, upload);
        let Some(desen_frame::HttpBody::Multipart(parts)) = &request.body else {
            panic!("not multipart: {:?}", request.body)
        };
        assert_eq!(parts.len(), 3);
        assert_eq!(
            parts.iter().map(|part| part.name.as_str()).collect::<Vec<_>>(),
            ["content", "copies", "meta"]
        );
        for part in &parts[..2] {
            assert_eq!(part.filename.as_deref(), Some("a.bin"));
            assert_eq!(part.mime_type, "application/octet-stream");
            assert_eq!(
                part.content,
                desen_frame::PartContent::File(desen_frame::File {
                    reference: pick,
                    name: "a.bin".into(),
                    mime_type: "application/octet-stream".into(),
                    size: 3,
                    bytes: None,
                })
            );
        }
        assert_eq!(parts[2].filename, None);
        assert_eq!(parts[2].mime_type, "application/json");
        assert_eq!(parts[2].content, desen_frame::PartContent::Bytes(br#"{"label":"hello"}"#.to_vec()));
        assert!(!request.headers.iter().any(|header| header.name.eq_ignore_ascii_case("content-type")));
        if cancel {
            let (_, task) = h.fire(s, "interaction.pointer.context", Payload::none());
            assert_eq!(task.effects, [Effect::Request(Request::HttpCancel { id: upload })]);
        }
        http_reply(&mut h, upload, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
        http_reply(&mut h, upload, desen_frame::ResponsePart::Chunk { bytes: br#"{"ok":true}"#.to_vec() });
        http_reply(&mut h, upload, desen_frame::ResponsePart::End);
        assert_eq!(h.state(s, "seen"), Value::symbol(if cancel { "cancelled" } else { "success" }));
        assert_eq!(h.state(s, "responses"), Value::Number(if cancel { 2.0 } else { 1.0 }));
        assert_eq!(h.state(s, "ok"), Value::Boolean(true));
    }
    assert!(h.diagnostics().is_empty());
}

fn streaming(source: &str, format: &str) -> Harness {
    let contract = "action read(): stream<{ text: text }>\n";
    let package = package("s", &[("screens/s.dsn", source), ("contract.dsn", contract)]);
    let unsupported = crate::compile::Program::unimplemented(&package);
    assert!(unsupported.is_empty(), "stream capability admission: {unsupported:?}");
    let mut rt = Runtime::new(&package).unwrap();
    let bindings = format!(
        r#"{{"desen":1,"package":"test/app","api":"https://api.example.test","actions":{{"read":{{"get":"/stream","stream":"{format}"}}}}}}"#
    );
    rt.set_bindings(&package, Some(bindings.as_bytes()));
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1_000.0));
    Harness { rt, host, time: 1_000.0, launched }
}
const STREAM_SOURCE: &str = "thing s\n  state.local: { $h: handle<stream<{ text: text }>>?, $seen = \"\", $chunks = 0, $done = 0 }\n  interaction.pointer.click: set $h = invoke read()\n  interaction.pointer.context: cancel $h\n  network.stream($h): [set $seen = \"{$seen}{event.text}\", increment $chunks]\n  network.response($h): increment $done\n";
#[test]
fn stream_fragmented_sse_chunks_are_individual_tasks_and_terminal_once() {
    let mut h = streaming(STREAM_SOURCE, "sse");
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    http_reply(&mut h, 1, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    http_reply(&mut h, 1, desen_frame::ResponsePart::Chunk { bytes: b"data: {\"text\":\"a\"}\r".to_vec() });
    assert_eq!(h.state(s, "chunks"), Value::Number(0.0));
    let task = http_reply(
        &mut h,
        1,
        desen_frame::ResponsePart::Chunk { bytes: b"\n\r\ndata: {\"text\":\"b\"}\n\n".to_vec() },
    );
    assert_eq!(h.state(s, "seen"), Value::text("ab"));
    assert_eq!(h.state(s, "chunks"), Value::Number(2.0));
    let terminal = http_reply(&mut h, 1, desen_frame::ResponsePart::End);
    assert!(terminal.seq > task.seq + 1, "the two chunks each ran a native task");
    assert_eq!(h.state(s, "done"), Value::Number(1.0));
    http_reply(
        &mut h,
        1,
        desen_frame::ResponsePart::Chunk { bytes: b"data: {\"text\":\"late\"}\n\n".to_vec() },
    );
    assert_eq!(h.state(s, "seen"), Value::text("ab"));
    assert!(h.diagnostics().is_empty());
}
#[test]
fn stream_cancel_during_first_chunk_discards_remaining_queued_chunks() {
    let design = STREAM_SOURCE.replace("increment $chunks]", "increment $chunks, cancel $h]");
    let mut h = streaming(&design, "ndjson");
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    http_reply(&mut h, 1, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    let task = http_reply(
        &mut h,
        1,
        desen_frame::ResponsePart::Chunk { bytes: b"{\"text\":\"a\"}\n{\"text\":\"b\"}\n".to_vec() },
    );
    assert!(task.effects.contains(&Effect::Request(Request::HttpCancel { id: 1 })));
    assert_eq!(h.state(s, "seen"), Value::text("a"));
    assert_eq!(h.state(s, "chunks"), Value::Number(1.0));
    assert_eq!(h.state(s, "done"), Value::Number(1.0));
    assert!(h.diagnostics().is_empty());
}
#[test]
fn stream_sse_error_is_unknown_without_http_status_or_duplicate_terminal() {
    let design = STREAM_SOURCE.replace("$done = 0", "$done = 0, $kind: symbol?, $code: number?").replace(
        "network.response($h): increment $done",
        "network.response($h): [increment $done, set $kind = event.error.kind, set $code = event.error.code]",
    );
    let mut h = streaming(&design, "sse");
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    http_reply(&mut h, 1, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    http_reply(
        &mut h,
        1,
        desen_frame::ResponsePart::Chunk {
            bytes: b"event: error\ndata: {\"message\":\"stopped\"}\n\n".to_vec(),
        },
    );
    http_reply(&mut h, 1, desen_frame::ResponsePart::End);
    assert_eq!(h.state(s, "kind"), Value::symbol("unknown"));
    assert_eq!(h.state(s, "code"), Value::None);
    assert_eq!(h.state(s, "done"), Value::Number(1.0));
    assert!(h.diagnostics().is_empty());
}

const CREDENTIAL_CONTRACT: &str =
    "action login(): { name: text }\naction profile(): none\naction logout(): none\n";
const CREDENTIAL_BINDINGS:&[u8]=br#"{"desen":1,"package":"test/app","api":"https://api.example.test","credentials":{"token":{"header":"Authorization","format":"Bearer {value}","persist":false}},"actions":{"login":{"post":"/login","result":"/user","store":{"token":"/token"}},"profile":{"get":"/profile"},"logout":{"post":"/logout","clear":["token"]}}}"#;
const CREDENTIAL_SOURCE: &str = "thing s\n  state.local: { $h: handle<{ name: text }>?, $next: handle<none>?, $name = \"\", $kind: symbol? }\n  interaction.pointer.click: set $h = invoke login()\n  interaction.pointer.context: cancel $h\n  interaction.pointer.double-click: set $next = invoke logout()\n  network.response($h): [set $kind = event.error.kind, if event.status == success and event.result != none then [set $name = event.result.name, set $next = invoke profile()]]\n";
fn credential_runtime() -> Harness {
    let package =
        package("s", &[("screens/s.dsn", CREDENTIAL_SOURCE), ("contract.dsn", CREDENTIAL_CONTRACT)]);
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_bindings(&package, Some(CREDENTIAL_BINDINGS));
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1_000.0));
    Harness { rt, host, time: 1_000.0, launched }
}
#[test]
fn credential_2xx_updates_precede_subscriber_http_and_debug_redacts_secret() {
    let mut h = credential_runtime();
    let s = h.find("screens/s.dsn#s");
    let (_, task) = h.click(s);
    assert!(
        matches!(task.effects.as_slice(), [Effect::Request(Request::Http(_))]),
        "login must start through its actual binding"
    );
    http_reply(&mut h, 1, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    http_reply(
        &mut h,
        1,
        desen_frame::ResponsePart::Chunk {
            bytes: br#"{"user":{"name":"Ada"},"token":"never-print-this-slot"}"#.to_vec(),
        },
    );
    let task = http_reply(&mut h, 1, desen_frame::ResponsePart::End);
    assert_eq!(task.effects.len(), 2);
    let first = format!("{:?}", task.effects[0]);
    assert!(first.contains("CredentialStore"));
    assert!(first.contains("[redacted]"));
    assert!(!format!("{:?}", task.effects).contains("never-print-this-slot"));
    let Effect::Request(Request::Http(request)) = &task.effects[1] else { panic!("subscriber HTTP missing") };
    assert_eq!(request.url, "https://api.example.test/profile");
    assert_eq!(request.credentials[0].slot, "token");
    assert!(!request.headers.iter().any(|header| header.name.eq_ignore_ascii_case("authorization")));
    assert_eq!(h.state(s, "name"), Value::text("Ada"));
    assert!(!format!("{:?}", h.state(s, "h")).contains("never-print-this-slot"));
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert!(matches!(task.effects.as_slice(), [Effect::Request(Request::Http(_))]));
    http_reply(&mut h, 3, desen_frame::ResponsePart::Head { status: 204, headers: vec![] });
    let task = http_reply(&mut h, 3, desen_frame::ResponsePart::End);
    assert_eq!(task.effects.len(), 1);
    assert!(format!("{:?}", task.effects[0]).contains("CredentialClear"));
    assert!(h.diagnostics().is_empty());
}
#[test]
fn credential_update_is_independent_from_typed_result_shape_failure() {
    let mut h = credential_runtime();
    let s = h.find("screens/s.dsn#s");
    let (_, task) = h.click(s);
    assert!(matches!(task.effects.as_slice(), [Effect::Request(Request::Http(_))]));
    http_reply(&mut h, 1, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    http_reply(
        &mut h,
        1,
        desen_frame::ResponsePart::Chunk {
            bytes: br#"{"user":{"name":3},"token":"never-print-this-slot"}"#.to_vec(),
        },
    );
    let task = http_reply(&mut h, 1, desen_frame::ResponsePart::End);
    assert_eq!(task.effects.len(), 1);
    assert!(format!("{:?}", task.effects[0]).contains("CredentialStore"));
    assert!(!format!("{:?}", task.effects).contains("never-print-this-slot"));
    assert_eq!(h.state(s, "kind"), Value::symbol("shape"));
    assert_eq!(h.state(s, "name"), Value::text(""));
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7301")));
}
#[test]
fn credential_cancelled_reply_cannot_store_and_missing_text_does_not_update_slot() {
    let mut h = credential_runtime();
    let s = h.find("screens/s.dsn#s");
    let (_, task) = h.click(s);
    assert!(matches!(task.effects.as_slice(), [Effect::Request(Request::Http(_))]));
    h.fire(s, "interaction.pointer.context", Payload::none());
    http_reply(&mut h, 1, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    http_reply(
        &mut h,
        1,
        desen_frame::ResponsePart::Chunk {
            bytes: br#"{"user":{"name":"stale"},"token":"stale-secret"}"#.to_vec(),
        },
    );
    let task = http_reply(&mut h, 1, desen_frame::ResponsePart::End);
    assert!(task.effects.is_empty());
    assert_eq!(h.state(s, "name"), Value::text(""));
    h.click(s);
    http_reply(&mut h, 2, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    http_reply(
        &mut h,
        2,
        desen_frame::ResponsePart::Chunk { bytes: br#"{"user":{"name":"Ada"},"token":null}"#.to_vec() },
    );
    let task = http_reply(&mut h, 2, desen_frame::ResponsePart::End);
    assert_eq!(task.effects.len(), 1);
    assert!(matches!(task.effects[0], Effect::Request(Request::Http(_))));
    assert!(h.diagnostics().is_empty());
}

#[test]
fn paginated_source_initial_reply_sets_more_and_reload_starts_at_first_cursor() {
    let design =
        "thing s\n  data.binding: { $items = numbers() }\n  interaction.pointer.click: reload $items\n";
    let contract = "data numbers(): list<number>\n  paginated: true\n";
    let package = package("s", &[("screens/s.dsn", design), ("contract.dsn", contract)]);
    let unsupported = crate::compile::Program::unimplemented(&package);
    assert!(unsupported.is_empty(), "source capability admission: {unsupported:?}");
    let mut rt = Runtime::new(&package).unwrap();
    let bindings=br#"{"desen":1,"package":"test/app","api":"https://api.example.test","data":{"numbers":{"get":"/numbers","page":{"kind":"cursor","param":"cursor","items":"/items","next":"/next"}}}}"#;
    rt.set_bindings(&package, Some(bindings));
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1_000.0));
    let mut h = Harness { rt, host, time: 1_000.0, launched };
    let thing = h.find("screens/s.dsn#s");
    let requests: Vec<_> = h
        .launched
        .effects
        .iter()
        .filter_map(|effect| match effect {
            Effect::Request(Request::Http(request)) => Some(request),
            _ => None,
        })
        .collect();
    let [request] = requests.as_slice() else {
        panic!("exactly one first-page HTTP request: {:?}", h.launched.effects)
    };
    assert_eq!(request.id, 1);
    assert_eq!(h.launched.effects.len(), 2, "one HTTP request plus initial navigation");
    assert!(h.launched.effects.iter().any(|effect| matches!(
        effect,
        Effect::Request(Request::Navigation {
            operation: desen_frame::NavigationOperation::Replace,
            input: None,
            ..
        })
    )));
    assert_eq!(request.url, "https://api.example.test/numbers");
    http_reply(&mut h, 1, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    http_reply(
        &mut h,
        1,
        desen_frame::ResponsePart::Chunk { bytes: br#"{"items":[1],"next":"cursor-2"}"#.to_vec() },
    );
    http_reply(&mut h, 1, desen_frame::ResponsePart::End);
    let Value::Record(fields) = h.source_fields(thing, "items") else { panic!() };
    assert_eq!(fields.get("more"), Some(&Value::Boolean(true)));
    assert_eq!(fields.get("value"), Some(&Value::list(vec![Value::Number(1.0)])));
    let (_, task) = h.click(thing);
    let [Effect::Request(Request::Http(request))] = task.effects.as_slice() else { panic!() };
    assert_eq!(request.url, "https://api.example.test/numbers");
    assert!(h.diagnostics().is_empty());
}

/// This uses only pre-existing Runtime/DataReply/File/HttpBody APIs.
/// BASE reaches the first state assertion: a metadata-only selected file
/// is incorrectly rejected before the upload is invoked. Multipart/JSON
/// branches below are downstream GREEN acceptance, not separate BASE RED.
#[test]
fn metadata_only_file_keeps_real_size_and_reference_for_multipart() {
    let source = "thing s\n  state.local: { $pick: handle<list<file>>?, $files: list<file> = [], $picked: symbol = pending, $size = 0, $h: handle<none>?, $json: handle<none>?, $kind: symbol? }\n  interaction.pointer.click: set $pick = invoke system.file.open()\n  network.response($pick): if event.status == success and event.result != none then [set $files = event.result, set $picked = success, set $size = event.result[0].size]\n  interaction.pointer.double-click: set $h = invoke upload(content: $files)\n  interaction.pointer.context: set $json = invoke json(content: $files)\n  network.response($json): set $kind = event.error.kind\n";
    let contract = "action upload(content: list<file>): none\naction json(content: list<file>): none\n";
    let package = package("s", &[("screens/s.dsn", source), ("contract.dsn", contract)]);
    let mut h = Harness::launch(&package);
    h.rt.set_bindings(&package, Some(br#"{"desen":1,"package":"test/app","api":"https://api.example.test","actions":{"upload":{"post":"/upload","body":"multipart"},"json":{"post":"/json"}}}"#));
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    let size = crate::binding::RESPONSE_SIZE as u64 + 1;
    reply(
        &mut h,
        1,
        DataPart::End {
            value: ReplyValue::List(vec![ReplyValue::File(File {
                reference: 77,
                name: "large.bin".into(),
                mime_type: "application/octet-stream".into(),
                size,
                bytes: None,
            })]),
        },
    );
    assert_eq!(
        h.state(s, "picked"),
        Value::symbol("success"),
        "a file reference without inline bytes is still a selected file"
    );
    assert_eq!(h.state(s, "size"), Value::Number(size as f64));
    let Value::List(files) = h.state(s, "files") else { panic!("selected file list") };
    let Value::File(file) = &files[0] else { panic!("selected file") };
    assert_eq!(file.bytes(), None);
    let (_, task) = h.fire(s, "interaction.pointer.double-click", Payload::none());
    let [Effect::Request(Request::Http(request))] = task.effects.as_slice() else {
        panic!("real multipart request missing: {:?}", task.effects)
    };
    let Some(desen_frame::HttpBody::Multipart(parts)) = &request.body else { panic!("multipart body") };
    assert_eq!(parts.len(), 1);
    assert_eq!(
        parts[0].content,
        desen_frame::PartContent::File(desen_frame::File {
            reference: 77,
            name: "large.bin".into(),
            mime_type: "application/octet-stream".into(),
            size,
            bytes: None,
        })
    );
    let (_, task) = h.fire(s, "interaction.pointer.context", Payload::none());
    assert!(task.effects.is_empty(), "JSON cannot fabricate absent bytes");
    assert_eq!(h.state(s, "kind"), Value::symbol("network"));
    assert!(h.diagnostics().iter().any(|message| message.starts_with("R7303")));
}

/// BASE34 refuses stream admission; only an A4 pre-fix integration can
/// independently reach the long-comment framing failure. Do not call
/// later assertions BASE semantic proof before that real run exists.
#[test]
fn long_ignored_sse_lines_do_not_consume_the_data_chunk_budget() {
    for prefix in [b":".as_slice(), b"id:".as_slice(), b"retry:".as_slice(), b"unknown:".as_slice()] {
        let mut h = streaming(STREAM_SOURCE, "sse");
        let s = h.find("screens/s.dsn#s");
        h.click(s);
        http_reply(&mut h, 1, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
        let mut bytes = prefix.to_vec();
        bytes.resize(crate::binding::RESPONSE_SIZE + 32, b'x');
        bytes.extend_from_slice(b"\n\ndata: {\"text\":\"ok\"}\n\n");
        http_reply(&mut h, 1, desen_frame::ResponsePart::Chunk { bytes });
        assert_eq!(h.state(s, "seen"), Value::text("ok"));
        assert_eq!(h.state(s, "chunks"), Value::Number(1.0));
        http_reply(&mut h, 1, desen_frame::ResponsePart::End);
        assert_eq!(h.state(s, "done"), Value::Number(1.0));
        assert!(h.diagnostics().is_empty());
    }
}

#[test]
fn stream_chunk_handle_followups_settle_before_the_next_chunk() {
    let design = STREAM_SOURCE
        .replace("$done = 0", "$done = 0, $bad: handle<none>?")
        .replace("increment $chunks]", "increment $chunks, set $bad = invoke reject()]")
        + "  network.response($bad): set $seen = \"{$seen}!\"\n";
    let contract = "action read(): stream<{ text: text }>\naction reject(): none\n";
    let package = package("s", &[("screens/s.dsn", &design), ("contract.dsn", contract)]);
    let unsupported = crate::compile::Program::unimplemented(&package);
    assert!(unsupported.is_empty(), "stream capability admission: {unsupported:?}");
    let mut rt = Runtime::new(&package).unwrap();
    rt.set_bindings(&package, Some(br#"{"desen":1,"package":"test/app","api":"https://api.example.test","actions":{"read":{"get":"/stream","stream":"ndjson"}}}"#));
    let mut host: Box<dyn Host> = Box::new(NoHost);
    let launched = rt.launch(&mut *host, LaunchOptions::headless(7, 1_000.0));
    let mut h = Harness { rt, host, time: 1_000.0, launched };
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    http_reply(&mut h, 1, desen_frame::ResponsePart::Head { status: 200, headers: vec![] });
    http_reply(
        &mut h,
        1,
        desen_frame::ResponsePart::Chunk { bytes: b"{\"text\":\"a\"}\n{\"text\":\"b\"}\n".to_vec() },
    );
    assert_eq!(
        h.state(s, "seen"),
        Value::text("a!b!"),
        "each chunk's immediate failed handle delivery precedes the next chunk"
    );
    assert_eq!(h.state(s, "chunks"), Value::Number(2.0));
    assert_eq!(h.diagnostics().iter().filter(|message| message.starts_with("R7302")).count(), 2);
}
