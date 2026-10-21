//! The focused text input against the fake scene: how its edits, its
//! composition, its selection and its commit reach the design, how it
//! scrolls to its caret, and where a paste is placed (06 §9.3, schema/03
//! I3–I9, M4).

use super::*;

/// A selected value changes the input through state and a watcher. The
/// next frame must paint it even when focus belonged to the removed
/// choice, without another press on the field.
#[test]
fn a_choice_that_unmounts_paints_its_external_input_value_in_the_same_frame() {
    let source = "page app

thing app
  geometry.size.width: self.responsive.viewport.width
  geometry.size.height: self.responsive.viewport.height
  layout.flow: vertical
  state.local: { $open = false, $stored: text = \"\", $shown: text = \"\" }
  logic.when($stored, changes): set $shown = $stored
  structure.screen: true

  thing field
    geometry.size.width: 200
    geometry.size.height: 28
    content.text.font: mono
    content.text.size: 12
    content.text.fill: #112233
    input.value: $shown
    input.type: line
    accessibility.label: \"Value\"

    thing choose
      geometry.position: absolute
      geometry.position.alignment: end
      geometry.size.width: 24
      geometry.size.height: fill
      interaction.pointer.click: set $open = not $open
      interaction.focus.focusable: true
      accessibility.label: \"Choose\"

  thing option
    existence.mounted: $open
    geometry.size.width: 200
    geometry.size.height: 28
    interaction.pointer.click: [set $stored = \"true\", set $shown = $stored, set $open = false]
    interaction.focus.focusable: true
    accessibility.label: \"True\"
";
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("pages/app.dsn", source.as_bytes()),
    ]);
    let root = "screens/app.dsn#app";
    let field = engine.find(&format!("{root}/field")).unwrap();
    let field_box = bounds(&engine, field);
    click(&mut engine, 4.0, 1, (field_box.x + 5.0) as f32, (field_box.y + 5.0) as f32);
    tick(&mut engine, 4.5);
    let choose = engine.find(&format!("{root}/field/choose")).unwrap();
    let choose_box = bounds(&engine, choose);
    click(&mut engine, 5.0, 3, (choose_box.x + 5.0) as f32, (choose_box.y + 5.0) as f32);
    tick(&mut engine, 5.5);
    let option = engine.find(&format!("{root}/option")).unwrap();
    let option_box = bounds(&engine, option);
    click(&mut engine, 6.0, 5, (option_box.x + 5.0) as f32, (option_box.y + 5.0) as f32);
    let out = tick(&mut engine, 6.5);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(engine.state(root, "stored"), Some(text("true")));
    assert_eq!(engine.state(root, "shown"), Some(text("true")));
    let glyphs: usize = frame_parts(&out)
        .iter()
        .map(|part| match part {
            PartKind::Text(text) => text.glyphs.len(),
            _ => 0,
        })
        .sum();
    assert_eq!(glyphs, 4, "the first frame paints all four letters of true");
}

/// The input scene with a focusable panel 2, launched and laid out, and
/// input 5 focused by Tab: the panel is the first stop, the input the
/// second.
fn focused_input() -> (Rc<RefCell<Fake>>, Live, Engine) {
    let (fake, live) = input_scene();
    fake.borrow_mut().set(2, "interaction.focus.focusable", Value::Boolean(true));
    let mut engine = Engine::with_program(Box::new(live.clone()));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    engine.send(key(3.0, 100, "Tab", false));
    engine.send(key(3.1, 101, "Tab", false));
    tick(&mut engine, 3.5);
    assert_eq!(engine.focused(), Some(5));
    (fake, live, engine)
}

/// An `input.commit`'s `value` and what the input's `input.value` leaf held
/// when it was dispatched.
type Committed = (Option<program::Field>, Option<Value>);

/// Records each `input.commit` at input 5.
fn commits(live: &Live) -> Rc<RefCell<Vec<Committed>>> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let record = seen.clone();
    live.on(
        5,
        "input.commit",
        Box::new(move |fake, payload| {
            record.borrow_mut().push((payload.get("value").cloned(), fake.leaf(5, "input.value")));
            false
        }),
    );
    seen
}

