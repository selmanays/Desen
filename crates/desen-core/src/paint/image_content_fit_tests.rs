//! Existing Engine API: compare actual independent content contributions.
use crate::base::archive::{Archive, Entry};
use crate::engine::{Engine, Reply, default_environment};
use desen_frame::{
    Launch, Load, Message, MessageBody, NetworkFailure, Request, Resource, Response, ResponsePart,
    TickOutput, Viewport,
};
const ID: &str = "screens/app.dsn#app/sample";
const URL: &str = "https://images.example/art.png";
const TEXT: &str = "Text wider than this picture";
fn tick(engine: &mut Engine, t: f64) -> TickOutput {
    let Reply::Tick(out) = engine.send(Message { t, body: MessageBody::Tick }) else { panic!("tick") };
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    *out
}
fn launch(width: f64, fields: &str) -> (Engine, TickOutput) {
    let fields = fields.lines().map(|line| format!("    {line}\n")).collect::<String>();
    let source = format!(
        "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: {width}\n  geometry.size.height: 256\n  layout.distribution.alignment: start\n  thing sample\n{fields}"
    );
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/images\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n"
                .to_vec(),
        },
        Entry { path: "pages/app.dsn".into(), bytes: source.into_bytes() },
        Entry { path: "assets/images/art.png".into(), bytes: PNG.to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load")
    };
    assert!(load.ok, "{:#?}", load.diagnostics);
    let mut environment = default_environment();
    environment.viewport =
        Viewport { width: width.max(256.0), height: 256.0, safe_area: environment.viewport.safe_area };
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
    let out = tick(&mut engine, 3.0);
    (engine, out)
}
fn bounds(engine: &Engine) -> (f64, f64) {
    let b = engine.bounds(engine.find(ID).expect("actual authored sample")).expect("settled bounds");
    (b.width, b.height)
}
fn text_fields(text: &str) -> String {
    format!("content.text.value: {text:?}")
}
fn expected(width: f64, text: &str, image_fields: &str, image_size: (f64, f64)) -> ((f64, f64), String) {
    let (text_only, _) = launch(width, &text_fields(text));
    let text_bounds = bounds(&text_only);
    let (image_only, out) = launch(width, image_fields);
    assert_eq!(bounds(&image_only), image_size, "the real PNG/crop contributes its natural fit size");
    let image = out
        .frame
        .as_ref()
        .and_then(|frame| {
            frame.resources.add.iter().find_map(|resource| match resource {
                Resource::Image(image) => Some(image),
                _ => None,
            })
        })
        .expect("actual core image resource");
    assert_eq!((image.width, image.height), (64, 80));
    assert_eq!(&image.pixels[..4], &[128, 128, 128, 255]);
    (
        (text_bounds.0.max(image_size.0), text_bounds.1.max(image_size.1)),
        format!("{}\n{image_fields}", text_fields(text)),
    )
}
#[test]
fn text_and_image_fit_take_the_largest_contribution_on_each_axis() {
    let (want, fields) = expected(256.0, TEXT, "content.image: art", (64.0, 80.0));
    let (engine, _) = launch(256.0, &fields);
    assert_eq!(bounds(&engine), want, "visible text cannot suppress the image's fit contribution");
}
#[test]
fn mixed_content_fits_each_natural_image_to_the_actual_available_width() {
    let (want, fields) = expected(32.0, "x", "content.image: art", (32.0, 40.0));
    let (engine, _) = launch(32.0, &fields);
    assert_eq!(bounds(&engine), want);
}
#[test]
fn mixed_content_uses_the_cropped_image_fit_and_keeps_text() {
    let image = "content.image: art\ncontent.image.crop: { x: 0.25, y: 0.25, width: 0.5, height: 0.5 }";
    let (want, fields) = expected(256.0, TEXT, image, (32.0, 40.0));
    let (engine, _) = launch(256.0, &fields);
    assert_eq!(bounds(&engine), want);
}
fn fetch(out: &TickOutput) -> u64 {
    let ids: Vec<_> = out
        .requests
        .iter()
        .filter_map(|q| match q {
            Request::ImageFetch { id, url } if url == URL => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(ids.len(), 1, "real URL request: {:#?}", out.requests);
    ids[0]
}
fn response(engine: &mut Engine, t: f64, id: u64, part: ResponsePart) {
    engine.send(Message { t, body: MessageBody::Response(Response { request: id, part }) });
}
#[test]
fn completed_literal_url_adds_its_fit_without_losing_existing_text() {
    let (text_only, _) = launch(256.0, &text_fields(TEXT));
    let initial = bounds(&text_only);
    let (mut engine, out) = launch(256.0, &format!("{}\ncontent.image: {URL:?}", text_fields(TEXT)));
    let id = fetch(&out);
    assert_eq!(bounds(&engine), initial);
    response(&mut engine, 4.0, id, ResponsePart::Head { status: 200, headers: vec![] });
    response(&mut engine, 5.0, id, ResponsePart::Chunk { bytes: PNG.to_vec() });
    response(&mut engine, 6.0, id, ResponsePart::End);
    tick(&mut engine, 7.0);
    assert_eq!(
        bounds(&engine),
        (initial.0.max(64.0), initial.1.max(80.0)),
        "a ready resource wakes retained layout even when its literal source is unchanged"
    );
}
#[test]
fn failed_literal_url_leaves_the_actual_text_fit_in_place() {
    let (text_only, _) = launch(256.0, &text_fields(TEXT));
    let initial = bounds(&text_only);
    let (mut engine, out) = launch(256.0, &format!("{}\ncontent.image: {URL:?}", text_fields(TEXT)));
    let id = fetch(&out);
    response(&mut engine, 4.0, id, ResponsePart::Error { reason: NetworkFailure::Network });
    let failed = tick(&mut engine, 5.0);
    assert_eq!(bounds(&engine), initial);
    assert!(failed.frame.as_ref().is_none_or(|frame| {
        !frame.resources.add.iter().any(|resource| matches!(resource, Resource::Image(_)))
    }));
}
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 64, 0, 0, 0, 80, 8, 0, 0, 0, 0,
    140, 212, 44, 153, 0, 0, 0, 44, 73, 68, 65, 84, 120, 156, 237, 204, 49, 1, 0, 0, 12, 2, 32, 163, 27, 221,
    16, 59, 7, 1, 72, 143, 34, 16, 8, 4, 2, 129, 64, 32, 16, 8, 4, 2, 129, 64, 32, 16, 8, 190, 4, 3, 8, 26,
    0, 151, 159, 160, 21, 79, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
