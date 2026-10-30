#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply, default_environment};
use desen_core::value::{FileRef, Value};
use desen_frame::{
    DropInput, DropPhase, Input, InputKind, Launch, Layer, Load, Message, MessageBody, Paint, PartKind,
    Point, Rgba8, SwipeDirection, SwipeInput, TickOutput,
};
fn root_identity(engine: &Engine) -> String {
    engine
        .pipeline()
        .things()
        .find_map(|thing| engine.identity(thing).filter(|identity| identity.ends_with("#app")))
        .expect("actual mounted app identity")
        .to_string()
}
fn tick(engine: &mut Engine, t: f64) -> TickOutput {
    let Reply::Tick(out) = engine.send(Message { t, body: MessageBody::Tick }) else { panic!("real tick") };
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    *out
}
fn start(empty: bool) -> (Engine, TickOutput) {
    let manifest = "desen 1\n\npackage test/app\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: app\n";
    let library = "desen 1\n\npackage acme/widget\n  version: \"0.1.0\"\n  engine: \"1.0\"\n  entry: inner\n";
    let host = r#"page app
thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $drops = 0, $swipes = 0, $files: list<file> = [], $x = 0, $y = 0 }
  manipulation.droppable.accepts: [plain-text]
  manipulation.droppable.drop: [increment $drops, set $files = event.files, set $x = event.position(viewport).x, set $y = event.position(viewport).y]
  interaction.gesture.swipe: increment $swipes

  thing preview
    geometry.size.width: 80
    geometry.size.height: 40
    layout.distribution.padding: 5
    appearance.fill.color: #FFFFFF
    structure.package.source: "acme/widget@0.1.0"
"#;
    let child = r#"page inner
thing inner
  structure.screen: true
  geometry.size.width: 70
  geometry.size.height: 30
  state.local: { $received = false, $files: list<file> = [] }
  manipulation.droppable.accepts: [plain-text, files]
  manipulation.droppable.drop: [set $received = event.position(viewport).x == 15 and event.position(viewport).y == 15, set $files = event.files]
  appearance.fill.color: $received ? #00FF00 : #FF0000
"#;
    let child = if empty {
        child.replace("  structure.screen: true", "  structure.screen: true\n  existence.visible: false")
    } else {
        child.into()
    };
    let files = [
        ("package.dsn", manifest),
        ("pages/app.dsn", host),
        ("embedded/acme/widget@0.1.0/package.dsn", library),
        ("embedded/acme/widget@0.1.0/pages/inner.dsn", child.as_str()),
    ];
    let archive = Archive::from_entries(
        files
            .into_iter()
            .map(|(path, s)| Entry { path: path.into(), bytes: s.as_bytes().to_vec() })
            .collect(),
    )
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load")
    };
    assert!(load.ok, "{:?}", load.diagnostics);
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: default_environment(),
            storage: vec![],
            deep_link: None,
            cursors: vec![],
        }),
    });
    let initial = tick(&mut engine, 3.0);
    (engine, initial)
}
fn color(layer: &Layer, wanted: Rgba8) -> bool {
    layer.parts.iter().any(|part| match &part.kind {
        PartKind::Rect(rect) => rect.fill == Some(Paint::Solid(wanted)),
        PartKind::Layer(layer) => color(layer, wanted),
        _ => false,
    })
}
fn drop_at(engine: &mut Engine, id: u64, text: Option<&str>, files: Vec<desen_frame::File>) -> TickOutput {
    let preview =
        engine.find(&format!("{}/preview", root_identity(engine))).expect("actual SourceOwner mount");
    let b = engine.bounds(preview).expect("actual content owner geometry");
    engine.send(Message {
        t: 10.0 + id as f64,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Drop(DropInput {
                phase: DropPhase::Drop,
                offered: vec![],
                modifiers: desen_frame::Modifiers::default(),
                position: Point { x: (b.x + 20.0) as f32, y: (b.y + 20.0) as f32 },
                files,
                text: text.map(str::to_string),
            }),
        }),
    });
    tick(engine, 10.0 + id as f64)
}
#[test]
fn an_external_drop_uses_the_actual_child_content_coordinates_and_bubbles_once() {
    let (mut engine, initial) = start(false);
    let mut displayed = initial.frame.expect("real initial source frame");
    assert!(color(&displayed.root, Rgba8::new(255, 0, 0, 255)), "the actual source is mounted before input");
    let out = drop_at(&mut engine, 1, Some("actual"), vec![]);
    if let Some(frame) = out.frame {
        displayed = frame;
    }
    assert!(
        color(&displayed.root, Rgba8::new(0, 255, 0, 255)),
        "child actual viewport point is15,15 through real5px host padding"
    );
    assert_eq!(engine.state(&root_identity(&engine), "drops"), Some(Value::Number(1.0)));
    assert_eq!(engine.state(&root_identity(&engine), "x"), Some(Value::Number(20.0)));
    assert_eq!(engine.state(&root_identity(&engine), "y"), Some(Value::Number(20.0)));
    assert_eq!(out.inputs.len(), 1);
}
fn stored(engine: &mut Engine) -> FileRef {
    let Some(Value::List(files)) = engine.state(&root_identity(engine), "files") else {
        panic!("real file list")
    };
    assert_eq!(files.len(), 1, "the real source drop event carries its grant");
    let Value::File(file) = &files[0] else { panic!("file capability") };
    file.clone()
}
#[test]
fn a_real_external_file_keeps_the_child_grant_and_normal_bubbled_identity() {
    let (mut engine, _) = start(false);
    let file = desen_frame::File {
        reference: 41,
        name: "actual.bin".into(),
        mime_type: "application/octet-stream".into(),
        size: 4,
        bytes: Some(vec![0, 1, 127, 255]),
    };
    drop_at(&mut engine, 1, None, vec![file.clone()]);
    let first = stored(&mut engine);
    assert_eq!(first.bytes(), Some([0, 1, 127, 255].as_slice()));
    assert_eq!(first.name(), "actual.bin");
    drop_at(&mut engine, 2, None, vec![file]);
    let second = stored(&mut engine);
    assert!(FileRef::ptr_eq(&first, &second), "same actual reference is owned by one existing child ledger");
    assert_eq!(engine.state(&root_identity(&engine), "drops"), Some(Value::Number(2.0)));
}
#[test]
fn a_discrete_swipe_in_a_nonhittable_child_reaches_its_real_host_once() {
    let (mut engine, _) = start(true);
    let owner = engine.find(&format!("{}/preview", root_identity(&engine))).expect("actual SourceOwner");
    let b = engine.bounds(owner).unwrap();
    for id in 1..=2_u64 {
        engine.send(Message {
            t: 10.0 + id as f64,
            body: MessageBody::Input(Input {
                id,
                kind: InputKind::Swipe(SwipeInput {
                    position: Point { x: (b.x + 20.0) as f32, y: (b.y + 20.0) as f32 },
                    direction: SwipeDirection::Left,
                }),
            }),
        });
        tick(&mut engine, 10.0 + id as f64);
        assert_eq!(
            engine.state(&root_identity(&engine), "swipes"),
            Some(Value::Number(id as f64)),
            "same real input once, no synthetic duplicate"
        );
    }
}