/// An IME preedit with its cursor at its end.
fn compose(t: f64, id: u64, preedit: &str) -> Message {
    let cursor = u32::try_from(preedit.chars().count()).unwrap_or(u32::MAX);
    text_event(t, id, TextEvent::Compose { text: preedit.into(), cursor })
}

/// 06 §9.3 items 3 and 7, §7.5: the composition's own handler hides the
/// input, so the layout task after it takes focus away. The preedit enters
/// the value and `input.value` is written before the leave commit.
#[test]
fn focus_lost_in_a_layout_task_writes_the_finished_preedit_before_the_commit() {
    let (fake, live, mut engine) = focused_input();
    live.on(
        5,
        "interaction.keyboard.composition",
        Box::new(|fake, _| {
            fake.set(5, "existence.visible", Value::Boolean(false));
            false
        }),
    );
    let seen = commits(&live);
    engine.send(compose(4.0, 1, "xy"));
    tick(&mut engine, 4.5);
    assert_eq!(engine.focused(), None);
    assert_eq!(fake.borrow().leaf(5, "input.value"), Some(text("abcxy")));
    let committed = Some(program::Field::Value(text("abcxy")));
    assert_eq!(*seen.borrow(), [(committed, Some(text("abcxy")))], "the value is written before the commit");
}

/// The `position` call of each `manipulation.clipboard.paste` that reaches
/// `thing`.
fn paste_positions(live: &Live, thing: ThingId) -> Rc<RefCell<Vec<Option<program::PayloadCall>>>> {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let record = seen.clone();
    live.on(
        thing,
        "manipulation.clipboard.paste",
        Box::new(move |_, payload| {
            let position = payload.calls.iter().find(|(name, _)| &**name == "position").map(|(_, c)| *c);
            record.borrow_mut().push(position);
            false
        }),
    );
    seen
}

/// schema/03 M4 item 5: a paste's position is the pointer's last known
/// position, which stays when the pointer leaves the window; before any
/// pointer position, the centre of the thing the paste went to. The chord
/// and the Edit menu's command place it alike.
#[test]
fn a_paste_goes_to_the_last_pointer_position_or_the_targets_centre() {
    let (_fake, live, mut engine) = focused_input();
    let seen = paste_positions(&live, 5);
    let ctrl = Modifiers { ctrl: true, ..Modifiers::default() };
    engine.send(chord(4.0, 1, "v", ctrl, Some("z")));
    tick(&mut engine, 4.5);
    engine.send(pointer(5.0, 2, PointerPhase::Move, 50.0, 60.0));
    engine.send(chord(5.1, 3, "v", ctrl, Some("z")));
    tick(&mut engine, 5.5);
    engine.send(pointer(6.0, 4, PointerPhase::Leave, 399.0, 0.0));
    engine.send(chord(6.1, 5, "v", ctrl, Some("z")));
    let menu = desen_frame::ClipboardInput {
        command: desen_frame::ClipboardCommand::Paste,
        text: Some("z".into()),
        files: Vec::new(),
    };
    engine.send(Message {
        t: 6.2,
        body: MessageBody::Input(Input { id: 6, kind: InputKind::Clipboard(menu) }),
    });
    tick(&mut engine, 6.5);
    let b = bounds(&engine, 5);
    let (x, y, width, height) = (b.x as f32, b.y as f32, b.width as f32, b.height as f32);
    let centre =
        program::PayloadCall::Point { x: f64::from(x + width / 2.0), y: f64::from(y + height / 2.0) };
    let last = program::PayloadCall::Point { x: 50.0, y: 60.0 };
    assert_eq!(*seen.borrow(), [Some(centre), Some(last), Some(last), Some(last)]);
}

/// I3, 06 §6.6 step 1: a key text editing does not consume, here Tab, still
/// ends a running composition first. Its value is written before the chain
/// goes on to Tab, whose focus move then commits it.
#[test]
fn a_key_that_ends_a_composition_writes_the_value_before_the_chain_goes_on() {
    let (fake, live, mut engine) = focused_input();
    let seen = commits(&live);
    engine.send(compose(4.0, 1, "xy"));
    tick(&mut engine, 4.5);
    engine.send(key(5.0, 2, "Tab", false));
    tick(&mut engine, 5.5);
    assert_eq!(engine.focused(), Some(2), "Tab moved focus on");
    assert_eq!(fake.borrow().leaf(5, "input.value"), Some(text("abcxy")));
    let committed = Some(program::Field::Value(text("abcxy")));
    assert_eq!(*seen.borrow(), [(committed, Some(text("abcxy")))]);
}

