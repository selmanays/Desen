//! Public Engine/Frame regressions; the test feeds real protocol responses.
use crate::base::archive::{Archive, Entry};
use crate::engine::{Engine, Reply, default_environment};
use crate::value::Value;
use desen_frame::{
    ClipboardCommand, ClipboardInput, EnvironmentUpdate, Input, InputKind, Launch, Load, Message,
    MessageBody, Request, Resource, Response, ResponsePart, TickOutput, Viewport,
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
        Entry { path: "assets/images/art.png".into(), bytes: PNG.to_vec() },
        Entry { path: "assets/images/art@2x.png".into(), bytes: HIGH.to_vec() },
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
fn a_fill_only_url_has_a_real_request_without_overwriting_content_status() {
    let source = SOURCE.replace("  content.image:", "  appearance.fill.image:");
    let (mut engine, out) = launch(&source, None);
    fetch(&out, URL);
    status(&mut engine, "empty");
}
#[test]
fn content_and_fill_share_the_real_url_until_both_source_uses_release_it() {
    let source=SOURCE.replace("  content.image: \"https://images.example/art.png\"","  state.local: { $content: text? = \"https://images.example/art.png\", $fill: text? = \"https://images.example/art.png\" }\n  content.image: $content\n  appearance.fill.image: $fill\n  manipulation.clipboard.paste: if event.text == \"fill\" then set $fill = none else set $content = none");
    let (mut engine, out) = launch(&source, None);
    let id = fetch(&out, URL);
    assert_eq!(out.requests.iter().filter(|q| matches!(q, Request::ImageFetch { .. })).count(), 1);
    paste(&mut engine, 4.0, "content");
    let content = clean(&mut engine, 5.0);
    assert_eq!(cancelled(&content, id), 0, "the real fill owner is still mounted");
    status(&mut engine, "empty");
    paste(&mut engine, 6.0, "fill");
    let fill = clean(&mut engine, 7.0);
    assert_eq!(cancelled(&fill, id), 1, "the last source use released the actual transfer");
}
#[test]
fn changing_fill_url_cancels_only_its_actual_request() {
    let source=SOURCE.replace("  content.image: \"https://images.example/art.png\"","  state.local: { $url: text? = \"https://images.example/art.png\" }\n  appearance.fill.image: $url\n  manipulation.clipboard.paste: set $url = event.text");
    let (mut engine, out) = launch(&source, None);
    let old = fetch(&out, URL);
    paste(&mut engine, 4.0, NEXT);
    let changed = clean(&mut engine, 5.0);
    let next = fetch(&changed, NEXT);
    assert_ne!(old, next);
    assert_eq!(cancelled(&changed, old), 1);
    status(&mut engine, "empty");
    respond(&mut engine, 6.0, old, head());
    respond(&mut engine, 7.0, old, ResponsePart::Chunk { bytes: PNG.to_vec() });
    respond(&mut engine, 8.0, old, ResponsePart::End);
    let late = clean(&mut engine, 9.0);
    no_pixels(&late);
}
#[test]
fn density_variant_changes_replace_real_pixels_while_natural_size_stays_logical() {
    let source = SOURCE.replace("\"https://images.example/art.png\"", "art");
    let (mut engine, out) = launch(&source, None);
    let pixels = |out: &TickOutput| {
        out.frame
            .as_ref()
            .and_then(|frame| {
                frame.resources.add.iter().find_map(|r| match r {
                    Resource::Image(image) => Some((image.width, image.height, image.pixels.clone())),
                    _ => None,
                })
            })
            .expect("actual selected image resource")
    };
    assert_eq!(pixels(&out), (1, 1, vec![0, 0, 0, 255]));
    for (time, density, width, gray) in [(4.0, 2.0, 2, 128), (6.0, 1.0, 1, 0)] {
        engine.send(Message {
            t: time,
            body: MessageBody::Environment(EnvironmentUpdate {
                density: Some(density),
                ..EnvironmentUpdate::default()
            }),
        });
        let changed = clean(&mut engine, time + 1.0);
        assert_eq!(
            pixels(&changed),
            (width, width, [gray, gray, gray, 255].repeat((width * width) as usize))
        );
        status(&mut engine, "ready");
        assert_eq!(
            engine.state(ROOT, "natural"),
            Some(Value::record(
                [("width".into(), Value::Number(1.0)), ("height".into(), Value::Number(1.0))]
                    .into_iter()
                    .collect()
            ))
        );
    }
}
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0, 58,
    126, 155, 85, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2, 0, 1, 72, 175, 164, 113, 0, 0,
    0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];

const HIGH: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 0, 0, 0, 0, 87,
    221, 82, 248, 0, 0, 0, 14, 73, 68, 65, 84, 120, 156, 99, 104, 104, 96, 104, 104, 0, 0, 6, 6, 2, 1, 44,
    193, 80, 215, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
