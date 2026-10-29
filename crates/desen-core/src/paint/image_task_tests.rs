//! Old Engine/Frame API regressions for real TASK readiness and density.
use crate::base::archive::{Archive, Entry};
use crate::engine::{Engine, Reply, default_environment};
use crate::value::Value;
use desen_frame::{
    ClipboardCommand, ClipboardInput, File, Input, InputKind, Launch, Load, Message, MessageBody, Resource,
    TickOutput, Viewport,
};
const ROOT: &str = "screens/app.dsn#app";
fn tick(engine: &mut Engine, t: f64) -> TickOutput {
    let Reply::Tick(out) = engine.send(Message { t, body: MessageBody::Tick }) else { panic!("tick") };
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    *out
}
fn launch(source: &str, assets: &[(&str, &[u8])], density: f64) -> (Engine, TickOutput) {
    let mut entries = vec![
        Entry {
            path: "package.dsn".into(),
            bytes: b"desen 1\n\npackage test/images\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n"
                .to_vec(),
        },
        Entry { path: "pages/app.dsn".into(), bytes: source.as_bytes().to_vec() },
    ];
    entries.extend(assets.iter().map(|(path, bytes)| Entry { path: (*path).into(), bytes: bytes.to_vec() }));
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load")
    };
    assert!(load.ok, "{:#?}", load.diagnostics);
    let mut environment = default_environment();
    environment.density = density;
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
    let out = tick(&mut engine, 3.0);
    (engine, out)
}
fn source(extra: &str) -> String {
    format!("page app\n\nthing app\n  structure.screen: true\n  geometry.size: 16\n{extra}")
}
#[test]
fn package_image_is_ready_when_lifecycle_mount_runs() {
    let source = source(
        "  content.image: art\n  state.local: { $seen: symbol = empty }\n  lifecycle.mount: set $seen = self.content.image.status\n",
    );
    let (mut engine, _) = launch(&source, &[("assets/images/art.png", LOW)], 1.0);
    assert_eq!(
        engine.state(ROOT, "seen"),
        Some(Value::symbol("ready")),
        "layout cannot repair an earlier lifecycle.mount observation"
    );
}
const FILE_SOURCE: &str = "  state.local: { $picked: file?, $seen: symbol = empty }\n  content.image: $picked\n  manipulation.clipboard.paste: set $picked = first(event.files)\n  logic.when($picked, changes): if event.value != none then set $seen = self.content.image.status\n";
fn file_assignment(bytes: Option<Vec<u8>>, size: u64, expected: &str) {
    let (mut engine, _) = launch(&source(FILE_SOURCE), &[], 1.0);
    engine.send(Message {
        t: 4.0,
        body: MessageBody::Input(Input {
            id: 1,
            kind: InputKind::Clipboard(ClipboardInput {
                command: ClipboardCommand::Paste,
                text: None,
                files: vec![File {
                    reference: 17,
                    name: "picked.png".into(),
                    mime_type: "image/png".into(),
                    size,
                    bytes,
                }],
            }),
        }),
    });
    let out = tick(&mut engine, 5.0);
    assert!(
        matches!(engine.state(ROOT, "picked"), Some(Value::File(_))),
        "the real paste FileRef reached authored state"
    );
    assert_eq!(
        engine.state(ROOT, "seen"),
        Some(Value::symbol(expected)),
        "the assignment TASK settles image status before dependent watchers"
    );
    if expected == "ready" {
        assert!(
            out.frame.as_ref().is_some_and(|frame| frame
                .resources
                .add
                .iter()
                .any(|r| matches!(r, Resource::Image(_))))
        );
    }
}
#[test]
fn assigned_file_is_ready_in_the_assignment_task() {
    file_assignment(Some(LOW.to_vec()), LOW.len() as u64, "ready");
}
#[test]
fn metadata_only_file_is_error_in_the_assignment_task() {
    file_assignment(None, 123, "error");
}
#[test]
fn corrupt_runtime_file_is_error_without_becoming_a_package_load_failure() {
    let mut bad = LOW.to_vec();
    bad[29] ^= 1;
    let size = bad.len() as u64;
    file_assignment(Some(bad), size, "error");
}
#[test]
fn actual_environment_density_selects_the_matching_package_variant() {
    let source =
        source("  content.image: art\n  state.derived: { $natural = self.content.image.natural-size }\n");
    let (mut engine, out) =
        launch(&source, &[("assets/images/art.png", LOW), ("assets/images/art@2x.png", HIGH)], 2.0);
    let image = out
        .frame
        .as_ref()
        .unwrap()
        .resources
        .add
        .iter()
        .find_map(|r| match r {
            Resource::Image(image) => Some(image),
            _ => None,
        })
        .expect("actual image resource");
    assert_eq!((image.width, image.height), (2, 2));
    assert_eq!(image.pixels, [128, 128, 128, 255].repeat(4));
    assert_eq!(
        engine.state(ROOT, "natural"),
        Some(Value::record(
            [("width".into(), Value::Number(1.0)), ("height".into(), Value::Number(1.0))]
                .into_iter()
                .collect()
        ))
    );
}
const LOW: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 1, 0, 0, 0, 1, 8, 0, 0, 0, 0, 58,
    126, 155, 85, 0, 0, 0, 10, 73, 68, 65, 84, 120, 156, 99, 96, 0, 0, 0, 2, 0, 1, 72, 175, 164, 113, 0, 0,
    0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
const HIGH: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 2, 0, 0, 0, 2, 8, 0, 0, 0, 0, 87,
    221, 82, 248, 0, 0, 0, 14, 73, 68, 65, 84, 120, 156, 99, 104, 104, 96, 104, 104, 0, 0, 6, 6, 2, 1, 44,
    193, 80, 215, 0, 0, 0, 0, 73, 69, 78, 68, 174, 66, 96, 130,
];