/// 06 §9.3 items 3 and 7, I4: the composition's handler makes the input
/// readonly, which ends the session while focus stays. The leave commit
/// comes in that task, the one that ended the session, not after the
/// layout that applies the row; the preedit enters the value and is
/// written before it. No later task commits again.
#[test]
fn a_session_that_stops_editing_commits_in_the_task_that_ended_it() {
    let (fake, live, mut engine) = focused_input();
    live.on(
        5,
        "interaction.keyboard.composition",
        Box::new(|fake, _| {
            fake.set(5, "input.readonly", Value::Boolean(true));
            false
        }),
    );
    let seen = commits(&live);
    live.take();
    engine.send(compose(4.0, 1, "xy"));
    tick(&mut engine, 4.5);
    let events: Vec<String> = live.take().into_iter().map(|(t, e)| format!("{t} {e}")).collect();
    assert_eq!(events, ["5 interaction.keyboard.composition", "5 input.commit"]);
    assert_eq!(engine.focused(), Some(5), "a readonly input keeps focus");
    assert_eq!(fake.borrow().readout(5, "content.text.editing"), Some(Value::Boolean(false)));
    assert_eq!(fake.borrow().leaf(5, "input.value"), Some(text("abcxy")));
    let committed = Some(program::Field::Value(text("abcxy")));
    assert_eq!(*seen.borrow(), [(committed.clone(), Some(text("abcxy")))]);
    engine.send(pointer(5.0, 2, PointerPhase::Move, 390.0, 290.0));
    tick(&mut engine, 5.5);
    assert_eq!(*seen.borrow(), [(committed, Some(text("abcxy")))], "once");
}

/// I2, I4: a subtree lock on an ancestor (`manipulation.editable` false on
/// the root) ends the session in the task whose handler wrote it.
#[test]
fn an_ancestors_lock_ends_the_session_in_the_task_that_wrote_it() {
    let (fake, live, mut engine) = focused_input();
    live.on(
        5,
        "interaction.keyboard.key",
        Box::new(|fake, _| {
            fake.set(1, "manipulation.editable", Value::Boolean(false));
            false
        }),
    );
    let seen = commits(&live);
    engine.send(key(4.0, 1, "F2", false));
    tick(&mut engine, 4.5);
    assert_eq!(*seen.borrow(), [(Some(program::Field::Value(text("abc"))), Some(text("abc")))]);
    assert_eq!(fake.borrow().readout(5, "content.text.editing"), Some(Value::Boolean(false)));
    assert_eq!(engine.focused(), Some(5));
}

/// I6: a value written while the input was unfocused reaches its model
/// when focus returns. The selection moves to the new value's end, and
/// `input.selection` and `input.caret.position` follow it.
#[test]
fn a_value_written_while_unfocused_moves_the_selection_on_refocus() {
    let (fake, _live, mut engine) = focused_input();
    engine.send(key(4.0, 1, "ArrowLeft", false));
    engine.send(key(4.1, 2, "ArrowLeft", false));
    engine.send(key(4.2, 3, "Tab", false));
    tick(&mut engine, 4.5);
    assert_eq!(engine.focused(), Some(2));
    assert_eq!(fake.borrow().readout(5, "input.caret.position"), Some(n(1.0)));
    fake.borrow_mut().set(5, "input.value", text("hello"));
    engine.send(key(5.0, 4, "Tab", false));
    tick(&mut engine, 5.5);
    assert_eq!(engine.focused(), Some(5));
    let end = pipeline::record(&[("start", n(5.0)), ("end", n(5.0))]);
    assert_eq!(fake.borrow().leaf(5, "input.selection"), Some(end));
    assert_eq!(fake.borrow().readout(5, "input.caret.position"), Some(n(5.0)));
}

