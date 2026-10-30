//! Keyboard history routing and the input boundaries of real packages.

use super::*;

const ROOT: &str = "screens/app.dsn#app";

fn loaded(source: &str, templates: &[(&str, &str)]) -> Engine {
    let mut files = vec![("package.dsn", package::MANIFEST.as_bytes()), ("pages/app.dsn", source.as_bytes())];
    files.extend(templates.iter().map(|&(path, source)| (path, source.as_bytes())));
    package::loaded(&files)
}

fn frame(engine: &mut Engine, t: f64) -> TickOutput {
    let out = tick(engine, t);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    out
}

fn send_key(engine: &mut Engine, t: f64, id: u64, name: &str, modifiers: Modifiers) -> TickOutput {
    let mut message = key(t, id, name, modifiers.shift);
    let MessageBody::Input(Input { kind: InputKind::Key(input), .. }) = &mut message.body else {
        unreachable!()
    };
    input.modifiers = modifiers;
    engine.send(message);
    frame(engine, t + 0.1)
}

fn command(engine: &mut Engine, t: f64, id: u64, name: &str, redo: bool) -> TickOutput {
    send_key(engine, t, id, name, Modifiers { ctrl: true, shift: redo, ..Modifiers::default() })
}

fn state(engine: &mut Engine, path: &str, name: &str, expected: Value) {
    assert_eq!(engine.state(path, name), Some(expected), "{path}.${name}");
}

fn value(engine: &mut Engine, path: &str) -> Value {
    let thing = engine.find(path).unwrap();
    engine.program.leaf(&engine.pipeline.geometry(), thing, crate::leaf!("input.value"))
}

#[test]
fn key_and_shortcut_match_one_ordered_dispatch() {
    let source = r#"page app

thing app
  geometry.size.width: 400
  geometry.size.height: 300
  layout.direction: rtl
  state.local: { $log: list<text> = [] }
  events.capture.interaction.keyboard.shortcut("mod+n"): add "capture" to $log
  interaction.keyboard.key("n"): add "key" to $log
  interaction.keyboard.shortcut("mod+n"): add "shortcut" to $log
  events.listen.app.interaction.keyboard.shortcut("mod+n"): add "listen" to $log
  interaction.keyboard.key("ArrowStart"): add "rtl key" to $log
  interaction.keyboard.shortcut("ArrowStart"): add "rtl shortcut" to $log
  events.capture.interaction.keyboard.shortcut("mod+p"): [add "stop" to $log, stop]
  interaction.keyboard.key("p"): add "unreachable key" to $log
  interaction.keyboard.shortcut("mod+p"): add "unreachable shortcut" to $log
  structure.screen: true
"#;
    let mut engine = loaded(source, &[]);
    command(&mut engine, 4.0, 1, "n", false);
    let mut expected = vec!["capture", "key", "shortcut", "listen"];
    state(&mut engine, ROOT, "log", Value::list(expected.iter().map(|s| text(s)).collect()));
    command(&mut engine, 5.0, 2, "n", true);
    expected.push("key");
    state(&mut engine, ROOT, "log", Value::list(expected.iter().map(|s| text(s)).collect()));
    send_key(&mut engine, 6.0, 3, "ArrowRight", Modifiers::default());
    expected.extend(["rtl key", "rtl shortcut"]);
    state(&mut engine, ROOT, "log", Value::list(expected.iter().map(|s| text(s)).collect()));
    let mut physical = key(7.0, 4, "т", false);
    let MessageBody::Input(Input { kind: InputKind::Key(input), .. }) = &mut physical.body else {
        unreachable!()
    };
    input.physical = "n".into();
    input.modifiers.ctrl = true;
    engine.send(physical);
    frame(&mut engine, 7.1);
    expected.extend(["capture", "shortcut", "listen"]);
    state(&mut engine, ROOT, "log", Value::list(expected.iter().map(|s| text(s)).collect()));
    command(&mut engine, 8.0, 5, "p", false);
    expected.push("stop");
    state(&mut engine, ROOT, "log", Value::list(expected.iter().map(|s| text(s)).collect()));
}

#[test]
fn shortcuts_share_dispatch_and_restore_all_tracked_values() {
    let source = r#"page app

thing app
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $items: list<number> = [], $count = 0, $twice = 0, $log: list<text> = [], $guard = false, $blocked = 0 }
  state.history: { $items, $count, $twice }
  state.derived: { $can = self.state.history.can-undo, $redo = self.state.history.can-redo }
  logic.when($count, changes): set $twice = $count * 2
  events.capture.interaction.keyboard.shortcut("mod+n"): add "capture" to $log
  interaction.keyboard.key("n"): add "key" to $log
  interaction.keyboard.shortcut("mod+n"): [add "shortcut" to $log, add 7 to $items, set $count = $count + 1]
  events.listen.app.interaction.keyboard.shortcut("mod+n"): add "listen" to $log
  interaction.keyboard.shortcut("mod+z"): if $guard then [set $blocked = $blocked + 1, prevent]
  interaction.keyboard.key("F2"): set $guard = not $guard
  structure.screen: true
