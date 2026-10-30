#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! Real platform scroll bounce preserves the clamped source and native painted camera.
use desen_core::base::archive::{Archive, Entry};
use desen_core::engine::{Engine, Reply, default_environment};
use desen_core::value::Value;
use desen_frame::{
    Input, InputKind, Launch, Load, Message, MessageBody, Modifiers, Point, PointerInput, PointerPhase,
    PointerType, TickOutput, Viewport,
};
fn running_app(app: &str, os: desen_frame::Os) -> (Engine, TickOutput) {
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
    let mut environment = environment(400.0, 300.0, 1.0);
    environment.os = os;
    environment.shell = desen_frame::ShellKind::Native;
    engine.send(Message {
        t: 1.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment,
            storage: vec![],
            deep_link: None,
            cursors: vec![],
        }),
    });
    let out = tick(&mut engine, 2.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    (engine, out)
}

fn environment(width: f64, height: f64, density: f64) -> desen_frame::EnvironmentValues {
    let mut env = default_environment();
    env.viewport = Viewport { width, height, safe_area: env.viewport.safe_area };
    env.density = density;
    env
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

fn app() -> &'static str {
    r#"thing app
  geometry.size: 200
  layout.flow: vertical
  scroll.scrollable: true
  scroll.offset: $offset
  state.local: { $offset: desen::Point = { x: 0, y: 20 }, $world = 0 }
  state.derived: { $y = self.scroll.offset.y }
  interaction.pointer.click: set $world = event.position(world).y

  thing first
    geometry.size.width: 200
    geometry.size.height: 40
    appearance.fill.color: #FF0000
  thing rest
    geometry.size.width: 200
    geometry.size.height: 600
    appearance.fill.color: #0000FF
"#
}
struct Display {
    frame: Option<desen_frame::Frame>,
    renderer: desen_render_cpu::Renderer,
    pixels: Vec<u8>,
}
impl Display {
    fn new() -> Self {
        Self { frame: None, renderer: desen_render_cpu::Renderer::new(), pixels: Vec::new() }
    }
    fn show(&mut self, out: TickOutput) {
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        if let Some(frame) = out.frame {
            self.frame = Some(frame);
        }
        let frame = self.frame.as_ref().expect("actual last displayed Frame");
        self.pixels.resize(frame.size.width as usize * frame.size.height as usize * 4, 0);
        let report = self.renderer.render(frame, &mut self.pixels).expect("real native Frame raster");
        assert_eq!(report.skipped, desen_render_cpu::Skipped::NONE);
    }
    fn pixel(&self, x: usize, y: usize) -> [u8; 4] {
        let width = self.frame.as_ref().unwrap().size.width as usize;
        self.pixels[(y * width + x) * 4..(y * width + x) * 4 + 4].try_into().unwrap()
    }
}
fn y(engine: &mut Engine) -> f64 {
    let Some(Value::Number(value)) = engine.state("screens/app.dsn#app", "y") else {
        panic!("actual effective offset")
    };
    value
}
#[test]
fn native_touch_bounce_uses_the_real_frame_while_the_bound_scroll_offset_stays_clamped() {
    for os in [desen_frame::Os::Macos, desen_frame::Os::Ios] {
        let (mut engine, initial) = running_app(app(), os);
        let mut display = Display::new();
        display.show(initial);
        engine.send(touch(10.0, 1, 7, PointerPhase::Down, 50.0, 40.0));
        display.show(tick(&mut engine, 10.0));
        engine.send(touch(20.0, 2, 7, PointerPhase::Move, 50.0, 100.0));
        display.show(tick(&mut engine, 20.0));
        assert_eq!(display.pixel(50, 10), [0, 0, 0, 0], "the real unused40px pan produces20px native bounce");
        assert_eq!(display.pixel(50, 30), [255, 0, 0, 255]);
        assert_eq!(y(&mut engine), 0.0, "S4 logical source offset never becomes negative");
        engine.send(touch(21.0, 3, 7, PointerPhase::Up, 50.0, 100.0));
        display.show(tick(&mut engine, 21.0));
        engine.send(press(21.0, 100, PointerPhase::Down, 50.0, 30.0));
        display.show(tick(&mut engine, 21.0));
        engine.send(press(21.0, 101, PointerPhase::Up, 50.0, 30.0));
        display.show(tick(&mut engine, 21.0));
        assert_eq!(
            engine.state("screens/app.dsn#app", "world"),
            Some(Value::Number(10.0)),
            "physical payload uses the same painted scroll camera"
        );
        display.show(tick(&mut engine, 171.0));
        assert_eq!(display.pixel(50, 3), [0, 0, 0, 0], "actual ease-out midpoint still has a nonzero camera");
        assert_eq!(display.pixel(50, 10), [255, 0, 0, 255]);
        display.show(tick(&mut engine, 321.0));
        assert_eq!(display.pixel(50, 3), [255, 0, 0, 255]);
        assert_eq!(y(&mut engine), 0.0);
    }
    for os in [desen_frame::Os::Windows, desen_frame::Os::Linux] {
        let (mut engine, initial) = running_app(app(), os);
        let mut display = Display::new();
        display.show(initial);
        engine.send(touch(10.0, 1, 7, PointerPhase::Down, 50.0, 40.0));
        display.show(tick(&mut engine, 10.0));
        engine.send(touch(20.0, 2, 7, PointerPhase::Move, 50.0, 100.0));
        display.show(tick(&mut engine, 20.0));
        assert_eq!(display.pixel(50, 10), [255, 0, 0, 255], "other real platforms clamp");
        assert_eq!(y(&mut engine), 0.0);
    }
}
fn wheel(
    t: f64,
    id: u64,
    phase: Option<desen_frame::GesturePhase>,
    delta: f32,
    source: desen_frame::WheelSource,
) -> Message {
    Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Wheel(desen_frame::WheelInput {
                position: Point { x: 50.0, y: 50.0 },
                delta: Point { x: 0.0, y: delta },
                unit: desen_frame::WheelUnit::Px,
                modifiers: Modifiers::default(),
                source,
                phase,
                momentum: false,
            }),
        }),
    }
}
#[test]
fn actual_trackpad_release_bounces_but_a_mouse_wheel_keeps_the_same_source_clamp() {
    let (mut engine, initial) = running_app(app(), desen_frame::Os::Macos);
    let mut display = Display::new();
    display.show(initial);
    engine.send(wheel(
        10.0,
        1,
        Some(desen_frame::GesturePhase::Begin),
        -60.0,
        desen_frame::WheelSource::Trackpad,
    ));
    display.show(tick(&mut engine, 10.0));
    assert_eq!(display.pixel(50, 10), [0, 0, 0, 0]);
    assert_eq!(display.pixel(50, 30), [255, 0, 0, 255]);
    assert_eq!(y(&mut engine), 0.0);
    engine.send(wheel(
        20.0,
        2,
        Some(desen_frame::GesturePhase::End),
        0.0,
        desen_frame::WheelSource::Trackpad,
    ));
    display.show(tick(&mut engine, 20.0));
    display.show(tick(&mut engine, 170.0));
    assert_eq!(display.pixel(50, 3), [0, 0, 0, 0]);
    display.show(tick(&mut engine, 320.0));
    assert_eq!(display.pixel(50, 3), [255, 0, 0, 255]);
    assert_eq!(y(&mut engine), 0.0);
    // Preventing an End's delta must not prevent the terminal release clock.
    let prevented_source = app().replace(
        "  scroll.scrollable: true",
        "  scroll.scrollable: true\n  interaction.pointer.wheel: if event.modifiers.shift then prevent",
    );
    let (mut prevented, initial) = running_app(&prevented_source, desen_frame::Os::Macos);
    let mut pd = Display::new();
    pd.show(initial);
    prevented.send(wheel(
        10.0,
        1,
        Some(desen_frame::GesturePhase::Begin),
        -60.0,
        desen_frame::WheelSource::Trackpad,
    ));
    pd.show(tick(&mut prevented, 10.0));
    assert_eq!(pd.pixel(50, 10), [0, 0, 0, 0]);
    let mut end =
        wheel(20.0, 2, Some(desen_frame::GesturePhase::End), 0.0, desen_frame::WheelSource::Trackpad);
    if let MessageBody::Input(Input { kind: InputKind::Wheel(event), .. }) = &mut end.body {
        event.modifiers.shift = true;
    }
    prevented.send(end);
    pd.show(tick(&mut prevented, 20.0));
    pd.show(tick(&mut prevented, 320.0));
    assert_eq!(pd.pixel(50, 3), [255, 0, 0, 255], "prevented zero-delta End still releases the real camera");
    assert_eq!(y(&mut prevented), 0.0);
    let (mut mouse, mouse_initial) = running_app(app(), desen_frame::Os::Macos);
    let mut md = Display::new();
    md.show(mouse_initial);
    mouse.send(wheel(10.0, 1, None, -60.0, desen_frame::WheelSource::Mouse));
    md.show(tick(&mut mouse, 10.0));
    assert_eq!(md.pixel(50, 10), [255, 0, 0, 255]);
    assert_eq!(y(&mut mouse), 0.0);
}
#[test]
fn unphased_native_inertia_sleeps_to_its_real_gap_before_the_same_timed_rebound() {
    let (mut engine, initial) = running_app(app(), desen_frame::Os::Macos);
    let mut display = Display::new();
    display.show(initial);
    engine.send(wheel(10.0, 1, None, -60.0, desen_frame::WheelSource::Trackpad));
    let moved = tick(&mut engine, 10.0);
    assert_eq!(moved.schedule.due, Some(160.0));
    display.show(moved);
    assert_eq!(display.pixel(50, 10), [0, 0, 0, 0]);
    let pending = tick(&mut engine, 100.0);
    assert!(!pending.schedule.vsync);
    display.show(pending);
    assert_eq!(display.pixel(50, 10), [0, 0, 0, 0]);
    display.show(tick(&mut engine, 310.0));
    assert_eq!(display.pixel(50, 3), [0, 0, 0, 0]);
    let ended = tick(&mut engine, 460.0);
    assert!(!ended.schedule.vsync);
    display.show(ended);
    assert_eq!(display.pixel(50, 3), [255, 0, 0, 255]);
    assert_eq!(y(&mut engine), 0.0);
}