/// I4: an input made readonly while unfocused has no editing session when
/// focus returns, so neither its rows reaching it nor focus leaving it
/// again commits.
#[test]
fn an_input_made_readonly_while_unfocused_commits_nothing_on_refocus() {
    let (fake, live, mut engine) = focused_input();
    engine.send(key(4.0, 1, "Tab", false));
    tick(&mut engine, 4.5);
    assert_eq!(engine.focused(), Some(2));
    let seen = commits(&live);
    fake.borrow_mut().set(5, "input.readonly", Value::Boolean(true));
    // Any task lets the next layout apply the row.
    engine.send(pointer(5.0, 2, PointerPhase::Move, 390.0, 290.0));
    tick(&mut engine, 5.5);
    engine.send(key(6.0, 3, "Tab", false));
    tick(&mut engine, 6.5);
    assert_eq!(engine.focused(), Some(5));
    engine.send(key(7.0, 4, "Tab", false));
    tick(&mut engine, 7.5);
    assert_eq!(engine.focused(), Some(2));
    assert!(seen.borrow().is_empty(), "{:?}", seen.borrow());
}

/// A value far wider than input 5's 200 px.
const LONG: &str = "abcdefghijklmnopqrstuvwxyzabcdefghijklmnopqrstuvwxyzabcdefghij";

/// The caret box of the last text-input session request in `out`.
fn session_caret(out: &TickOutput) -> Option<desen_frame::Rect> {
    out.requests.iter().rev().find_map(|r| match r {
        Request::TextInput(session) => Some(session.caret),
        _ => None,
    })
}

/// Whether input 5 shows the caret box `caret` in its bounds (I9).
fn shows_caret(engine: &Engine, caret: desen_frame::Rect) -> bool {
    let b = bounds(engine, 5);
    let (start, end) = (f64::from(caret.x), f64::from(caret.x + caret.width));
    start >= b.x - 0.5 && end <= b.x + b.width + 0.5
}

/// The input scene with input 5 holding LONG, launched, and the tick of
/// the Tab that focuses it (the first stop).
fn long_input() -> (Engine, TickOutput) {
    let (fake, live) = input_scene();
    fake.borrow_mut().set(5, "input.value", text(LONG));
    let mut engine = Engine::with_program(Box::new(live));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    engine.send(key(3.0, 100, "Tab", false));
    let out = tick(&mut engine, 3.5);
    assert_eq!(engine.focused(), Some(5));
    (engine, out)
}

/// I9, 06 §7.8: a focus move that is not a press shows the input, and the
/// input scrolls its text to show the caret the focus put at the end.
#[test]
fn a_focus_move_scrolls_the_input_to_its_caret() {
    let (engine, out) = long_input();
    let caret = session_caret(&out).expect("the session opens");
    assert!(shows_caret(&engine, caret), "{caret:?} in {:?}", bounds(&engine, 5));
}

/// I9: a paste edits the value and moves the caret, so the input scrolls
/// its text to show the caret, as after a typed edit.
#[test]
fn a_paste_scrolls_the_input_to_its_caret() {
    let (_fake, _live, mut engine) = focused_input();
    let ctrl = Modifiers { ctrl: true, ..Modifiers::default() };
    engine.send(chord(4.0, 1, "v", ctrl, Some(LONG)));
    let out = tick(&mut engine, 4.5);
    let caret = session_caret(&out).expect("the session follows the paste");
    assert!(shows_caret(&engine, caret), "{caret:?} in {:?}", bounds(&engine, 5));
}

/// I9: the Edit menu's select-all moves the caret to the value's end, so
/// the input scrolls its text to show it.
#[test]
fn select_all_scrolls_the_input_to_its_caret() {
    let (mut engine, _) = long_input();
    engine.send(key(4.0, 1, "Home", false));
    tick(&mut engine, 4.5);
    engine.send(Message {
        t: 5.0,
        body: MessageBody::Input(Input { id: 2, kind: InputKind::SelectAll { token: None } }),
    });
    let out = tick(&mut engine, 5.5);
    let caret = session_caret(&out).expect("the session follows the selection");
    assert!(shows_caret(&engine, caret), "{caret:?} in {:?}", bounds(&engine, 5));
}

/// I6, I9: a value written outside the input's edits while it is focused
/// moves the caret to its end, and the input scrolls its text to show it.
#[test]
fn an_external_value_scrolls_the_focused_input_to_its_caret() {
    let (_fake, live, mut engine) = focused_input();
    live.on(
        5,
        "interaction.keyboard.key",
        Box::new(|fake, _| {
            fake.set(5, "input.value", text(LONG));
            false
        }),
    );
    engine.send(key(4.0, 1, "F2", false));
    let out = tick(&mut engine, 4.5);
    let caret = session_caret(&out).expect("the session follows the value");
    assert!(shows_caret(&engine, caret), "{caret:?} in {:?}", bounds(&engine, 5));
}

