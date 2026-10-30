#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Existing raw wire decoder -> real Engine -> ordinary authored swipe handlers.
use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply, default_environment};
use desen_core::value::Value;
use desen_frame::{
    Input, InputKind, Launch, Load, Message, MessageBody, Modifiers, Point, PointerButton, PointerInput,
    PointerPhase, PointerType, TickOutput, Viewport,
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

fn native_swipe_wire(t: f64, id: u8, direction: u8) -> Vec<u8> {
    let mut bytes = vec![desen_shell_web::wire::WIRE_VERSION];
    bytes.extend_from_slice(&t.to_le_bytes());
    bytes.extend_from_slice(&[2, id, 12]);
    bytes.extend_from_slice(&50.0_f32.to_le_bytes());
    bytes.extend_from_slice(&60.0_f32.to_le_bytes());
    bytes.push(direction);
    bytes
}
#[test]
fn the_real_native_swipe_wire_reaches_an_ordinary_engine_handler_with_its_actual_origin() {
    let mut engine = running_app(
        r#"thing app
  geometry.size: 200
  state.local: { $swipes = 0, $x = 0, $y = 0, $left = false }
  interaction.gesture.swipe: [increment $swipes, set $x = event.position(viewport).x, set $y = event.position(viewport).y, set $left = event.direction == left]
"#,
    );
    for direction in 0..4_u8 {
        let raw = native_swipe_wire(10.0 + f64::from(direction), direction + 1, direction);
        let decoded = desen_shell_web::wire::decode_message(&raw)
            .expect("the existing decoder must admit the real native swipe message");
        assert_eq!(desen_shell_web::wire::encode_message(&decoded), raw);
        engine.send(decoded);
        let out = tick(&mut engine, 10.0 + f64::from(direction));
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert_eq!(
            engine.state("screens/app.dsn#app", "swipes"),
            Some(Value::Number(f64::from(direction) + 1.0))
        );
        assert_eq!(engine.state("screens/app.dsn#app", "x"), Some(Value::Number(50.0)));
        assert_eq!(engine.state("screens/app.dsn#app", "y"), Some(Value::Number(60.0)));
        assert_eq!(engine.state("screens/app.dsn#app", "left"), Some(Value::Boolean(direction == 2)));
    }

    // Native recognition above does not weaken raw single-contact thresholds.
    let touch = |engine: &mut Engine, t: f64, id: u64, kind: PointerPhase, x: f32| {
        engine.send(Message {
            t,
            body: MessageBody::Input(Input {
                id,
                kind: InputKind::Pointer(PointerInput {
                    kind,
                    pointer: 9,
                    pointer_type: PointerType::Touch,
                    button: Some(PointerButton::Primary),
                    buttons: if kind == PointerPhase::Up { vec![] } else { vec![PointerButton::Primary] },
                    position: Point { x, y: 60.0 },
                    pressure: 1.0,
                    modifiers: Modifiers::default(),
                }),
            }),
        });
        let out = tick(engine, t);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    };
    touch(&mut engine, 20.0, 10, PointerPhase::Down, 20.0);
    touch(&mut engine, 21.0, 11, PointerPhase::Move, 49.0);
    touch(&mut engine, 22.0, 12, PointerPhase::Up, 49.0);
    assert_eq!(
        engine.state("screens/app.dsn#app", "swipes"),
        Some(Value::Number(4.0)),
        "29 raw screen pixels do not meet the unchanged30px distance threshold"
    );
    touch(&mut engine, 40.0, 13, PointerPhase::Down, 20.0);
    touch(&mut engine, 2040.0, 14, PointerPhase::Move, 60.0);
    touch(&mut engine, 2041.0, 15, PointerPhase::Up, 60.0);
    assert_eq!(
        engine.state("screens/app.dsn#app", "swipes"),
        Some(Value::Number(4.0)),
        "long raw movement does not replace the unchanged300px/s release threshold"
    );
    touch(&mut engine, 3000.0, 16, PointerPhase::Down, 20.0);
    touch(&mut engine, 3005.0, 17, PointerPhase::Move, 60.0);
    touch(&mut engine, 3006.0, 18, PointerPhase::Up, 60.0);
    assert_eq!(engine.state("screens/app.dsn#app", "swipes"), Some(Value::Number(5.0)));
    assert_eq!(
        engine.state("screens/app.dsn#app", "x"),
        Some(Value::Number(20.0)),
        "raw touch keeps its real press origin; native keeps the actual callback position"
    );
}
