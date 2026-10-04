//! Real packages report direct manipulation; their handlers write geometry.

use super::*;

const ROOT: &str = "screens/app.dsn#app";
const MOVER: &str = "screens/app.dsn#app/mover";

fn source(axis: &str, bounds: &str, write: bool) -> String {
    format!(
        r#"page app

thing app
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: free
  scroll.scrollable: true
  scroll.axis: both
  scroll.pan.bounds: unbounded
  scroll.zoom.min: 1
  scroll.zoom.max: 4
  scroll.zoom.value: $zoom
  scroll.scrollbar.visibility: hidden
  state.local: {{ $locked = false, $zoom: number = 2 }}
  manipulation.editable: not $locked
  structure.screen: true

  thing bound
    geometry.size.width: 100
    geometry.size.height: 100

  thing mover
    geometry.size.width: 40
    geometry.size.height: 20
    geometry.position.x: $x
    geometry.position.y: $y
    interaction.focus.focusable: true
    accessibility.label: "Mover"
    state.local: {{ $armed = false, $x: number = 20, $y: number = 20, $sx: number = 0, $sy: number = 0, $ox: number = 0, $oy: number = 0, $dx: number = 0, $dy: number = 0, $px: number = 0, $lx: number = 0, $starts: number = 0, $moves: number = 0, $ends: number = 0, $cancelled = false, $shift = false, $escapes: number = 0 }}
    interaction.pointer.press: set $armed = true
    interaction.keyboard.key("Escape"): set $escapes = $escapes + 1
    manipulation.movable.axis: $armed ? {axis} : none
{bounds_line}
    manipulation.movable.start: [set $sx = $x, set $sy = $y, set $starts = $starts + 1]
    manipulation.movable.move: [set $moves = $moves + 1, set $ox = event.offset(world).x, set $oy = event.offset(world).y, set $dx = event.delta(world).x, set $dy = event.delta(world).y, set $px = event.position(viewport).x, set $lx = event.delta(local).x, set $shift = event.modifiers.shift{writes}]
    manipulation.movable.end: [set $ends = $ends + 1, set $cancelled = event.cancelled, set $ox = event.offset(world).x, set $oy = event.offset(world).y, if event.cancelled then [set $x = $sx, set $y = $sy]]
"#,
        bounds_line = if bounds == "none" {
            String::new()
        } else {
            format!("    manipulation.movable.bounds: {bounds}")
        },
        writes = if write { ", set $x = $sx + $ox, set $y = $sy + $oy" } else { "" }
    )
}

fn loaded(axis: &str, bounds: &str, write: bool) -> Engine {
    let source = source(axis, bounds, write);
    package::loaded(&[("package.dsn", package::MANIFEST.as_bytes()), ("pages/app.dsn", source.as_bytes())])
}

fn state(engine: &mut Engine, name: &str) -> Value {
    engine.state(MOVER, name).unwrap()
}

fn number_state(engine: &mut Engine, name: &str, expected: f64) {
    assert_eq!(state(engine, name), n(expected), "{name}");
}

fn frame(engine: &mut Engine, t: f64) {
    let output = tick(engine, t);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
}

#[test]
fn movable_reports_world_offsets_after_press_enables_it_and_the_design_moves() {
    let mut engine = loaded("both", "none", true);
    engine.send(press(4.0, 1, PointerPhase::Down, 50.0, 50.0));
    engine.send(press(5.0, 2, PointerPhase::Move, 90.0, 70.0));
    frame(&mut engine, 6.0);
    number_state(&mut engine, "starts", 1.0);
    number_state(&mut engine, "ox", 20.0);
    number_state(&mut engine, "oy", 10.0);
    number_state(&mut engine, "x", 40.0);
    number_state(&mut engine, "lx", 20.0);
    engine.send(press(7.0, 3, PointerPhase::Move, 110.0, 90.0));
    frame(&mut engine, 8.0);
    number_state(&mut engine, "ox", 30.0);
    number_state(&mut engine, "dx", 10.0);
    number_state(&mut engine, "x", 50.0);
    engine.send(press(9.0, 4, PointerPhase::Up, 130.0, 90.0));
    frame(&mut engine, 10.0);
    number_state(&mut engine, "ox", 40.0);
    number_state(&mut engine, "ends", 1.0);
    assert_eq!(state(&mut engine, "cancelled"), Value::Boolean(false));
}

#[test]
fn movable_clamps_axis_and_bounds_without_changing_geometry_itself() {
    let mut engine = loaded("horizontal", "@bound", false);
    engine.send(press(4.0, 1, PointerPhase::Down, 50.0, 50.0));
    engine.send(press(5.0, 2, PointerPhase::Move, 250.0, 250.0));
    frame(&mut engine, 6.0);
    number_state(&mut engine, "ox", 40.0);
    number_state(&mut engine, "oy", 0.0);
    number_state(&mut engine, "px", 250.0);
    number_state(&mut engine, "x", 20.0);
    let mover = engine.find(MOVER).unwrap();
    assert_eq!(engine.bounds(mover).unwrap().x, 40.0);
    engine.send(press(7.0, 3, PointerPhase::Move, 10.0, 250.0));
    frame(&mut engine, 8.0);
    number_state(&mut engine, "ox", -20.0);
    number_state(&mut engine, "dx", -60.0);
}