// --- every task kind catches the input up (I4–I6, 06 §9.3) -------------------

/// A handler for `event` at `thing` that writes "hello" to input 5's value,
/// outside the input's own edits (I6).
fn writes_the_value_on(live: &Live, thing: ThingId, event: &'static str) {
    live.on(
        thing,
        event,
        Box::new(|fake, _| {
            fake.set(5, "input.value", text("hello"));
            false
        }),
    );
}

/// The value of the last text-input session request in `out`.
fn session_value(out: &TickOutput) -> Option<String> {
    out.requests.iter().rev().find_map(|r| match r {
        Request::TextInput(session) => Some(session.value.clone()),
        _ => None,
    })
}

/// I6 in the task that wrote "hello": input 5's model took the value, so
/// its selection went to the end and the tick's session carries it.
fn assert_caught_up(fake: &Rc<RefCell<Fake>>, out: &TickOutput) {
    let end = pipeline::record(&[("start", n(5.0)), ("end", n(5.0))]);
    assert_eq!(fake.borrow().leaf(5, "input.selection"), Some(end), "the selection is at the new end");
    assert_eq!(session_value(out).as_deref(), Some("hello"), "{:?}", out.requests);
}

/// The middle of input 5.
fn input_middle(engine: &Engine) -> (f32, f32) {
    let b = bounds(engine, 5);
    ((b.x + b.width / 2.0) as f32, (b.y + b.height / 2.0) as f32)
}

#[test]
fn a_wheel_task_catches_the_input_up_with_what_it_wrote() {
    let (fake, live, mut engine) = focused_input();
    writes_the_value_on(&live, 1, "interaction.pointer.wheel");
    engine.send(wheel_at(4.0, 1, (50.0, 50.0), (0.0, 10.0), Modifiers::default()));
    let out = tick(&mut engine, 4.5);
    assert_caught_up(&fake, &out);
}

#[test]
fn a_pinch_task_catches_the_input_up_with_what_it_wrote() {
    let (fake, live, mut engine) = focused_input();
    writes_the_value_on(&live, 1, "interaction.gesture.pinch");
    engine.send(pinch(4.0, 1, desen_frame::GesturePhase::Begin, 1.0, Point { x: 50.0, y: 50.0 }));
    let out = tick(&mut engine, 4.5);
    assert_caught_up(&fake, &out);
}

#[test]
fn a_double_click_task_catches_the_input_up_with_what_it_wrote() {
    let (fake, live, mut engine) = focused_input();
    writes_the_value_on(&live, 5, "interaction.pointer.double-click");
    let (x, y) = input_middle(&engine);
    click(&mut engine, 4.0, 1, x, y);
    click(&mut engine, 4.2, 3, x, y);
    let out = tick(&mut engine, 4.5);
    assert_caught_up(&fake, &out);
}

/// The secondary press queues the `context` follow-up (06 §4.9); the
/// release, whose task would catch the input up too, is not sent.
#[test]
fn a_context_task_catches_the_input_up_with_what_it_wrote() {
    let (fake, live, mut engine) = focused_input();
    writes_the_value_on(&live, 5, "interaction.pointer.context");
    let (x, y) = input_middle(&engine);
    let mut secondary = press(4.0, 1, PointerPhase::Down, x, y);
    if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut secondary.body {
        p.button = Some(desen_frame::PointerButton::Secondary);
        p.buttons = vec![desen_frame::PointerButton::Secondary];
    }
    engine.send(secondary);
    let out = tick(&mut engine, 4.5);
    assert_caught_up(&fake, &out);
}

/// 06 §5.11 item 2: losing window focus cancels the press on the input, and
/// the cancelled release's handler writes the value.
#[test]
fn a_window_blur_task_catches_the_input_up_with_what_it_wrote() {
    let (fake, live, mut engine) = focused_input();
    let (x, y) = input_middle(&engine);
    engine.send(press(4.0, 1, PointerPhase::Down, x, y));
    tick(&mut engine, 4.5);
    writes_the_value_on(&live, 5, "interaction.pointer.release");
    let blur = EnvironmentUpdate { window_focused: Some(false), ..EnvironmentUpdate::default() };
    engine.send(Message { t: 5.0, body: MessageBody::Environment(blur) });
    let out = tick(&mut engine, 5.5);
    assert_caught_up(&fake, &out);
}

