#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Touch pan momentum, swipe and native momentum readouts through public Engine API.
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

fn touch(t: f64, id: u64, contact: u64, kind: PointerPhase, x: f32, y: f32) -> Message {
    let mut message = press(t, id, kind, x, y);
    if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut message.body {
        p.pointer = contact;
        p.pointer_type = PointerType::Touch;
        p.pressure = 1.0;
    }
    message
}

fn scrolling_app() -> String {
    let rows = (0..50)
        .map(|index| {
            format!("\n  thing row-{index}\n    geometry.size.width: 200\n    geometry.size.height: 40\n")
        })
        .collect::<String>();
    format!(
        "thing app\n  geometry.size: 200\n  layout.flow: vertical\n  scroll.scrollable: true\n  state.local: {{ $swipes = 0, $direction = \"\" }}\n  state.derived: {{ $y = self.scroll.offset.y, $momentum = self.scroll.momentum, $active = self.scroll.active }}\n  interaction.gesture.swipe: [increment $swipes, set $direction = event.direction == up ? \"up\" : \"other\"]\n{rows}"
    )
}
fn local_number(engine: &mut Engine, name: &str) -> f64 {
    let Some(Value::Number(value)) = engine.state("screens/app.dsn#app", name) else {
        panic!("real numeric state {name}")
    };
    value
}
fn drag_and_release(engine: &mut Engine, cancel: bool) -> TickOutput {
    for (t, id, phase, y) in [
        (10.0, 1, PointerPhase::Down, 150.0),
        (20.0, 2, PointerPhase::Move, 120.0),
        (30.0, 3, PointerPhase::Move, 90.0),
    ] {
        engine.send(touch(t, id, 7, phase, 50.0, y));
        assert!(tick(engine, t).diagnostics.is_empty());
    }
    engine.send(touch(31.0, 4, 7, if cancel { PointerPhase::Cancel } else { PointerPhase::Up }, 50.0, 90.0));
    tick(engine, 31.0)
}
#[test]
fn a_released_touch_pan_keeps_its_real_latched_velocity_until_the_terminal_speed() {
    let mut engine = running_app(&scrolling_app());
    let released = drag_and_release(&mut engine, false);
    let release_y = local_number(&mut engine, "y");
    assert!((release_y - 60.0).abs() < 1e-6);
    let moving = tick(&mut engine, 81.0);
    assert!(moving.diagnostics.is_empty());
    let actual = local_number(&mut engine, "y");
    let rate = 0.998_f64.ln();
    let expected = release_y + (30.0 / 11.0) * (rate * 50.0).exp_m1() / rate;
    assert!((actual - expected).abs() < 1e-6, "actual {actual} expected elapsed-time fling {expected}");
    assert!(released.schedule.vsync);
    assert_eq!(engine.state("screens/app.dsn#app", "momentum"), Some(Value::Boolean(true)));
    assert_eq!(engine.state("screens/app.dsn#app", "active"), Some(Value::Boolean(true)));
    tick(&mut engine, 6000.0);
    let stopped = local_number(&mut engine, "y");
    assert_eq!(engine.state("screens/app.dsn#app", "momentum"), Some(Value::Boolean(false)));
    assert_eq!(engine.state("screens/app.dsn#app", "active"), Some(Value::Boolean(false)));
    tick(&mut engine, 7000.0);
    assert_eq!(local_number(&mut engine, "y"), stopped);
    // A real cancellation keeps the accepted pan and never launches inertia.
    let mut cancelled = running_app(&scrolling_app());
    drag_and_release(&mut cancelled, true);
    let accepted = local_number(&mut cancelled, "y");
    tick(&mut cancelled, 81.0);
    assert_eq!(local_number(&mut cancelled, "y"), accepted);
    assert_eq!(cancelled.state("screens/app.dsn#app", "momentum"), Some(Value::Boolean(false)));
}
#[test]
fn a_touch_swipe_uses_its_original_target_and_the_real_release_thresholds() {
    let mut engine = running_app(&scrolling_app());
    drag_and_release(&mut engine, false);
    assert_eq!(local_number(&mut engine, "swipes"), 1.0);
    assert_eq!(engine.state("screens/app.dsn#app", "direction"), Some(Value::text("up")));
    // The original movement and scroll stay; cancellation supplies no swipe.
    let mut cancelled = running_app(&scrolling_app());
    drag_and_release(&mut cancelled, true);
    assert_eq!(local_number(&mut cancelled, "swipes"), 0.0);
    let mut slow = running_app(&scrolling_app());
    slow.send(touch(10.0, 1, 7, PointerPhase::Down, 50.0, 150.0));
    tick(&mut slow, 10.0);
    slow.send(touch(1010.0, 2, 7, PointerPhase::Move, 50.0, 90.0));
    tick(&mut slow, 1010.0);
    slow.send(touch(1011.0, 3, 7, PointerPhase::Up, 50.0, 90.0));
    tick(&mut slow, 1011.0);
    assert_eq!(local_number(&mut slow, "swipes"), 0.0);
}
#[test]
fn touch_fling_integrates_the_same_real_distance_without_a_frame_rate_setting() {
    let mut sparse = running_app(&scrolling_app());
    let mut frequent = running_app(&scrolling_app());
    drag_and_release(&mut sparse, false);
    drag_and_release(&mut frequent, false);
    tick(&mut sparse, 231.0);
    for t in [51.0, 71.0, 91.0, 111.0, 131.0, 151.0, 171.0, 191.0, 211.0, 231.0] {
        tick(&mut frequent, t);
    }
    let a = local_number(&mut sparse, "y");
    let b = local_number(&mut frequent, "y");
    assert!(a > 60.0, "the BASE must actually move after release");
    assert!((a - b).abs() < 1e-6, "same physical interval: {a} vs {b}");
}
#[test]
fn native_trackpad_momentum_readout_comes_from_its_actual_wheel_sequence() {
    let mut engine = running_app(&scrolling_app());
    let wheel = |t, id, phase, momentum| Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Wheel(desen_frame::WheelInput {
                position: Point { x: 50.0, y: 50.0 },
                delta: Point { x: 0.0, y: 10.0 },
                unit: desen_frame::WheelUnit::Px,
                modifiers: Modifiers::default(),
                source: desen_frame::WheelSource::Trackpad,
                phase,
                momentum,
            }),
        }),
    };
    engine.send(wheel(10.0, 1, Some(desen_frame::GesturePhase::Begin), false));
    tick(&mut engine, 10.0);
    engine.send(wheel(20.0, 2, Some(desen_frame::GesturePhase::End), false));
    tick(&mut engine, 20.0);
    engine.send(wheel(21.0, 3, None, true));
    tick(&mut engine, 21.0);
    assert_eq!(engine.state("screens/app.dsn#app", "momentum"), Some(Value::Boolean(true)));
    assert_eq!(engine.state("screens/app.dsn#app", "active"), Some(Value::Boolean(true)));
    engine.send(wheel(22.0, 4, Some(desen_frame::GesturePhase::Cancel), true));
    tick(&mut engine, 22.0);
    assert_eq!(engine.state("screens/app.dsn#app", "momentum"), Some(Value::Boolean(false)));
    assert_eq!(engine.state("screens/app.dsn#app", "active"), Some(Value::Boolean(false)));
}