#[test]
fn movable_keyboard_repeats_form_one_sequence_and_escape_restores_the_start() {
    let mut engine = loaded("both", "none", true);
    engine.send(press(4.0, 1, PointerPhase::Down, 50.0, 50.0));
    engine.send(press(5.0, 2, PointerPhase::Up, 50.0, 50.0));
    frame(&mut engine, 6.0);
    engine.send(key(7.0, 3, "ArrowRight", true));
    let mut repeat = key(8.0, 4, "ArrowRight", true);
    if let MessageBody::Input(Input { kind: InputKind::Key(k), .. }) = &mut repeat.body {
        k.repeat = true;
    }
    engine.send(repeat);
    frame(&mut engine, 9.0);
    number_state(&mut engine, "starts", 1.0);
    number_state(&mut engine, "moves", 2.0);
    number_state(&mut engine, "ox", 20.0);
    assert_eq!(state(&mut engine, "shift"), Value::Boolean(true));
    engine.send(key(10.0, 5, "Escape", false));
    frame(&mut engine, 11.0);
    number_state(&mut engine, "ends", 1.0);
    number_state(&mut engine, "escapes", 0.0);
    number_state(&mut engine, "x", 20.0);
    assert_eq!(state(&mut engine, "cancelled"), Value::Boolean(true));
}

#[test]
fn movable_editable_lock_on_an_ancestor_blocks_pointer_and_arrow_claims() {
    let source = source("both", "none", true).replace("$locked = false", "$locked = true").replace(
        "  structure.screen: true",
        "  interaction.keyboard.key(\"Enter\"): set $locked = false\n  structure.screen: true",
    );
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("pages/app.dsn", source.as_bytes()),
    ]);
    engine.send(press(4.0, 1, PointerPhase::Down, 50.0, 50.0));
    engine.send(press(5.0, 2, PointerPhase::Move, 90.0, 70.0));
    engine.send(press(6.0, 3, PointerPhase::Up, 90.0, 70.0));
    engine.send(key(7.0, 4, "ArrowRight", false));
    frame(&mut engine, 8.0);
    number_state(&mut engine, "starts", 0.0);
    number_state(&mut engine, "x", 20.0);
    assert!(engine.find(ROOT).is_some());
    engine.send(key(9.0, 5, "Enter", false));
    engine.send(key(10.0, 6, "ArrowRight", false));
    frame(&mut engine, 11.0);
    number_state(&mut engine, "starts", 1.0);
    number_state(&mut engine, "x", 21.0);
}

#[test]
fn movable_offset_survives_zoom_anchored_at_the_captured_pointer() {
    let mut engine = loaded("both", "none", false);
    engine.send(press(4.0, 1, PointerPhase::Down, 50.0, 50.0));
    engine.send(press(5.0, 2, PointerPhase::Move, 90.0, 70.0));
    frame(&mut engine, 6.0);
    number_state(&mut engine, "ox", 20.0);
    engine.send(wheel_at(
        7.0,
        3,
        (90.0, 70.0),
        (0.0, -100.0),
        Modifiers { ctrl: true, ..Modifiers::default() },
    ));
    frame(&mut engine, 8.0);
    assert_eq!(engine.state(ROOT, "zoom"), Some(n(4.0)));
    engine.send(press(9.0, 4, PointerPhase::Move, 90.0, 70.0));
    frame(&mut engine, 10.0);
    number_state(&mut engine, "ox", 20.0);
    number_state(&mut engine, "oy", 10.0);
    number_state(&mut engine, "dx", 0.0);
}

#[test]
fn movable_autoscroll_reports_world_motion_with_a_stationary_pointer() {
    let mut engine = loaded("both", "none", false);
    engine.send(press(4.0, 1, PointerPhase::Down, 50.0, 50.0));
    engine.send(press(5.0, 2, PointerPhase::Move, 398.0, 298.0));
    frame(&mut engine, 6.0);
    number_state(&mut engine, "ox", 174.0);
    frame(&mut engine, 16.0);
    number_state(&mut engine, "ox", 179.625);
    number_state(&mut engine, "dx", 5.625);
    number_state(&mut engine, "px", 398.0);
}