"#;
    let mut engine = loaded(source, &[]);
    command(&mut engine, 4.0, 1, "n", false);
    state(&mut engine, ROOT, "items", Value::list(vec![n(7.0)]));
    state(&mut engine, ROOT, "count", n(1.0));
    state(&mut engine, ROOT, "twice", n(2.0));
    state(&mut engine, ROOT, "log", Value::list(["capture", "key", "shortcut", "listen"].map(text).to_vec()));
    send_key(&mut engine, 5.0, 2, "F2", Modifiers::default());
    command(&mut engine, 6.0, 3, "z", false);
    state(&mut engine, ROOT, "blocked", n(1.0));
    state(&mut engine, ROOT, "count", n(1.0));
    send_key(&mut engine, 7.0, 4, "F2", Modifiers::default());
    command(&mut engine, 8.0, 5, "z", false);
    state(&mut engine, ROOT, "items", Value::list(vec![]));
    state(&mut engine, ROOT, "count", n(0.0));
    state(&mut engine, ROOT, "twice", n(0.0));
    state(&mut engine, ROOT, "can", Value::Boolean(false));
    state(&mut engine, ROOT, "redo", Value::Boolean(true));
    command(&mut engine, 9.0, 6, "z", true);
    state(&mut engine, ROOT, "items", Value::list(vec![n(7.0)]));
    state(&mut engine, ROOT, "twice", n(2.0));
}

#[test]
fn history_keys_skip_empty_nearer_stacks() {
    let source = r#"page app

thing app
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $outer = 0 }
  state.history: { $outer }
  interaction.keyboard.shortcut("mod+o"): set $outer = $outer + 1
  structure.screen: true

  thing owner
    geometry.size.width: 200
    geometry.size.height: 100
    state.local: { $inner = 0 }
    state.history: { $inner }
    interaction.keyboard.shortcut("mod+i"): set $inner = $inner + 1

    thing target
      geometry.size.width: 80
      geometry.size.height: 40
      interaction.focus.focusable: true
      accessibility.label: "Target"
"#;
    let owner = format!("{ROOT}/owner");
    let target = format!("{owner}/target");
    let mut engine = loaded(source, &[]);
    send_key(&mut engine, 4.0, 1, "Tab", Modifiers::default());
    assert_eq!(engine.focused(), engine.find(&target));
    command(&mut engine, 5.0, 2, "o", false);
    command(&mut engine, 6.0, 3, "z", false);
    state(&mut engine, ROOT, "outer", n(0.0));
    state(&mut engine, &owner, "inner", n(0.0));
    command(&mut engine, 7.0, 4, "z", true);
    state(&mut engine, ROOT, "outer", n(1.0));
    command(&mut engine, 8.0, 5, "i", false);
    command(&mut engine, 9.0, 6, "z", false);
    state(&mut engine, &owner, "inner", n(0.0));
    state(&mut engine, ROOT, "outer", n(1.0));
    command(&mut engine, 10.0, 7, "z", false);
    state(&mut engine, ROOT, "outer", n(0.0));
    command(&mut engine, 11.0, 8, "z", true);
    state(&mut engine, &owner, "inner", n(1.0));
    state(&mut engine, ROOT, "outer", n(0.0));
    command(&mut engine, 12.0, 9, "z", true);
    state(&mut engine, ROOT, "outer", n(1.0));
    let empty = command(&mut engine, 13.0, 10, "z", true);
    assert_eq!(
        empty.inputs,
        [InputResult { id: 10, consumed: false, text_input: false, native_drag_ready: false }]
    );
}

