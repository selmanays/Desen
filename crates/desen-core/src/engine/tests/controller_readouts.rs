//! Current input-controller observations, shared by every mounted thing.

use super::package::MANIFEST;
use super::*;
use crate::base::archive::{Archive, Entry};
use desen_frame::{KeyInput, KeyPhase, PointerButton, WheelInput, WheelSource, WheelUnit};

const ROOT: &str = "screens/app.dsn#app";

fn app(source: &str) -> Engine {
    let source = crate::test_design::source("screens/app.dsn", source);
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "screens/app.dsn".into(), bytes: source.into_bytes() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let message = Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) };
    let Reply::Load(result) = engine.send(message) else { panic!("a load result") };
    assert!(result.ok, "{:?}", result.diagnostics);
    engine.send(launch(2.0, 400.0, 300.0));
    let output = tick(&mut engine, 3.0);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    engine
}

fn state(engine: &mut Engine, name: &str) -> Value {
    engine.state(ROOT, name).expect("declared state")
}

fn modifiers(shift: bool, alt: bool, ctrl: bool, cmd: bool, mod_key: bool) -> Value {
    pipeline::record(&[
        ("shift", Value::Boolean(shift)),
        ("alt", Value::Boolean(alt)),
        ("ctrl", Value::Boolean(ctrl)),
        ("cmd", Value::Boolean(cmd)),
        ("mod", Value::Boolean(mod_key)),
    ])
}

fn send(engine: &mut Engine, t: f64, id: u64, kind: InputKind) {
    engine.send(Message { t, body: MessageBody::Input(Input { id, kind }) });
    let output = tick(engine, t + 0.5);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
}

fn keyboard(name: &str, kind: KeyPhase, modifiers: Modifiers, repeat: bool) -> InputKind {
    InputKind::Key(KeyInput {
        kind,
        key: name.into(),
        physical: name.into(),
        text: None,
        repeat,
        modifiers,
        clipboard: None,
    })
}

fn pointer_event(kind: PointerPhase, pointer_type: PointerType, pressure: f32) -> PointerInput {
    PointerInput {
        kind,
        pointer: 1,
        pointer_type,
        button: None,
        buttons: Vec::new(),
        position: Point { x: 10.0, y: 10.0 },
        pressure,
        modifiers: Modifiers::default(),
    }
}

#[test]
fn mount_reads_the_empty_keyboard_controller_and_no_pointer_observation() {
    let mut engine = app(
        "thing app\n  geometry.size: 80\n  state.local: { $held: list<text>?, $modifiers: desen::Modifiers?, $type: symbol?, $pressure: number? }\n  lifecycle.mount: [ set $held = self.interaction.keyboard.held, set $modifiers = self.interaction.keyboard.modifiers, set $type = self.interaction.pointer.type, set $pressure = self.interaction.pointer.pressure, ]\n",
    );
    assert_eq!(state(&mut engine, "held"), Value::list(Vec::new()));
    assert_eq!(state(&mut engine, "modifiers"), modifiers(false, false, false, false, false));
    assert_eq!(state(&mut engine, "type"), Value::None);
    assert_eq!(state(&mut engine, "pressure"), Value::None);
}