#[test]
fn movable_pen_capture_cancellation_restores_the_design_start() {
    let mut engine = loaded("both", "none", true);
    for (t, id, phase, x, y) in
        [(4.0, 1, PointerPhase::Down, 50.0, 50.0), (5.0, 2, PointerPhase::Move, 90.0, 70.0)]
    {
        let mut input = press(t, id, phase, x, y);
        if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut input.body {
            p.pointer_type = PointerType::Pen;
        }
        engine.send(input);
    }
    frame(&mut engine, 6.0);
    number_state(&mut engine, "x", 40.0);
    let mut cancel = press(7.0, 3, PointerPhase::Cancel, 90.0, 70.0);
    if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut cancel.body {
        p.pointer_type = PointerType::Pen;
    }
    engine.send(cancel);
    frame(&mut engine, 8.0);
    number_state(&mut engine, "ends", 1.0);
    number_state(&mut engine, "x", 20.0);
    assert_eq!(state(&mut engine, "cancelled"), Value::Boolean(true));
}

#[test]
fn movable_pointer_claim_cancels_an_unreleased_keyboard_move() {
    let source = source("both", "none", true);
    let (_, body) = source.split_once("\n  thing mover\n").unwrap();
    let source = format!("{source}\n  thing second\n{}", body.replace("$x: number = 20", "$x: number = 100"));
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("pages/app.dsn", source.as_bytes()),
    ]);
    engine.send(press(4.0, 1, PointerPhase::Down, 50.0, 50.0));
    engine.send(press(5.0, 2, PointerPhase::Up, 50.0, 50.0));
    engine.send(key(6.0, 3, "ArrowRight", false));
    frame(&mut engine, 7.0);
    number_state(&mut engine, "x", 21.0);
    engine.send(press(8.0, 4, PointerPhase::Down, 210.0, 50.0));
    engine.send(press(9.0, 5, PointerPhase::Move, 250.0, 70.0));
    frame(&mut engine, 10.0);
    number_state(&mut engine, "ends", 1.0);
    number_state(&mut engine, "x", 20.0);
    assert_eq!(state(&mut engine, "cancelled"), Value::Boolean(true));
    let second = "screens/app.dsn#app/second";
    assert_eq!(engine.state(second, "starts"), Some(n(1.0)));
    assert_eq!(engine.state(second, "ends"), Some(n(0.0)));
    assert_eq!(engine.state(second, "x"), Some(n(120.0)));
    engine.send(press(11.0, 6, PointerPhase::Up, 250.0, 70.0));
    frame(&mut engine, 12.0);
    number_state(&mut engine, "ends", 1.0);
    assert_eq!(engine.state(second, "ends"), Some(n(1.0)));
}

#[test]
fn movable_offset_includes_nested_camera_changes_in_their_order() {
    let source = r#"page app

thing app
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: free
  scroll.scrollable: true
  scroll.axis: both
  scroll.pan.bounds: unbounded
  scroll.offset: $outer
  scroll.scrollbar.visibility: hidden
  state.local: { $outer: any = { x: 0, y: 0 }, $inner: any = { x: 0, y: 0 }, $zoom: number = 2 }
  interaction.keyboard.key("Enter"): [set $outer = { x: 10, y: 0 }, set $inner = { x: 27.5, y: 0 }, set $zoom = 4]
  structure.screen: true

  thing inner
    geometry.size.width: 300
    geometry.size.height: 250
    layout.flow: free
    scroll.scrollable: true
    scroll.axis: both
    scroll.pan.bounds: unbounded
    scroll.offset: $inner
    scroll.zoom.min: 1
    scroll.zoom.max: 4
    scroll.zoom.value: $zoom
    scroll.scrollbar.visibility: hidden

    thing mover
      geometry.size.width: 100
      geometry.size.height: 80
      geometry.position.x: 20
      geometry.position.y: 20
      interaction.focus.focusable: true
      accessibility.label: "Mover"
      state.local: { $offset: number = 0 }
      manipulation.movable.axis: both
      manipulation.movable.move: set $offset = event.offset(world).x
"#;
    let mover = "screens/app.dsn#app/inner/mover";
    for (mode, expected) in [("relative", 15.0), ("fixed", 10.0), ("absolute", 10.0)] {
        let source =
            source.replace("  thing inner\n", &format!("  thing inner\n    geometry.position: {mode}\n"));
        let source = if mode == "relative" { source } else { source.replace("x: 27.5", "x: 25") };
        let mut engine = package::loaded(&[
            ("package.dsn", package::MANIFEST.as_bytes()),
            ("pages/app.dsn", source.as_bytes()),
        ]);
        engine.send(press(4.0, 1, PointerPhase::Down, 80.0, 80.0));
        engine.send(press(5.0, 2, PointerPhase::Move, 100.0, 80.0));
        frame(&mut engine, 6.0);
        assert_eq!(engine.state(mover, "offset"), Some(n(10.0)), "{mode}");
        engine.send(key(7.0, 3, "Enter", false));
        frame(&mut engine, 8.0);
        engine.send(press(9.0, 4, PointerPhase::Move, 100.0, 80.0));
        frame(&mut engine, 10.0);
        assert_eq!(engine.state(mover, "offset"), Some(n(expected)), "{mode}");
    }
}