#[test]
fn bound_typing_uses_history_and_keeps_text_delete_and_local_undo() {
    let source = r#"page app

thing app
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: vertical
  state.local: { $stored: text = "", $deleted = 0 }
  state.history: { $stored }
  state.derived: { $can = self.state.history.can-undo, $redo = self.state.history.can-redo }
  interaction.keyboard.shortcut("Delete"): set $deleted = $deleted + 1
  structure.screen: true

  thing field
    structure.instance: entry
    value: $stored

  thing local
    geometry.size.width: 200
    geometry.size.height: 28
    input.type: line
    accessibility.label: "Local"
"#;
    let template = r#"thing entry
  structure.template: true
  structure.parameters: { $value: bind text }
  geometry.size.width: 200
  geometry.size.height: 28
  input.type: line
  input.value: $value
  accessibility.label: "Entry"
"#;
    let mut engine = loaded(source, &[("templates/entry.dsn", template)]);
    let field = format!("{ROOT}/field");
    let local = format!("{ROOT}/local");
    send_key(&mut engine, 4.0, 1, "Tab", Modifiers::default());
    assert_eq!(engine.focused(), engine.find(&field));
    for (t, id, inserted) in [(10.0, 2, "a"), (100.0, 3, "b")] {
        engine.send(text_event(t, id, TextEvent::Insert { text: inserted.into() }));
        frame(&mut engine, t + 0.1);
    }
    state(&mut engine, ROOT, "stored", text("ab"));
    command(&mut engine, 110.0, 4, "z", false);
    state(&mut engine, ROOT, "stored", text(""));
    state(&mut engine, ROOT, "can", Value::Boolean(false));
    state(&mut engine, ROOT, "redo", Value::Boolean(true));
    command(&mut engine, 120.0, 5, "z", true);
    send_key(&mut engine, 130.0, 6, "ArrowLeft", Modifiers::default());
    send_key(&mut engine, 140.0, 7, "Delete", Modifiers::default());
    state(&mut engine, ROOT, "stored", text("a"));
    state(&mut engine, ROOT, "deleted", n(0.0));
    command(&mut engine, 150.0, 8, "z", false);
    state(&mut engine, ROOT, "stored", text("ab"));
    send_key(&mut engine, 160.0, 9, "Tab", Modifiers::default());
    assert_eq!(engine.focused(), engine.find(&local));
    engine.send(text_event(170.0, 10, TextEvent::Insert { text: "xy".into() }));
    frame(&mut engine, 170.1);
    assert_eq!(value(&mut engine, &local), text("xy"));
    command(&mut engine, 180.0, 11, "z", false);
    assert_eq!(value(&mut engine, &local), text(""));
    state(&mut engine, ROOT, "stored", text("ab"));
}

#[test]
fn keyboard_tasks_split_pointer_history_steps() {
    let source = r#"page app

thing app
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $n = 0, $twice = 0 }
  state.history: { $n, $twice }
  logic.when($n, changes): set $twice = $n * 2
  interaction.pointer.press: set $n = $n + 1
  interaction.pointer.move: set $n = $n + 1
  interaction.pointer.release: set $n = $n + 1
  interaction.keyboard.key("F1"): set $n = $n + 10
  structure.screen: true
"#;
    let mut engine = loaded(source, &[]);
    engine.send(press(4.0, 1, PointerPhase::Down, 20.0, 20.0));
    frame(&mut engine, 4.1);
    engine.send(press(5.0, 2, PointerPhase::Move, 30.0, 20.0));
    frame(&mut engine, 5.1);
    state(&mut engine, ROOT, "n", n(2.0));
    send_key(&mut engine, 6.0, 3, "F1", Modifiers::default());
    state(&mut engine, ROOT, "n", n(12.0));
    engine.send(press(7.0, 4, PointerPhase::Move, 40.0, 20.0));
    frame(&mut engine, 7.1);
    engine.send(press(8.0, 5, PointerPhase::Up, 40.0, 20.0));
    frame(&mut engine, 8.1);
    state(&mut engine, ROOT, "n", n(14.0));
    for (t, id, expected) in [(9.0, 6, 12.0), (10.0, 7, 2.0), (11.0, 8, 0.0)] {
        command(&mut engine, t, id, "z", false);
        state(&mut engine, ROOT, "n", n(expected));
        state(&mut engine, ROOT, "twice", n(expected * 2.0));
    }
}

#[test]
fn extra_buttons_keep_the_initiating_pointer_step() {
    let source = r#"page app

thing app
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $n = 0 }
  state.history: { $n }
  interaction.pointer.press: set $n = $n + 1
  interaction.pointer.move: set $n = $n + 1
  interaction.pointer.release: set $n = $n + 1
  structure.screen: true