#[test]
fn key_handlers_read_press_order_repeat_and_release_before_dispatch() {
    let mut engine = app(
        "thing app\n  geometry.size: 80\n  state.local: { $held: list<text>?, $modifiers: desen::Modifiers? }\n  interaction.keyboard.key(none, press): [ set $held = self.interaction.keyboard.held, set $modifiers = self.interaction.keyboard.modifiers, prevent, ]\n  interaction.keyboard.key(none, release): [ set $held = self.interaction.keyboard.held, set $modifiers = self.interaction.keyboard.modifiers, prevent, ]\n",
    );
    let shift = Modifiers { shift: true, ..Modifiers::default() };
    send(&mut engine, 4.0, 1, keyboard("a", KeyPhase::Down, shift, false));
    assert_eq!(state(&mut engine, "held"), Value::list(vec![Value::text("a")]));
    assert_eq!(state(&mut engine, "modifiers"), modifiers(true, false, false, false, false));
    send(&mut engine, 5.0, 2, keyboard("b", KeyPhase::Down, shift, false));
    send(&mut engine, 6.0, 3, keyboard("a", KeyPhase::Down, shift, true));
    assert_eq!(state(&mut engine, "held"), Value::list(vec![Value::text("a"), Value::text("b")]));
    send(&mut engine, 7.0, 4, keyboard("a", KeyPhase::Up, Modifiers::default(), false));
    assert_eq!(state(&mut engine, "held"), Value::list(vec![Value::text("b")]));
    assert_eq!(state(&mut engine, "modifiers"), modifiers(false, false, false, false, false));
    send(&mut engine, 8.0, 5, keyboard("b", KeyPhase::Up, Modifiers::default(), false));
    assert_eq!(state(&mut engine, "held"), Value::list(Vec::new()));
}

#[test]
fn pointer_and_wheel_handlers_read_their_actual_modifier_observation() {
    let mut engine = app(
        "thing app\n  geometry.size: 80\n  state.local: { $modifiers: desen::Modifiers? }\n  interaction.pointer.move: set $modifiers = self.interaction.keyboard.modifiers\n  interaction.pointer.wheel: [ set $modifiers = self.interaction.keyboard.modifiers, prevent, ]\n",
    );
    let mut pointer = pointer_event(PointerPhase::Move, PointerType::Mouse, 0.0);
    pointer.modifiers = Modifiers { ctrl: true, alt: true, ..Modifiers::default() };
    send(&mut engine, 4.0, 1, InputKind::Pointer(pointer));
    assert_eq!(state(&mut engine, "modifiers"), modifiers(false, true, true, false, true));
    send(
        &mut engine,
        5.0,
        2,
        InputKind::Wheel(WheelInput {
            position: Point { x: 10.0, y: 10.0 },
            delta: Point { x: 0.0, y: 8.0 },
            unit: WheelUnit::Px,
            modifiers: Modifiers { shift: true, ..Modifiers::default() },
            source: WheelSource::Trackpad,
            phase: None,
            momentum: false,
        }),
    );
    assert_eq!(state(&mut engine, "modifiers"), modifiers(true, false, false, false, false));
}

#[test]
fn pointer_handlers_read_hardware_and_mouse_button_pressure_before_dispatch() {
    let mut engine = app(
        "thing app\n  geometry.size: 80\n  state.local: { $type: symbol?, $pressure: number? }\n  interaction.pointer.press(none): [ set $type = self.interaction.pointer.type, set $pressure = self.interaction.pointer.pressure, ]\n  interaction.pointer.move: [ set $type = self.interaction.pointer.type, set $pressure = self.interaction.pointer.pressure, ]\n  interaction.pointer.release(none): [ set $type = self.interaction.pointer.type, set $pressure = self.interaction.pointer.pressure, ]\n",
    );
    send(&mut engine, 4.0, 1, InputKind::Pointer(pointer_event(PointerPhase::Move, PointerType::Pen, 0.75)));
    assert_eq!(state(&mut engine, "type"), Value::symbol("pen"));
    assert_eq!(state(&mut engine, "pressure"), n(0.75));
    let mut pointer = pointer_event(PointerPhase::Down, PointerType::Mouse, 0.9);
    pointer.button = Some(PointerButton::Primary);
    pointer.buttons.push(PointerButton::Primary);
    send(&mut engine, 5.0, 2, InputKind::Pointer(pointer));
    assert_eq!(state(&mut engine, "type"), Value::symbol("mouse"));
    assert_eq!(state(&mut engine, "pressure"), n(0.5));
    let mut pointer = pointer_event(PointerPhase::Up, PointerType::Mouse, 0.9);
    pointer.button = Some(PointerButton::Primary);
    send(&mut engine, 6.0, 3, InputKind::Pointer(pointer));
    assert_eq!(state(&mut engine, "pressure"), n(0.0));
}