/// A prevented packet extends the actual native sequence without moving it.
#[test]
fn a_prevented_unphased_packet_keeps_the_existing_bounce_until_the_real_sequence_gap() {
    let source = app().replace(
        "  scroll.scrollable: true",
        "  scroll.scrollable: true\n  interaction.pointer.wheel: if event.wheel.y == -1 then prevent",
    );
    let (mut engine, initial) = running_app(&source, desen_frame::Os::Macos);
    let mut display = Display::new();
    display.show(initial);
    engine.send(wheel(10.0, 1, None, -60.0, desen_frame::WheelSource::Trackpad));
    display.show(tick(&mut engine, 10.0));
    assert_eq!(display.pixel(50, 19), [0, 0, 0, 0]);
    assert_eq!(display.pixel(50, 30), [255, 0, 0, 255]);
    assert_eq!(y(&mut engine), 0.0);
    engine.send(wheel(150.0, 2, None, -1.0, desen_frame::WheelSource::Trackpad));
    display.show(tick(&mut engine, 150.0));
    display.show(tick(&mut engine, 200.0));
    assert_eq!(
        display.pixel(50, 19),
        [0, 0, 0, 0],
        "the actual sequence is still held until150+150ms; a prevented packet neither moves nor releases it"
    );
    assert_eq!(display.pixel(50, 30), [255, 0, 0, 255]);
    assert_eq!(y(&mut engine), 0.0, "the prevented delta never changes the source");
    display.show(tick(&mut engine, 300.0));
    assert_eq!(display.pixel(50, 19), [0, 0, 0, 0], "the real gap starts the return without jumping");
    display.show(tick(&mut engine, 450.0));
    assert_eq!(display.pixel(50, 3), [0, 0, 0, 0]);
    assert_eq!(display.pixel(50, 10), [255, 0, 0, 255]);
    display.show(tick(&mut engine, 600.0));
    assert_eq!(display.pixel(50, 3), [255, 0, 0, 255]);
    assert_eq!(y(&mut engine), 0.0);
}