"#;
    let mut engine = loaded(source, &[]);
    use desen_frame::PointerButton::{Primary, Secondary};
    let inputs = [
        (PointerPhase::Down, Some(Primary), vec![Primary], 20.0),
        (PointerPhase::Move, None, vec![Primary], 30.0),
        (PointerPhase::Down, Some(Secondary), vec![Primary, Secondary], 30.0),
        (PointerPhase::Move, None, vec![Primary, Secondary], 40.0),
        (PointerPhase::Up, Some(Primary), vec![Secondary], 40.0),
    ];
    for (index, (phase, button, buttons, x)) in inputs.into_iter().enumerate() {
        let t = 4.0 + index as f64;
        let mut message = pointer(t, 1 + index as u64, phase, x, 20.0);
        let MessageBody::Input(Input { kind: InputKind::Pointer(input), .. }) = &mut message.body else {
            unreachable!()
        };
        input.button = button;
        input.buttons = buttons;
        engine.send(message);
        frame(&mut engine, t + 0.1);
    }
    state(&mut engine, ROOT, "n", n(4.0));
    let mut message = pointer(9.0, 6, PointerPhase::Move, 50.0, 20.0);
    let MessageBody::Input(Input { kind: InputKind::Pointer(input), .. }) = &mut message.body else {
        unreachable!()
    };
    input.buttons = vec![Secondary];
    engine.send(message);
    frame(&mut engine, 9.1);
    state(&mut engine, ROOT, "n", n(5.0));
    command(&mut engine, 10.0, 7, "z", false);
    state(&mut engine, ROOT, "n", n(4.0));
    command(&mut engine, 11.0, 8, "z", false);
    state(&mut engine, ROOT, "n", n(0.0));
}

#[test]
fn clipboard_paste_is_a_separate_bound_history_step() {
    let source = r#"page app

thing app
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $stored: text = "" }
  state.history: { $stored }
  structure.screen: true

  thing field
    geometry.size.width: 200
    geometry.size.height: 28
    input.type: line
    input.value: $stored
    accessibility.label: "Entry"
"#;
    let mut engine = loaded(source, &[]);
    send_key(&mut engine, 4.0, 1, "Tab", Modifiers::default());
    assert_eq!(engine.focused(), engine.find(&format!("{ROOT}/field")));
    engine.send(text_event(10.0, 2, TextEvent::Insert { text: "a".into() }));
    frame(&mut engine, 10.1);
    engine.send(Message {
        t: 20.0,
        body: MessageBody::Input(Input {
            id: 3,
            kind: InputKind::Clipboard(desen_frame::ClipboardInput {
                command: desen_frame::ClipboardCommand::Paste,
                text: Some("b".into()),
                files: Vec::new(),
            }),
        }),
    });
    frame(&mut engine, 20.1);
    state(&mut engine, ROOT, "stored", text("ab"));
    command(&mut engine, 30.0, 4, "z", false);
    state(&mut engine, ROOT, "stored", text("a"));
    command(&mut engine, 40.0, 5, "z", false);
    state(&mut engine, ROOT, "stored", text(""));
    command(&mut engine, 50.0, 6, "z", true);
    state(&mut engine, ROOT, "stored", text("a"));
    command(&mut engine, 60.0, 7, "z", true);
    state(&mut engine, ROOT, "stored", text("ab"));
}

#[test]
fn arrow_repeats_restore_one_movement_step() {
    let source = r#"page app

thing app
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: free
  structure.screen: true

  thing mover
    geometry.size.width: 40
    geometry.size.height: 20
    geometry.position.x: $x
    geometry.position.y: $y
    interaction.focus.focusable: true
    accessibility.label: "Mover"
    state.local: { $x = 20, $y = 20, $sx = 0, $sy = 0 }
    state.history: { $x, $y }
    manipulation.movable.axis: both
    manipulation.movable.start: [set $sx = $x, set $sy = $y]
    manipulation.movable.move: [set $x = $sx + event.offset(world).x, set $y = $sy + event.offset(world).y]
    manipulation.movable.end: if event.cancelled then [set $x = $sx, set $y = $sy]
"#;
    let mut engine = loaded(source, &[]);
    let mover = format!("{ROOT}/mover");
    click(&mut engine, 4.0, 1, 25.0, 25.0);
    frame(&mut engine, 4.2);
    assert_eq!(engine.focused(), engine.find(&mover));
    send_key(&mut engine, 5.0, 3, "ArrowRight", Modifiers::default());
    let mut repeated = key(6.0, 4, "ArrowRight", false);
    let MessageBody::Input(Input { kind: InputKind::Key(input), .. }) = &mut repeated.body else {
        unreachable!()
    };
    input.repeat = true;
    engine.send(repeated);
    frame(&mut engine, 6.1);
    let mut released = key(7.0, 5, "ArrowRight", false);
    let MessageBody::Input(Input { kind: InputKind::Key(input), .. }) = &mut released.body else {
        unreachable!()
    };
    input.kind = desen_frame::KeyPhase::Up;
    engine.send(released);
    frame(&mut engine, 7.1);
    state(&mut engine, &mover, "x", n(22.0));
    command(&mut engine, 8.0, 6, "z", false);
    state(&mut engine, &mover, "x", n(20.0));
    command(&mut engine, 9.0, 7, "z", true);
    state(&mut engine, &mover, "x", n(22.0));
}