#[test]
fn synthesized_keyboard_click_reads_its_real_type_and_zero_pressure() {
    let mut engine = app(
        "thing app\n  geometry.size: 80\n  accessibility.label: \"Activate\"\n  interaction.focus.focusable: true\n  state.local: { $type: symbol?, $pressure: number? }\n  interaction.pointer.click: [ set $type = self.interaction.pointer.type, set $pressure = self.interaction.pointer.pressure, ]\n",
    );
    send(&mut engine, 4.0, 1, keyboard("Tab", KeyPhase::Down, Modifiers::default(), false));
    assert!(engine.focused().is_some(), "Tab reaches the authored focusable thing");
    send(&mut engine, 5.0, 2, keyboard("Space", KeyPhase::Down, Modifiers::default(), false));
    send(&mut engine, 6.0, 3, keyboard("Space", KeyPhase::Up, Modifiers::default(), false));
    assert_eq!(state(&mut engine, "type"), Value::symbol("keyboard"));
    assert_eq!(state(&mut engine, "pressure"), n(0.0));
}

#[test]
fn globals_reach_late_readers_and_window_blur_clears_the_keyboard_model() {
    let mut engine = app(
        "thing app\n  geometry.size: 80\n  state.local: { $present = false, $released: number = 0, $blurHeld: list<text>?, $blurModifiers: desen::Modifiers? }\n  lifecycle.suspend(start): [ set $blurHeld = self.interaction.keyboard.held, set $blurModifiers = self.interaction.keyboard.modifiers, ]\n  state.derived: { $held = self.interaction.keyboard.held, $modifiers = self.interaction.keyboard.modifiers }\n  interaction.keyboard.key(\"a\", press): set $present = true\n  interaction.keyboard.key(none, release): set $released = $released + 1\n\n  thing child\n    existence.mounted: $present\n    state.local: { $atMountHeld: list<text>?, $atMountModifiers: desen::Modifiers?, $type: symbol?, $pressure: number? }\n    state.derived: { $currentHeld = self.interaction.keyboard.held, $currentModifiers = self.interaction.keyboard.modifiers }\n    lifecycle.mount: [ set $atMountHeld = self.interaction.keyboard.held, set $atMountModifiers = self.interaction.keyboard.modifiers, set $type = self.interaction.pointer.type, set $pressure = self.interaction.pointer.pressure, ]\n",
    );
    send(&mut engine, 4.0, 1, InputKind::Pointer(pointer_event(PointerPhase::Move, PointerType::Pen, 0.75)));
    let ctrl = Modifiers { ctrl: true, ..Modifiers::default() };
    send(&mut engine, 5.0, 2, keyboard("a", KeyPhase::Down, ctrl, false));
    let child = format!("{ROOT}/child");
    assert_eq!(engine.state(&child, "atMountHeld"), Some(Value::list(vec![Value::text("a")])));
    assert_eq!(engine.state(&child, "atMountModifiers"), Some(modifiers(false, false, true, false, true)));
    assert_eq!(engine.state(&child, "type"), Some(Value::symbol("pen")));
    assert_eq!(engine.state(&child, "pressure"), Some(n(0.75)));
    engine.send(Message {
        t: 6.0,
        body: MessageBody::Environment(EnvironmentUpdate {
            window_focused: Some(false),
            suspended: Some(true),
            ..EnvironmentUpdate::default()
        }),
    });
    let output = tick(&mut engine, 7.0);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert_eq!(state(&mut engine, "held"), Value::list(Vec::new()));
    assert_eq!(state(&mut engine, "modifiers"), modifiers(false, false, false, false, false));
    assert_eq!(engine.state(&child, "currentHeld"), Some(Value::list(Vec::new())));
    assert_eq!(engine.state(&child, "currentModifiers"), Some(modifiers(false, false, false, false, false)));
    assert_eq!(state(&mut engine, "blurHeld"), Value::list(Vec::new()));
    assert_eq!(state(&mut engine, "blurModifiers"), modifiers(false, false, false, false, false));
    assert_eq!(state(&mut engine, "released"), n(0.0));
}

