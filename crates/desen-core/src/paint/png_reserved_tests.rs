use crate::base::archive::{Archive, Entry};
use crate::engine::{Engine, Reply, default_environment};
use crate::value::Value;
use desen_frame::{Frame, Launch, Load, Message, MessageBody, Resource, Viewport};

fn engine_image(bytes: &[u8], width: u32, height: u32) -> (Engine, Frame) {
    let source = format!(
        "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: {width}\n  geometry.size.height: {height}\n  content.image: art\n  content.image.fit: stretch\n  content.image.sampling: pixelated\n  state.derived: {{ $status = self.content.image.status, $natural = self.content.image.natural-size }}\n"
    );
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/images\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n"
                .to_vec(),
        },
        Entry { path: "pages/app.dsn".into(), bytes: source.into_bytes() },
        Entry { path: "assets/images/art.png".into(), bytes: bytes.to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load result")
    };
    assert!(result.ok, "{:#?}", result.diagnostics);
    let mut environment = default_environment();
    environment.density = 1.0;
    environment.viewport = Viewport {
        width: f64::from(width),
        height: f64::from(height),
        safe_area: environment.viewport.safe_area,
    };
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
    let Reply::Tick(output) = engine.send(Message { t: 3.0, body: MessageBody::Tick }) else {
        panic!("tick result")
    };
    assert!(output.diagnostics.is_empty(), "{:#?}", output.diagnostics);
    (engine, output.frame.unwrap())
}
fn check(bytes: &[u8], expected: &[u8], width: u32, height: u32) {
    let (mut engine, frame) = engine_image(bytes, width, height);
    let image = frame
        .resources
        .add
        .iter()
        .find_map(|r| match r {
            Resource::Image(i) => Some(i),
            _ => None,
        })
        .expect("real package image must become a decoded Frame resource");
    assert_eq!((image.width, image.height), (width, height));
    assert_eq!(image.pixels, expected);
    assert_eq!(engine.state("screens/app.dsn#app", "status"), Some(Value::symbol("ready")));
    let mut pixels = vec![0; expected.len()];
    let report = desen_render_cpu::Renderer::new().render(&frame, &mut pixels).unwrap();
    assert_eq!(pixels, expected, "source archive to actual renderer pixels");
    assert!(!report.skipped.contains(desen_render_cpu::Skipped::IMAGE));
}

#[test]
fn png_reserved_lowercase_ancillary_is_ignored_without_changing_actual_pixels() {
    check(
        &[
            137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 3, 0, 0, 0, 2, 8, 6, 0, 0,
            0, 157, 116, 102, 26, 0, 0, 0, 34, 118, 112, 97, 103, 118, 101, 114, 115, 105, 111, 110, 45, 105,
            110, 100, 101, 112, 101, 110, 100, 101, 110, 116, 32, 97, 110, 99, 105, 108, 108, 97, 114, 121,
            32, 100, 97, 116, 97, 57, 21, 116, 237, 0, 0, 0, 37, 73, 68, 65, 84, 120, 1, 1, 26, 0, 229, 255,
            0, 0, 97, 194, 35, 47, 144, 241, 82, 94, 191, 32, 129, 0, 79, 176, 17, 114, 126, 223, 64, 161,
            173, 14, 111, 208, 130, 170, 10, 193, 41, 68, 30, 145, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96,
            130,
        ],
        &[0, 13, 27, 35, 15, 46, 77, 82, 48, 97, 16, 129, 35, 79, 8, 114, 80, 141, 40, 161, 141, 11, 91, 208],
        3,
        2,
    );
}
fn rejected(bytes: &[u8]) {
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/images\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n"
                .to_vec(),
        },
        Entry {
            path: "pages/app.dsn".into(),
            bytes: b"page app\n\nthing app\n  structure.screen: true\n".to_vec(),
        },
        Entry { path: "assets/images/art.png".into(), bytes: bytes.to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let Reply::Load(result) = Engine::new()
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("LOAD reply")
    };
    assert!(!result.ok, "an unknown critical type or corrupt CRC is still rejected");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.code == "D6302" && d.message.starts_with("assets/images/art.png: "))
    );
}
#[test]
fn png_unknown_critical_type_still_rejects_with_a_lowercase_reserved_bit() {
    rejected(&[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 3, 0, 0, 0, 2, 8, 6, 0, 0, 0,
        157, 116, 102, 26, 0, 0, 0, 34, 86, 112, 97, 103, 118, 101, 114, 115, 105, 111, 110, 45, 105, 110,
        100, 101, 112, 101, 110, 100, 101, 110, 116, 32, 97, 110, 99, 105, 108, 108, 97, 114, 121, 32, 100,
        97, 116, 97, 137, 1, 148, 118, 0, 0, 0, 37, 73, 68, 65, 84, 120, 1, 1, 26, 0, 229, 255, 0, 0, 97,
        194, 35, 47, 144, 241, 82, 94, 191, 32, 129, 0, 79, 176, 17, 114, 126, 223, 64, 161, 173, 14, 111,
        208, 130, 170, 10, 193, 41, 68, 30, 145, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ]);
}
#[test]
fn png_ignored_ancillary_still_requires_a_valid_crc() {
    rejected(&[
        137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 3, 0, 0, 0, 2, 8, 6, 0, 0, 0,
        157, 116, 102, 26, 0, 0, 0, 34, 118, 112, 97, 103, 118, 101, 114, 115, 105, 111, 110, 45, 105, 110,
        100, 101, 112, 101, 110, 100, 101, 110, 116, 32, 97, 110, 99, 105, 108, 108, 97, 114, 121, 32, 100,
        97, 116, 97, 56, 21, 116, 237, 0, 0, 0, 37, 73, 68, 65, 84, 120, 1, 1, 26, 0, 229, 255, 0, 0, 97,
        194, 35, 47, 144, 241, 82, 94, 191, 32, 129, 0, 79, 176, 17, 114, 126, 223, 64, 161, 173, 14, 111,
        208, 130, 170, 10, 193, 41, 68, 30, 145, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
    ]);
}