/// 07 §12 item 2: `lifecycle.suspend` runs in the environment task.
#[test]
fn an_environment_task_catches_the_input_up_with_what_it_wrote() {
    let (fake, live, mut engine) = focused_input();
    writes_the_value_on(&live, 5, "lifecycle.suspend");
    let suspend = EnvironmentUpdate { suspended: Some(true), ..EnvironmentUpdate::default() };
    engine.send(Message { t: 4.0, body: MessageBody::Environment(suspend) });
    let out = tick(&mut engine, 4.5);
    assert_caught_up(&fake, &out);
}

/// 06 §5.6: the autoscroll's synthetic `move` reaches the captured input,
/// whose handler writes the value.
#[test]
fn an_autoscroll_task_catches_the_input_up_with_what_it_wrote() {
    let (fake, live) = input_scene();
    fake.borrow_mut().set(5, "input.value", text(LONG));
    let mut engine = Engine::with_program(Box::new(live.clone()));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    let b = bounds(&engine, 5);
    let y = (b.y + b.height / 2.0) as f32;
    engine.send(press(10.0, 1, PointerPhase::Down, (b.x + 2.0) as f32, y));
    tick(&mut engine, 11.0);
    let mut moved = press(20.0, 2, PointerPhase::Move, (b.x + b.width + 40.0) as f32, y);
    if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut moved.body {
        p.buttons = vec![desen_frame::PointerButton::Primary];
    }
    engine.send(moved);
    let dragging = tick(&mut engine, 21.0);
    assert!(dragging.schedule.vsync, "the autoscroll runs");
    writes_the_value_on(&live, 5, "interaction.pointer.move");
    let out = tick(&mut engine, 31.0);
    assert_caught_up(&fake, &out);
}

/// 07 §7.3: content moves away from a resting pointer, and the layout
/// task's hover `leave` handler writes the value.
#[test]
fn a_layout_task_catches_the_input_up_with_what_it_wrote() {
    let (fake, live, mut engine) = focused_input();
    engine.send(pointer(4.0, 1, PointerPhase::Move, 20.0, 20.0));
    tick(&mut engine, 4.5);
    assert_eq!(fake.borrow().readout(2, "interaction.pointer.hovered"), Some(Value::Boolean(true)));
    writes_the_value_on(&live, 2, "interaction.pointer.hover");
    live.on(
        5,
        "interaction.keyboard.key",
        Box::new(|fake, _| {
            fake.set(2, "geometry.size.width", n(5.0));
            false
        }),
    );
    engine.send(key(5.0, 2, "F2", false));
    let out = tick(&mut engine, 5.5);
    assert_eq!(fake.borrow().readout(2, "interaction.pointer.hovered"), Some(Value::Boolean(false)));
    assert_caught_up(&fake, &out);
}

// --- the core ends a composition: the shell resets its IME (09 §6.1) ----------

/// The last text-input session request in `out`.
fn last_session(out: &TickOutput) -> Option<desen_frame::TextInputSession> {
    out.requests.iter().rev().find_map(|r| match r {
        Request::TextInput(session) => Some(session.clone()),
        _ => None,
    })
}

/// 09 §6.1 item 5, I3: a composition the shell ends needs no reset, but a
/// key the IME let through reaches text editing while one runs, and the
/// core ends it itself: the session stays open and its update tells the
/// shell to drop its composition.
#[test]
fn a_key_that_ends_a_composition_resets_the_shells_ime() {
    let (_fake, _live, mut engine) = focused_input();
    engine.send(compose(4.0, 1, "xy"));
    engine.send(text_event(4.1, 2, TextEvent::ComposeEnd { text: "xy".into() }));
    let ended = last_session(&tick(&mut engine, 4.5)).expect("the session follows the composition");
    assert_eq!((ended.value.as_str(), ended.reset), ("abcxy", false), "the shell ended it");
    engine.send(compose(5.0, 3, "z"));
    let composing = last_session(&tick(&mut engine, 5.5)).expect("the session shows the preedit");
    assert!(composing.preedit.is_some() && !composing.reset, "{composing:?}");
    engine.send(key(6.0, 4, "ArrowLeft", false));
    let out = last_session(&tick(&mut engine, 6.5)).expect("the session follows the key");
    assert_eq!(
        (out.phase, out.value.as_str(), out.preedit, out.reset),
        (TextInputPhase::Update, "abcxyz", None, true)
    );
}