/// A different real scroll owner wins over a released touch trajectory.
#[test]
fn a_competing_scroll_or_authored_camera_write_retires_only_its_own_fling() {
    let key_at = |engine: &mut Engine, t: f64, key: &str| {
        engine.send(Message {
            t,
            body: MessageBody::Input(Input {
                id: 90,
                kind: InputKind::Key(desen_frame::KeyInput {
                    kind: desen_frame::KeyPhase::Down,
                    key: key.to_owned(),
                    physical: key.to_owned(),
                    text: None,
                    repeat: false,
                    modifiers: Modifiers::default(),
                    clipboard: None,
                }),
            }),
        });
        let out = tick(engine, t);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    };
    let mut home = running_app(&scrolling_app());
    drag_and_release(&mut home, false);
    assert_eq!(home.state("screens/app.dsn#app", "momentum"), Some(Value::Boolean(true)));
    key_at(&mut home, 41.0, "Home");
    assert_eq!(local_number(&mut home, "y"), 0.0, "the real Home default reaches the start");
    tick(&mut home, 81.0);
    assert_eq!(local_number(&mut home, "y"), 0.0, "the retired fling must not restore its old offset");
    assert_eq!(home.state("screens/app.dsn#app", "momentum"), Some(Value::Boolean(false)));

    let authored = scrolling_app()
        .replace(
            "state.local: {",
            "state.local: { $camera: desen::Point = { x: 0, y: 0 }, $zoom = 1,",
        )
        .replace(
            "  state.derived:",
            "  scroll.offset: $camera\n  scroll.zoom.max: 4\n  scroll.zoom.value: $zoom\n  interaction.keyboard.key(\"s\"): set $camera = { x: 0, y: 200 }\n  interaction.keyboard.key(\"z\"): set $zoom = 2\n  state.derived:",
        );
    for (key, fixed_offset) in [("s", Some(200.0)), ("z", None)] {
        let mut engine = running_app(&authored);
        drag_and_release(&mut engine, false);
        assert_eq!(engine.state("screens/app.dsn#app", "momentum"), Some(Value::Boolean(true)));
        key_at(&mut engine, 41.0, key);
        let accepted = local_number(&mut engine, "y");
        if let Some(offset) = fixed_offset {
            assert_eq!(accepted, offset, "the authored offset is applied exactly");
        } else {
            assert_eq!(engine.state("screens/app.dsn#app", "zoom"), Some(Value::Number(2.0)));
        }
        tick(&mut engine, 81.0);
        assert_eq!(
            local_number(&mut engine, "y"),
            accepted,
            "the authored {key} camera remains authoritative"
        );
        assert_eq!(engine.state("screens/app.dsn#app", "momentum"), Some(Value::Boolean(false)));
    }
}
