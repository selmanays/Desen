#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Real Engine touch/trackpad rotation and generic gesture history.
use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply, default_environment};
use desen_core::value::Value;
use desen_frame::{
    Input, InputKind, Launch, Load, Message, MessageBody, Modifiers, Point, PointerInput, PointerPhase,
    PointerType, TickOutput, Viewport,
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
fn n(x: f64) -> Value {
    Value::Number(x)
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

fn pointer(t: f64, id: u64, kind: PointerPhase, x: f32, y: f32) -> Message {
    Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Pointer(PointerInput {
                kind,
                pointer: 1,
                pointer_type: PointerType::Mouse,
                button: None,
                buttons: Vec::new(),
                position: Point { x, y },
                pressure: 0.0,
                modifiers: Modifiers::default(),
            }),
        }),
    }
}

fn press(t: f64, id: u64, kind: PointerPhase, x: f32, y: f32) -> Message {
    let mut message = pointer(t, id, kind, x, y);
    if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut message.body {
        p.button = Some(desen_frame::PointerButton::Primary);
        if kind == PointerPhase::Down {
            p.buttons = vec![desen_frame::PointerButton::Primary];
        }
    }
    message
}

fn key(t: f64, id: u64, name: &str, shift: bool) -> Message {
    Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Key(desen_frame::KeyInput {
                kind: desen_frame::KeyPhase::Down,
                key: name.into(),
                physical: name.into(),
                text: None,
                repeat: false,
                modifiers: Modifiers { shift, ..Modifiers::default() },
                clipboard: None,
            }),
        }),
    }
}

fn touch(t: f64, id: u64, contact: u64, kind: PointerPhase, x: f32, y: f32) -> Message {
    let mut message = press(t, id, kind, x, y);
    if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut message.body {
        p.pointer = contact;
        p.pointer_type = PointerType::Touch;
        p.pressure = 1.0;
    }
    message
}

fn rotation_app() -> String {
    r#"thing app
  geometry.size: 300
  state.local: { $starts = 0, $changes = 0, $ends = 0, $angle: angle = 0deg, $reported: angle = 0deg, $cancelled = false, $clicks = 0, $pinches = 0, $rotation = 0 }
  interaction.gesture.rotate(start): increment $starts
  interaction.gesture.rotate(change): [increment $changes, set $angle = event.angle]
  interaction.gesture.rotate(end): increment $ends
  interaction.gesture.pinch(start): increment $pinches
  interaction.pointer.click: increment $clicks
  manipulation.rotatable.enabled: true
  manipulation.rotatable.rotate: set $reported = event.angle
  manipulation.rotatable.end: [set $cancelled = event.cancelled, increment $rotation]
"#.to_string()
}

fn rotate_contacts(engine: &mut Engine) {
    for (id, contact, phase, x, y) in [
        (1, 7, PointerPhase::Down, 100.0, 100.0),
        (2, 8, PointerPhase::Down, 180.0, 100.0),
        (3, 8, PointerPhase::Move, 180.0, 120.0),
        (4, 8, PointerPhase::Move, 160.0, 160.0),
    ] {
        engine.send(touch(10.0 + id as f64, id, contact, phase, x, y));
        let out = tick(engine, 10.5 + id as f64);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    }
}