/// 09 §6.1 item 5, 06 §9.3 item 7: a pointer move's handler makes the input
/// readonly while a composition runs. The core ends the composition, the
/// session stays open, and its update tells the shell to drop it.
#[test]
fn a_row_that_ends_a_composition_resets_the_shells_ime() {
    let (_fake, live, mut engine) = focused_input();
    engine.send(compose(4.0, 1, "xy"));
    tick(&mut engine, 4.5);
    live.on(
        1,
        "interaction.pointer.move",
        Box::new(|fake, _| {
            fake.set(5, "input.readonly", Value::Boolean(true));
            false
        }),
    );
    engine.send(pointer(5.0, 2, PointerPhase::Move, 390.0, 290.0));
    let out = last_session(&tick(&mut engine, 5.5)).expect("the session follows the row");
    assert_eq!(
        (out.phase, out.value.as_str(), out.readonly, out.preedit, out.reset),
        (TextInputPhase::Update, "abcxy", true, None, true)
    );
}

/// A selection authored after focus reaches the editing model, including when
/// the same task switches a display-only input into an editable one.
#[test]
fn an_authored_selection_replaces_the_name_when_editing_starts() {
    let mut engine = running_app(
        "thing app\n  geometry.size: 200\n  state.local: { $editing = false, $value = \"thing-1\" }\n\n  thing field\n    geometry.size.width: 200\n    input.type: line\n    input.value: $value\n    input.editable: $editing\n    input.selection: $editing ? { start: 0, end: 7 } : none\n    interaction.focus.focusable: true\n    interaction.pointer.double-click: set $editing = true\n",
    );
    click(&mut engine, 3.0, 1, 5.0, 5.0);
    click(&mut engine, 3.1, 3, 5.0, 5.0);
    tick(&mut engine, 3.5);
    engine.send(text_event(4.0, 5, TextEvent::Insert { text: "card".into() }));
    tick(&mut engine, 4.5);
    assert_eq!(engine.state("screens/app.dsn#app", "value"), Some(text("card")));
    engine.send(key(5.0, 7, "ArrowLeft", true));
    engine.send(key(6.0, 9, "ArrowLeft", true));
    engine.send(key(7.0, 11, "ArrowRight", true));
    engine.send(text_event(8.0, 13, TextEvent::Insert { text: "X".into() }));
    tick(&mut engine, 8.5);
    assert_eq!(engine.state("screens/app.dsn#app", "value"), Some(text("carX")));
}

/// Selection indices count graphemes; subsequent native caret moves keep their
/// own selection rather than repeatedly applying the authored range.
#[test]
fn a_bound_selection_edits_graphemes_and_keeps_later_caret_moves() {
    let mut engine = running_app(
        "thing app\n  geometry.size: 200\n  state.local: { $value = \"a🙂éz\", $range: desen::TextRange = { start: 0, end: 0 } }\n\n  thing field\n    geometry.size.width: 200\n    input.type: line\n    input.value: $value\n    input.selection: $range\n    interaction.keyboard.key(\"F2\"): set $range = { start: 1, end: 3 }\n",
    );
    click(&mut engine, 3.0, 1, 5.0, 5.0);
    engine.send(key(4.0, 3, "F2", false));
    tick(&mut engine, 4.5);
    engine.send(text_event(5.0, 5, TextEvent::Insert { text: "X".into() }));
    tick(&mut engine, 5.5);
    assert_eq!(engine.state("screens/app.dsn#app", "value"), Some(text("aXz")));
    engine.send(key(6.0, 7, "ArrowLeft", false));
    engine.send(text_event(7.0, 9, TextEvent::Insert { text: "Y".into() }));
    tick(&mut engine, 7.5);
    assert_eq!(engine.state("screens/app.dsn#app", "value"), Some(text("aYXz")));
}
