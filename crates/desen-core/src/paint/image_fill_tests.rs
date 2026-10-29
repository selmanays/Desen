//! Existing Engine -> Frame -> CPU assertions for fill layering/placement.
use crate::base::archive::{Archive, Entry};
use crate::engine::{Engine, Reply, default_environment};
use desen_frame::{
    Frame, Launch, Load, Message, MessageBody, Request, Resource, Response, ResponsePart, TickOutput,
    Viewport,
};
const URL: &str = "https://images.example/fill.png";
fn tick(engine: &mut Engine, t: f64) -> TickOutput {
    let Reply::Tick(out) = engine.send(Message { t, body: MessageBody::Tick }) else { panic!("tick") };
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    *out
}
fn launch(fields: &str) -> (Engine, TickOutput) {
    let source = format!("page app\n\nthing app\n  structure.screen: true\n  geometry.size: 8\n{fields}");
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/images\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n"
                .to_vec(),
        },
        Entry { path: "pages/app.dsn".into(), bytes: source.into_bytes() },
        Entry { path: "assets/images/wide.png".into(), bytes: WIDE.to_vec() },
        Entry { path: "assets/images/blue.png".into(), bytes: BLUE.to_vec() },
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
    environment.viewport = Viewport { width: 8.0, height: 8.0, safe_area: environment.viewport.safe_area };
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
fn pixels(frame: &Frame) -> Vec<u8> {
    let mut out = vec![0; 8 * 8 * 4];
    let report = desen_render_cpu::Renderer::new().render(frame, &mut out).unwrap();
    assert!(!report.skipped.contains(desen_render_cpu::Skipped::IMAGE));
    out
}
fn red_resource(frame: &Frame) {
    assert!(frame.resources.add.iter().any(|r|matches!(r,Resource::Image(image) if image.width==4 && image.height==2 && image.pixels==[255,0,0,255].repeat(8))),"the actual fill became a core-decoded resource");
}
#[test]
fn opaque_cover_fill_paints_above_both_color_and_gradient() {
    let (_, out) = launch(
        "  appearance.fill.color: #0000FF\n  appearance.fill.gradient: { kind: linear, angle: 90deg, stops: [{ at: 0, color: #00FF00 }, { at: 1, color: #00FF00 }] }\n  appearance.fill.image: wide\n",
    );
    let frame = out.frame.unwrap();
    red_resource(&frame);
    assert_eq!(pixels(&frame), [255, 0, 0, 255].repeat(64));
}
#[test]
fn contain_fill_alignment_leaves_the_actual_background_bands_visible() {
    let (_, out) = launch(
        "  appearance.fill.color: #0000FF\n  appearance.fill.image: wide\n  appearance.fill.image.fit: contain\n",
    );
    let frame = out.frame.unwrap();
    red_resource(&frame);
    let actual = pixels(&frame);
    let expected: Vec<u8> = (0..8)
        .flat_map(|y| {
            (0..8).flat_map(move |_| if (2..6).contains(&y) { [255, 0, 0, 255] } else { [0, 0, 255, 255] })
        })
        .collect();
    assert_eq!(actual, expected);
}
#[test]
fn fill_image_uses_the_same_rounded_authored_shape_as_solid_fill() {
    let (_, solid) = launch("  appearance.fill.color: #FF0000\n  appearance.border.radius: 4\n");
    let expected = pixels(solid.frame.as_ref().unwrap());
    let (_, image) = launch(
        "  appearance.fill.image: wide\n  appearance.fill.image.fit: stretch\n  appearance.border.radius: 4\n",
    );
    let frame = image.frame.unwrap();
    red_resource(&frame);
    assert_eq!(pixels(&frame), expected);
}
#[test]
fn inset_shadow_then_content_then_border_stay_above_the_fill_image() {
    let (_, out) = launch(
        "  layout.distribution.padding: 2\n  appearance.fill.color: #00FF00\n  appearance.fill.image: wide\n  appearance.fill.image.fit: stretch\n  appearance.effect.shadow: [{ x: 0, y: 0, blur: 0, spread: 3, color: #000000, inset: true }]\n  content.image: blue\n  content.image.fit: stretch\n  appearance.border.width: 1\n  appearance.border.color: #FFFFFF\n",
    );
    let frame = out.frame.unwrap();
    red_resource(&frame);
    let expected: Vec<u8> = (0..8)
        .flat_map(|y| {
            (0..8).flat_map(move |x| {
                if x == 0 || x == 7 || y == 0 || y == 7 {
                    [255, 255, 255, 255]
                } else if (2..6).contains(&x) && (2..6).contains(&y) {
                    [0, 0, 255, 255]
                } else {
                    [0, 0, 0, 255]
                }
            })
        })
        .collect();
    assert_eq!(pixels(&frame), expected);
}
#[test]
fn ready_literal_url_fill_wakes_paint_and_then_keeps_an_unchanged_frame() {
    let (mut engine, out) = launch(&format!(
        "  appearance.fill.color: #0000FF\n  appearance.fill.image: {URL:?}\n  appearance.fill.image.fit: stretch\n"
    ));
    assert_eq!(pixels(out.frame.as_ref().unwrap()), [0, 0, 255, 255].repeat(64));
    let ids: Vec<_> = out
        .requests
        .iter()
        .filter_map(|request| match request {
            Request::ImageFetch { id, url } if url == URL => Some(*id),
            _ => None,
        })
        .collect();
    assert_eq!(ids.len(), 1, "real URL request");
    let id = ids[0];
    for (t, part) in [
        (4.0, ResponsePart::Head { status: 200, headers: vec![] }),
        (5.0, ResponsePart::Chunk { bytes: WIDE.to_vec() }),
        (6.0, ResponsePart::End),
    ] {
        engine.send(Message { t, body: MessageBody::Response(Response { request: id, part }) });
    }
    let ready = tick(&mut engine, 7.0);
    let frame = ready.frame.unwrap();
    red_resource(&frame);
    assert_eq!(pixels(&frame), [255, 0, 0, 255].repeat(64));
    assert!(tick(&mut engine, 8.0).frame.is_none());
}
const WIDE: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 4, 0, 0, 0, 2, 8, 6, 0, 0, 0, 127,
    168, 125, 99, 0, 0, 0, 18, 73, 68, 65, 84, 120, 156, 99, 248, 207, 192, 240, 31, 25, 51, 160, 11, 0, 0,
    15, 33, 15, 241, 4, 55, 198, 159, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
const BLUE: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 6, 0, 0, 0, 31,
    21, 196, 137, 0, 0, 0, 13, 73, 68, 65, 84, 120, 156, 99, 96, 96, 248, 255, 31, 0, 3, 2, 1, 255, 230, 119,
    11, 174, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