#[test]
fn two_contact_rotation_dispatches_and_drives_the_existing_rotatable() {
    let mut engine = running_app(&rotation_app());
    rotate_contacts(&mut engine);
    assert_eq!(engine.state("screens/app.dsn#app", "starts"), Some(n(1.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "changes"), Some(n(1.0)));
    let Some(Value::Angle(angle)) = engine.state("screens/app.dsn#app", "angle") else { panic!("angle") };
    assert!((angle - (45.0 - 20.0_f64.atan2(80.0).to_degrees())).abs() < 0.001);
    let Some(Value::Angle(reported)) = engine.state("screens/app.dsn#app", "reported") else {
        panic!("angle")
    };
    assert!((reported - angle).abs() < 0.001);
    engine.send(touch(20.0, 5, 8, PointerPhase::Up, 160.0, 160.0));
    tick(&mut engine, 20.5);
    assert_eq!(engine.state("screens/app.dsn#app", "ends"), Some(n(1.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "rotation"), Some(n(1.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "clicks"), Some(n(0.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "cancelled"), Some(Value::Boolean(false)));
}

#[test]
fn touch_rotation_and_pinch_run_together_and_ignore_the_third_contact() {
    let mut engine = running_app(&rotation_app());
    rotate_contacts(&mut engine);
    assert_eq!(engine.state("screens/app.dsn#app", "starts"), Some(n(1.0)));
    engine.send(touch(20.0, 5, 9, PointerPhase::Down, 200.0, 200.0));
    engine.send(touch(21.0, 6, 9, PointerPhase::Move, 10.0, 10.0));
    tick(&mut engine, 21.5);
    assert_eq!(engine.state("screens/app.dsn#app", "changes"), Some(n(1.0)));
    engine.send(touch(22.0, 7, 8, PointerPhase::Move, 180.0, 200.0));
    tick(&mut engine, 22.5);
    assert_eq!(engine.state("screens/app.dsn#app", "pinches"), Some(n(1.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "changes"), Some(n(2.0)));
    engine.send(touch(23.0, 8, 9, PointerPhase::Up, 10.0, 10.0));
    tick(&mut engine, 23.5);
    assert_eq!(engine.state("screens/app.dsn#app", "ends"), Some(n(0.0)));
}

fn trackpad_rotation(
    engine: &mut Engine,
    t: f64,
    id: u64,
    phase: desen_frame::GesturePhase,
    angle: f32,
) -> TickOutput {
    engine.send(Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Gesture(desen_frame::GestureInput {
                kind: desen_frame::GestureKind::Rotate,
                phase,
                scale: 1.0,
                angle,
                position: Point { x: 150.0, y: 150.0 },
            }),
        }),
    });
    tick(engine, t + 0.5)
}

#[test]
fn trackpad_rotation_preserves_authored_geometry_and_uses_existing_snapping() {
    let source = rotation_app().replace(
        "  manipulation.rotatable.enabled: true",
        "  manipulation.rotatable.enabled: true\n  manipulation.rotatable.step: 15deg",
    );
    let mut engine = running_app(&source);
    let root = engine.find("screens/app.dsn#app").unwrap();
    let bounds = engine.bounds(root);
    trackpad_rotation(&mut engine, 10.0, 1, desen_frame::GesturePhase::Begin, 0.0);
    trackpad_rotation(&mut engine, 11.0, 2, desen_frame::GesturePhase::Change, 28.0);
    assert_eq!(engine.state("screens/app.dsn#app", "starts"), Some(n(1.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "reported"), Some(Value::Angle(30.0)));
    assert_eq!(engine.bounds(root), bounds);
    trackpad_rotation(&mut engine, 12.0, 3, desen_frame::GesturePhase::End, 28.0);
    assert_eq!(engine.state("screens/app.dsn#app", "rotation"), Some(n(1.0)));
}

#[test]
fn rotation_prevent_stops_the_builtin_for_that_change() {
    let source = rotation_app().replace(
        "[increment $changes, set $angle = event.angle]",
        "[increment $changes, set $angle = event.angle, prevent]",
    );
    let mut engine = running_app(&source);
    trackpad_rotation(&mut engine, 10.0, 1, desen_frame::GesturePhase::Begin, 0.0);
    trackpad_rotation(&mut engine, 11.0, 2, desen_frame::GesturePhase::Change, 28.0);
    assert_eq!(engine.state("screens/app.dsn#app", "changes"), Some(n(1.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "reported"), Some(Value::Angle(0.0)));
}

#[test]
fn rotation_escape_cancels_without_dispatching_a_keyboard_handler() {
    let source = rotation_app().replace(
        "  manipulation.rotatable.enabled: true",
        "  interaction.keyboard.key(\"Escape\"): set $clicks = 99\n  manipulation.rotatable.enabled: true",
    );
    let mut engine = running_app(&source);
    rotate_contacts(&mut engine);
    assert_eq!(engine.state("screens/app.dsn#app", "starts"), Some(n(1.0)));
    engine.send(key(20.0, 5, "Escape", false));
    tick(&mut engine, 20.5);
    assert_eq!(engine.state("screens/app.dsn#app", "cancelled"), Some(Value::Boolean(true)));
    assert_eq!(engine.state("screens/app.dsn#app", "clicks"), Some(n(0.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "rotation"), Some(n(1.0)));
    engine.send(touch(21.0, 6, 8, PointerPhase::Move, 140.0, 180.0));
    tick(&mut engine, 21.5);
    assert_eq!(engine.state("screens/app.dsn#app", "rotation"), Some(n(1.0)));
}

fn rotation_history_app() -> &'static str {
    r#"thing app
  geometry.size: 300
  state.local: { $angle: angle = 0deg, $initial: angle = 0deg }
  state.history: { $angle }
  manipulation.rotatable.enabled: true
  manipulation.rotatable.start: set $initial = $angle
  manipulation.rotatable.rotate: set $angle = event.angle
  manipulation.rotatable.end: if event.cancelled then set $angle = $initial
  interaction.keyboard.key("u"): undo $angle
  interaction.keyboard.key("r"): redo $angle
  interaction.keyboard.key("b"): set $angle = 5deg
  interaction.keyboard.key("x"): set $angle = $angle + 100deg
"#
}

fn history_rotation(engine: &mut Engine, t: f64, id: u64, phase: desen_frame::GesturePhase, angle: f32) {
    engine.send(Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Gesture(desen_frame::GestureInput {
                kind: desen_frame::GestureKind::Rotate,
                phase,
                scale: 1.0,
                angle,
                position: Point { x: 150.0, y: 150.0 },
            }),
        }),
    });
    assert!(tick(engine, t + 0.25).diagnostics.is_empty());
}

fn history_key(engine: &mut Engine, t: f64, id: u64, key_name: &str) {
    engine.send(key(t, id, key_name, false));
    assert!(tick(engine, t + 0.25).diagnostics.is_empty());
}

#[test]
fn rotation_history_changes_across_frames_undo_and_redo_as_one_gesture() {
    let mut engine = running_app(rotation_history_app());
    history_rotation(&mut engine, 10.0, 1, desen_frame::GesturePhase::Begin, 0.0);
    history_rotation(&mut engine, 11.0, 2, desen_frame::GesturePhase::Change, 10.0);
    history_rotation(&mut engine, 12.0, 3, desen_frame::GesturePhase::Change, 20.0);
    history_rotation(&mut engine, 13.0, 4, desen_frame::GesturePhase::End, 20.0);
    assert_eq!(engine.state("screens/app.dsn#app", "angle"), Some(Value::Angle(20.0)));
    history_key(&mut engine, 14.0, 5, "u");
    assert_eq!(engine.state("screens/app.dsn#app", "angle"), Some(Value::Angle(0.0)));
    history_key(&mut engine, 15.0, 6, "r");
    assert_eq!(engine.state("screens/app.dsn#app", "angle"), Some(Value::Angle(20.0)));
}

#[test]
fn rotation_history_cancel_restores_design_state_without_an_undo_step() {
    let mut engine = running_app(rotation_history_app());
    history_key(&mut engine, 9.0, 1, "b");
    history_rotation(&mut engine, 10.0, 2, desen_frame::GesturePhase::Begin, 0.0);
    history_rotation(&mut engine, 11.0, 3, desen_frame::GesturePhase::Change, 10.0);
    history_rotation(&mut engine, 12.0, 4, desen_frame::GesturePhase::Change, 20.0);
    history_key(&mut engine, 13.0, 5, "Escape");
    assert_eq!(engine.state("screens/app.dsn#app", "angle"), Some(Value::Angle(5.0)));
    history_key(&mut engine, 14.0, 6, "u");
    assert_eq!(engine.state("screens/app.dsn#app", "angle"), Some(Value::Angle(0.0)));
}

#[test]
fn rotation_history_keyboard_input_splits_the_open_gesture() {
    let mut engine = running_app(rotation_history_app());
    history_rotation(&mut engine, 10.0, 1, desen_frame::GesturePhase::Begin, 0.0);
    history_rotation(&mut engine, 11.0, 2, desen_frame::GesturePhase::Change, 10.0);
    history_key(&mut engine, 12.0, 3, "x");
    history_rotation(&mut engine, 13.0, 4, desen_frame::GesturePhase::Change, 20.0);
    history_rotation(&mut engine, 14.0, 5, desen_frame::GesturePhase::End, 20.0);
    assert_eq!(engine.state("screens/app.dsn#app", "angle"), Some(Value::Angle(20.0)));
    for (time, expected) in [(15.0, 110.0), (16.0, 10.0), (17.0, 0.0)] {
        history_key(&mut engine, time, time as u64, "u");
        assert_eq!(engine.state("screens/app.dsn#app", "angle"), Some(Value::Angle(expected)));
    }
}