fn pointer_at(kind: PointerPhase, x: f32, y: f32) -> InputKind {
    let mut pointer = pointer_event(kind, PointerType::Mouse, 0.0);
    pointer.position = Point { x, y };
    if matches!(kind, PointerPhase::Down | PointerPhase::Up) {
        pointer.button = Some(PointerButton::Primary);
    }
    if kind == PointerPhase::Down {
        pointer.buttons.push(PointerButton::Primary);
    }
    InputKind::Pointer(pointer)
}

#[test]
fn mount_reads_no_pointer_and_the_real_zero_dispatched_movement() {
    let mut engine = app(
        "thing app\n  geometry.size: 80\n  state.local: { $position: desen::Point?, $local: desen::Point?, $viewport: desen::Point? }\n  lifecycle.mount: [ set $position = self.interaction.pointer.position(local), set $local = self.interaction.pointer.delta(local), set $viewport = self.interaction.pointer.delta(viewport), ]\n",
    );
    assert_eq!(state(&mut engine, "position"), Value::None);
    assert_eq!(state(&mut engine, "local"), pipeline::point_value(0.0, 0.0));
    assert_eq!(state(&mut engine, "viewport"), pipeline::point_value(0.0, 0.0));
}

#[test]
fn cached_pointer_readouts_observe_current_input_before_its_move_handler() {
    let mut engine = app(
        "thing app\n  geometry.size: 80\n  scroll.scrollable: true\n  scroll.zoom.value: 2\n  scroll.zoom.max: 2\n  state.derived: { $position = self.interaction.pointer.position(world), $delta = self.interaction.pointer.delta(world) }\n  state.local: { $handledPosition: desen::Point?, $handledDelta: desen::Point? }\n  interaction.pointer.move: [ set $handledPosition = $position, set $handledDelta = $delta, ]\n",
    );
    assert_eq!(state(&mut engine, "position"), Value::None);
    assert_eq!(state(&mut engine, "delta"), pipeline::point_value(0.0, 0.0));
    send(&mut engine, 4.0, 1, pointer_at(PointerPhase::Move, 10.0, 12.0));
    assert_eq!(state(&mut engine, "handledPosition"), pipeline::point_value(5.0, 6.0));
    assert_eq!(state(&mut engine, "handledDelta"), pipeline::point_value(0.0, 0.0));
    send(&mut engine, 5.0, 2, pointer_at(PointerPhase::Move, 24.0, 30.0));
    assert_eq!(state(&mut engine, "position"), pipeline::point_value(12.0, 15.0));
    assert_eq!(state(&mut engine, "delta"), pipeline::point_value(7.0, 9.0));
    assert_eq!(state(&mut engine, "handledPosition"), pipeline::point_value(12.0, 15.0));
    assert_eq!(state(&mut engine, "handledDelta"), pipeline::point_value(7.0, 9.0));
}

