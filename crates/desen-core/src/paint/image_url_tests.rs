//! Public Engine/Frame regressions; the test feeds real protocol responses.
use crate::base::archive::{Archive, Entry};
use crate::engine::{Engine, Reply, default_environment};
use crate::value::Value;
use desen_frame::{
    ClipboardCommand, ClipboardInput, Input, InputKind, Launch, Load, Message, MessageBody, Request,
    Resource, Response, ResponsePart, TickOutput, Viewport,
};
const ROOT: &str = "screens/app.dsn#app";
const URL: &str = "https://images.example/art.png";
const NEXT: &str = "https://images.example/next.png";
const SOURCE: &str = "page app\n\nthing app\n  structure.screen: true\n  geometry.size: 16\n  content.image: \"https://images.example/art.png\"\n  state.derived: { $status = self.content.image.status, $natural = self.content.image.natural-size }\n";
fn tick(engine: &mut Engine, t: f64) -> TickOutput {
    let Reply::Tick(out) = engine.send(Message { t, body: MessageBody::Tick }) else { panic!("tick") };
    *out
}
fn clean(engine: &mut Engine, t: f64) -> TickOutput {
    let out = tick(engine, t);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    out
}
fn launch(source: &str, bindings: Option<&[u8]>) -> (Engine, TickOutput) {
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/images\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n"
                .to_vec(),
        },
        Entry { path: "pages/app.dsn".into(), bytes: source.as_bytes().to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine.send(Message {
        t: 1.0,
        body: MessageBody::Load(Load { archive, hash: None, bindings: bindings.map(<[u8]>::to_vec) }),
    }) else {
        panic!("load")
    };
    assert!(load.ok, "{:#?}", load.diagnostics);
    let mut environment = default_environment();
    environment.viewport = Viewport { width: 16.0, height: 16.0, safe_area: environment.viewport.safe_area };
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment,
            storage: vec![],
            deep_link: None,
            cursors: vec![],
        }),
    });
    let out = clean(&mut engine, 3.0);
    (engine, out)
}
fn fetch(out: &TickOutput, url: &str) -> u64 {
    let ids: Vec<_> = out
        .requests
        .iter()
        .filter_map(|q| match q {
            Request::ImageFetch { id, url: actual } if actual == url => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(ids.len(), 1, "one actual image-fetch for the authored source: {:#?}", out.requests);
    ids[0]
}
fn status(engine: &mut Engine, want: &str) {
    assert_eq!(engine.state(ROOT, "status"), Some(Value::symbol(want)));
}
fn respond(engine: &mut Engine, t: f64, id: u64, part: ResponsePart) {
    engine.send(Message { t, body: MessageBody::Response(Response { request: id, part }) });
}
fn head() -> ResponsePart {
    ResponsePart::Head { status: 200, headers: vec![] }
}
fn paste(engine: &mut Engine, t: f64, text: &str) {
    engine.send(Message {
        t,
        body: MessageBody::Input(Input {
            id: t as u64,
            kind: InputKind::Clipboard(ClipboardInput {
                command: ClipboardCommand::Paste,
                text: Some(text.into()),
                files: vec![],
            }),
        }),
    });
}
fn cancelled(out: &TickOutput, id: u64) -> usize {
    out.requests.iter().filter(|q| matches!(q,Request::HttpCancel{id:actual} if *actual==id)).count()
}
fn no_pixels(out: &TickOutput) {
    assert!(
        out.frame.as_ref().is_none_or(|frame| !frame
            .resources
            .add
            .iter()
            .any(|r| matches!(r, Resource::Image(_))))
    );
}
#[test]
fn literal_url_waits_for_end_then_wakes_retained_paint_with_real_decoded_pixels() {
    let (mut engine, out) = launch(SOURCE, None);
    let id = fetch(&out, URL);
    status(&mut engine, "loading");
    no_pixels(&out);
    respond(&mut engine, 4.0, id, head());
    respond(&mut engine, 5.0, id, ResponsePart::Chunk { bytes: PNG.to_vec() });
    let waiting = clean(&mut engine, 6.0);
    status(&mut engine, "loading");
    no_pixels(&waiting);
    respond(&mut engine, 7.0, id, ResponsePart::End);
    let ready = clean(&mut engine, 8.0);
    status(&mut engine, "ready");
    let image = ready
        .frame
        .as_ref()
        .expect("a literal source must repaint when its real response completes")
        .resources
        .add
        .iter()
        .find_map(|r| match r {
            Resource::Image(image) => Some(image),
            _ => None,
        })
        .expect("core-decoded image");
    assert_eq!((image.width, image.height), (1, 1));
    assert_eq!(image.pixels, [0, 0, 0, 255]);
    assert_eq!(
        engine.state(ROOT, "natural"),
        Some(Value::record(
            [("width".into(), Value::Number(1.0)), ("height".into(), Value::Number(1.0))]
                .into_iter()
                .collect()
        ))
    );
    let still = clean(&mut engine, 9.0);
    assert!(!still.requests.iter().any(|q| matches!(q, Request::ImageFetch { .. })));
    assert!(still.frame.is_none(), "an unchanged ready image does not force another Frame");
}
#[test]
fn source_change_cancels_the_real_old_id_and_ignores_its_late_response() {
    let source=SOURCE.replace("  content.image: \"https://images.example/art.png\"","  state.local: { $url: text? = \"https://images.example/art.png\" }\n  content.image: $url\n  manipulation.clipboard.paste: set $url = event.text");
    let (mut engine, out) = launch(&source, None);
    let old = fetch(&out, URL);
    paste(&mut engine, 4.0, NEXT);
    let changed = clean(&mut engine, 5.0);
    let next = fetch(&changed, NEXT);
    assert_ne!(old, next);
    assert_eq!(cancelled(&changed, old), 1);
    respond(&mut engine, 6.0, old, head());
    respond(&mut engine, 7.0, old, ResponsePart::Chunk { bytes: PNG.to_vec() });
    respond(&mut engine, 8.0, old, ResponsePart::End);
    let late = clean(&mut engine, 9.0);
    status(&mut engine, "loading");
    no_pixels(&late);
    respond(&mut engine, 10.0, next, head());
    respond(&mut engine, 11.0, next, ResponsePart::Chunk { bytes: PNG.to_vec() });
    respond(&mut engine, 12.0, next, ResponsePart::End);
    clean(&mut engine, 13.0);
    status(&mut engine, "ready");
}
#[test]
fn shared_url_fetch_lives_until_its_last_actual_mount_releases_it() {
    let source = "page app\n\nthing app\n  structure.screen: true\n  geometry.size: 16\n  state.local: { $left: boolean = true, $right: boolean = true }\n  manipulation.clipboard.paste: if event.text == \"left\" then set $left = false else set $right = false\n  thing first\n    existence.mounted: $left\n    geometry.size: 4\n    content.image: \"https://images.example/art.png\"\n  thing second\n    existence.mounted: $right\n    geometry.size: 4\n    content.image: \"https://images.example/art.png\"\n";
    let (mut engine, out) = launch(source, None);
    let id = fetch(&out, URL);
    assert_eq!(out.requests.iter().filter(|q| matches!(q, Request::ImageFetch { .. })).count(), 1);
    paste(&mut engine, 4.0, "left");
    let first = clean(&mut engine, 5.0);
    assert_eq!(cancelled(&first, id), 0);
    assert!(!first.requests.iter().any(|q| matches!(q, Request::ImageFetch { .. })));
    paste(&mut engine, 6.0, "right");
    let last = clean(&mut engine, 7.0);
    assert_eq!(cancelled(&last, id), 1);
    respond(&mut engine, 8.0, id, head());
    respond(&mut engine, 9.0, id, ResponsePart::Chunk { bytes: PNG.to_vec() });
    respond(&mut engine, 10.0, id, ResponsePart::End);
    let late = clean(&mut engine, 11.0);
    no_pixels(&late);
}
#[test]
fn media_origins_and_runtime_schemes_control_actual_image_requests() {
    let allowed = br#"{"desen":1,"package":"test/images","media":["https://images.example"]}"#;
    let (mut engine, out) = launch(SOURCE, Some(allowed));
    fetch(&out, URL);
    status(&mut engine, "loading");
    for bindings in [
        br#"{"desen":1,"package":"test/images","media":[]}"#.as_slice(),
        br#"{"desen":1,"package":"test/images","media":["https://other.example"]}"#.as_slice(),
    ] {
        let (mut denied, out) = launch(SOURCE, Some(bindings));
        assert!(!out.requests.iter().any(|q| matches!(q, Request::ImageFetch { .. })));
        status(&mut denied, "error");
    }
    for url in ["http://127.0.0.1:8000/art.png", "https://user@images.example/art.png", "file:///tmp/art.png"]
    {
        let source = SOURCE.replace(
            "  content.image: \"https://images.example/art.png\"",
            &format!("  state.local: {{ $url: text = {url:?} }}\n  content.image: $url"),
        );
        let (mut denied, out) = launch(&source, None);
        assert!(!out.requests.iter().any(|q| matches!(q, Request::ImageFetch { .. })));
        status(&mut denied, "error");
    }
}
#[test]
fn a_chunk_before_head_is_terminal_and_cancels_the_actual_transfer() {
    let (mut engine, out) = launch(SOURCE, None);
    let id = fetch(&out, URL);
    respond(&mut engine, 4.0, id, ResponsePart::Chunk { bytes: PNG.to_vec() });
    let bad = clean(&mut engine, 5.0);
    status(&mut engine, "error");
    assert_eq!(cancelled(&bad, id), 1);
    respond(&mut engine, 6.0, id, head());
    respond(&mut engine, 7.0, id, ResponsePart::Chunk { bytes: PNG.to_vec() });
    respond(&mut engine, 8.0, id, ResponsePart::End);
    let late = clean(&mut engine, 9.0);
    status(&mut engine, "error");
    no_pixels(&late);
}
#[test]
fn response_size_failure_reports_r7303_and_releases_the_transfer() {
    let (mut engine, out) = launch(SOURCE, None);
    let id = fetch(&out, URL);
    respond(&mut engine, 4.0, id, head());
    respond(&mut engine, 5.0, id, ResponsePart::Chunk { bytes: vec![0; 16_777_217] });
    let bad = tick(&mut engine, 6.0);
    assert_eq!(bad.diagnostics.iter().filter(|d| d.code == "R7303").count(), 1);
    status(&mut engine, "error");
    assert_eq!(cancelled(&bad, id), 1);
    no_pixels(&bad);
}
#[test]
fn an_undecodable_response_is_image_error_after_terminal_end() {
    let (mut engine, out) = launch(SOURCE, None);
    let id = fetch(&out, URL);
    respond(&mut engine, 4.0, id, head());
    respond(&mut engine, 5.0, id, ResponsePart::Chunk { bytes: b"not an image".to_vec() });
    respond(&mut engine, 6.0, id, ResponsePart::End);
    let bad = clean(&mut engine, 7.0);
    status(&mut engine, "error");
    no_pixels(&bad);
    assert_eq!(cancelled(&bad, id), 0, "a finished response needs no shell abort");
}
#[test]
fn automatic_images_and_system_requests_share_the_real_monotonic_id_ledger() {
    let source=SOURCE.replace("  state.derived:","  state.local: { $h: handle<list<file>>? }\n  manipulation.clipboard.paste: set $h = invoke system.file.open()\n  state.derived:");
    let (mut engine, out) = launch(&source, None);
    let image = fetch(&out, URL);
    paste(&mut engine, 4.0, "open");
    let request = clean(&mut engine, 5.0);
    let file = request
        .requests
        .iter()
        .find_map(|q| match q {
            Request::FileOpen { id, .. } => Some(*id),
            _ => None,
        })
        .expect("actual file request");
    assert!(file > image, "real requests cannot collide with image ids");
}
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0, 58,
    126, 155, 85, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2, 0, 1, 72, 175, 164, 113, 0, 0,
    0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
