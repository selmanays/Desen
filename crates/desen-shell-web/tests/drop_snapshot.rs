#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Physical OS Drop snapshot through existing wire decode -> real Engine, never stale window flags.
use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply, default_environment};
use desen_core::value::Value;
use desen_frame::{
    Input, InputKind, KeyInput, KeyPhase, Launch, Load, Message, MessageBody, Modifiers, TickOutput, Viewport,
};
fn running_app(app: &str) -> Engine {
    let manifest = "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: manifest.as_bytes().to_vec() },
        Entry { path: "screens/app.dsn".into(), bytes: app.as_bytes().to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine
        .send(Message { t: 0.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load")
    };
    assert!(result.ok, "{:?}", result.diagnostics);
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, 2.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    engine
}

fn environment(width: f64, height: f64, density: f64) -> desen_frame::EnvironmentValues {
    let mut env = default_environment();
    env.viewport = Viewport { width, height, safe_area: env.viewport.safe_area };
    env.density = density;
    env
}

fn launch(t: f64, width: f64, height: f64) -> Message {
    Message {
        t,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment: environment(width, height, 1.0),
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    }
}

fn tick(engine: &mut Engine, t: f64) -> TickOutput {
    match engine.send(Message { t, body: MessageBody::Tick }) {
        Reply::Tick(out) => *out,
        other => panic!("a tick answers with a tick, got {other:?}"),
    }
}

#[test]
fn the_drop_wire_carries_its_actual_modifiers_instead_of_the_previous_keyboard_state() {
    let mut engine = running_app(
        r#"thing app
  geometry.size: 200
  state.local: { $drops = 0, $shift = false, $alt = false, $ctrl = true, $cmd = true }
  manipulation.droppable.accepts: [plain-text]
  manipulation.droppable.drop: [increment $drops, set $shift = event.modifiers.shift, set $alt = event.modifiers.alt, set $ctrl = event.modifiers.ctrl, set $cmd = event.modifiers.cmd]
"#,
    );
    engine.send(Message {
        t: 10.0,
        body: MessageBody::Input(Input {
            id: 1,
            kind: InputKind::Key(KeyInput {
                kind: KeyPhase::Down,
                key: "Control".into(),
                physical: "Control".into(),
                text: None,
                repeat: false,
                modifiers: Modifiers { ctrl: true, ..Modifiers::default() },
                clipboard: None,
            }),
        }),
    });
    tick(&mut engine, 10.0);
    let raw = vec![
        desen_shell_web::wire::WIRE_VERSION,
        0,
        0,
        0,
        0,
        0,
        0,
        52,
        64,
        2,
        2,
        13,
        3,
        0,
        0,
        160,
        65,
        0,
        0,
        160,
        65,
        1,
        0,
        3,
        0,
        1,
        6,
        97,
        99,
        116,
        117,
        97,
        108,
    ];
    let decoded =
        desen_shell_web::wire::decode_message(&raw).expect("complete physical Drop snapshot admission");
    assert_eq!(desen_shell_web::wire::encode_message(&decoded), raw);
    engine.send(decoded);
    let out = tick(&mut engine, 20.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(engine.state("screens/app.dsn#app", "drops"), Some(Value::Number(1.0)));
    for (name, expected) in [("shift", true), ("alt", true), ("ctrl", false), ("cmd", false)] {
        assert_eq!(
            engine.state("screens/app.dsn#app", name),
            Some(Value::Boolean(expected)),
            "actual Drop snapshot {name}"
        );
    }
}