#[test]
fn delta_retains_the_last_dispatched_move_through_press_release_leave_and_no_hit() {
    let mut engine = app(
        "thing app\n  geometry.size: 80\n  state.derived: { $delta = self.interaction.pointer.delta(local), $position = self.interaction.pointer.position(local) }\n  state.local: { $handled: desen::Point? }\n  interaction.pointer.press(none): set $handled = self.interaction.pointer.delta(local)\n  interaction.pointer.release(none): set $handled = self.interaction.pointer.delta(local)\n",
    );
    send(&mut engine, 4.0, 1, pointer_at(PointerPhase::Move, 10.0, 12.0));
    send(&mut engine, 5.0, 2, pointer_at(PointerPhase::Move, 24.0, 30.0));
    let movement = pipeline::point_value(14.0, 18.0);
    assert_eq!(state(&mut engine, "delta"), movement);
    for (i, phase) in [PointerPhase::Down, PointerPhase::Up, PointerPhase::Leave].into_iter().enumerate() {
        send(&mut engine, 6.0 + i as f64, 3 + i as u64, pointer_at(phase, 24.0, 30.0));
        assert_eq!(state(&mut engine, "delta"), movement, "{phase:?}");
        assert_eq!(state(&mut engine, "handled"), movement, "the latest handler reads the retained move");
    }
    assert_eq!(state(&mut engine, "position"), Value::None);
    send(&mut engine, 9.0, 6, pointer_at(PointerPhase::Move, 200.0, 200.0));
    assert_eq!(state(&mut engine, "delta"), movement, "a move with no event target is not dispatched");
}

#[test]
fn late_mount_has_the_actual_viewport_observation_and_no_unmeasured_local_basis() {
    let mut engine = app(
        "thing app\n  geometry.size: 80\n  state.local: { $present = false }\n  interaction.keyboard.key(\"a\", press): set $present = true\n\n  thing child\n    existence.mounted: $present\n    geometry.size: 20\n    state.local: { $position: desen::Point?, $local: desen::Point?, $viewport: desen::Point? }\n    state.derived: { $current = self.interaction.pointer.delta(local) }\n    lifecycle.mount: [ set $position = self.interaction.pointer.position(viewport), set $local = self.interaction.pointer.delta(local), set $viewport = self.interaction.pointer.delta(viewport), ]\n",
    );
    send(&mut engine, 4.0, 1, pointer_at(PointerPhase::Move, 10.0, 12.0));
    send(&mut engine, 5.0, 2, pointer_at(PointerPhase::Move, 24.0, 30.0));
    send(&mut engine, 6.0, 3, keyboard("a", KeyPhase::Down, Modifiers::default(), false));
    let child = format!("{ROOT}/child");
    assert_eq!(engine.state(&child, "position"), Some(pipeline::point_value(24.0, 30.0)));
    assert_eq!(engine.state(&child, "local"), Some(Value::None));
    assert_eq!(engine.state(&child, "viewport"), Some(pipeline::point_value(14.0, 18.0)));
    assert_eq!(engine.state(&child, "current"), Some(pipeline::point_value(14.0, 18.0)));
}

#[test]
fn cached_caret_bounds_follow_real_selection_changes_without_a_new_layout_box() {
    let mut engine = app(
        "thing app\n  geometry.size: 80\n\n  thing field\n    geometry.size.width: 80\n    geometry.size.height: 24\n    input.type: line\n    accessibility.label: \"Field\"\n    input.value: \"abc\"\n    state.derived: { $caret = self.input.caret.bounds(local) }\n\n  thing button\n    geometry.size: 20\n    interaction.focus.focusable: true\n    accessibility.label: \"Other\"\n",
    );
    let field = format!("{ROOT}/field");
    assert_eq!(engine.state(&field, "caret"), Some(Value::None));
    send(&mut engine, 4.0, 1, keyboard("Tab", KeyPhase::Down, Modifiers::default(), false));
    let first = engine.state(&field, "caret").unwrap();
    assert_ne!(first, Value::None, "focus produces a measured caret");
    send(&mut engine, 5.0, 2, keyboard("ArrowLeft", KeyPhase::Down, Modifiers::default(), false));
    let next = engine.state(&field, "caret").unwrap();
    assert_ne!(next, Value::None);
    assert_ne!(next, first, "the input box is unchanged but the caret moved");
    send(&mut engine, 6.0, 3, keyboard("Tab", KeyPhase::Down, Modifiers::default(), false));
    assert_eq!(engine.state(&field, "caret"), Some(Value::None));
}
