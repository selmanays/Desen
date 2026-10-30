//! Touch through the engine (06 §5.8): a contact presses at once and, ended
//! without a claim, releases, taps and clicks; focus moves at the tap, so a
//! tapped text input takes text; a drag pans the scroller the wheel would
//! take and its press is cancelled.

use super::*;

fn app() -> String {
    let rows: String = (0..10)
        .map(|i| {
            format!("\n    thing row-{i}\n      geometry.size.width: 200\n      geometry.size.height: 40\n")
        })
        .collect();
    format!(
        "thing app
  geometry.size: 400
  layout.flow: vertical
  state.local: {{ $on = false, $taps = 0, $name = \"\", $cancelled = false, $pinches = 0 }}
  interaction.gesture.pinch(start): set $pinches = $pinches + 1
  interaction.gesture.pinch(change): set $pinches = $pinches + 1
  interaction.gesture.pinch(end): set $pinches = $pinches + 1

  thing button
    geometry.size.width: 200
    geometry.size.height: 40
    accessibility.role: button
    interaction.focus.focusable: true
    interaction.pointer.click: set $on = not $on
    interaction.gesture.tap: set $taps = $taps + 1

  thing field
    geometry.size.width: 200
    geometry.size.height: 40
    input.type: line
    input.value: $name
    accessibility.label: \"Name\"

  thing list
    geometry.size.width: 200
    geometry.size.height: 100
    layout.flow: vertical
    scroll.scrollable: true
    interaction.pointer.release: set $cancelled = event.cancelled
{rows}"
    )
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

fn inside(engine: &Engine, path: &str) -> (ThingId, f32, f32) {
    let thing = engine.find(&format!("screens/app.dsn#app/{path}")).expect("the thing");
    let b = engine.bounds(thing).expect("laid out");
    (thing, (b.x + 10.0) as f32, (b.y + 10.0) as f32)
}

#[test]
fn a_touch_tap_clicks_taps_and_focuses_at_the_tap() {
    let mut engine = running_app(&app());
    let (button, x, y) = inside(&engine, "button");
    engine.send(touch(3.0, 1, 7, PointerPhase::Down, x, y));
    tick(&mut engine, 3.05);
    assert_ne!(engine.focused(), Some(button), "touch moves focus at the tap, not the press");
    engine.send(touch(3.1, 2, 7, PointerPhase::Up, x, y));
    tick(&mut engine, 3.5);
    assert_eq!(engine.state("screens/app.dsn#app", "on"), Some(Value::Boolean(true)));
    assert_eq!(engine.state("screens/app.dsn#app", "taps"), Some(Value::Number(1.0)));
    assert_eq!(engine.focused(), Some(button));
}

#[test]
fn a_tapped_text_input_takes_text() {
    let mut engine = running_app(&app());
    let (field, x, y) = inside(&engine, "field");
    engine.send(touch(3.0, 1, 7, PointerPhase::Down, x, y));
    engine.send(touch(3.1, 2, 7, PointerPhase::Up, x, y));
    tick(&mut engine, 3.5);
    assert_eq!(engine.focused(), Some(field));
    engine.send(text_event(4.0, 3, TextEvent::Insert { text: "hi".into() }));
    tick(&mut engine, 4.5);
    assert_eq!(engine.state("screens/app.dsn#app", "name"), Some(Value::Text("hi".into())));
}

#[test]
fn a_touch_drag_pans_the_list_and_cancels_its_press() {
    let mut engine = running_app(&app());
    let (_, x, top) = inside(&engine, "list");
    let row = engine.find("screens/app.dsn#app/list/row-0").expect("a row");
    let before = engine.bounds(row).expect("laid out").y;
    engine.send(touch(3.0, 1, 7, PointerPhase::Down, x, top + 70.0));
    engine.send(touch(3.05, 2, 7, PointerPhase::Move, x, top + 40.0));
    engine.send(touch(3.1, 3, 7, PointerPhase::Move, x, top + 10.0));
    engine.send(touch(3.15, 4, 7, PointerPhase::Up, x, top + 10.0));
    // Observe the actual release; later frames include the native fling.
    tick(&mut engine, 3.15);
    let after = engine.bounds(row).expect("laid out").y;
    assert!((before - after - 60.0).abs() < 0.5, "the list scrolled with the finger: {before} -> {after}");
    assert_eq!(engine.state("screens/app.dsn#app", "cancelled"), Some(Value::Boolean(true)));
    assert_eq!(
        engine.state("screens/app.dsn#app", "taps"),
        Some(Value::Number(0.0)),
        "a pan neither taps nor clicks"
    );
}

#[test]
fn two_touch_contacts_pinch_past_the_touch_slop_and_cancel_the_press() {
    let mut engine = running_app(&app());
    let (_, x, y) = inside(&engine, "button");
    engine.send(touch(3.0, 1, 7, PointerPhase::Down, x, y));
    engine.send(touch(3.01, 2, 8, PointerPhase::Down, x + 40.0, y));
    engine.send(touch(3.02, 3, 8, PointerPhase::Move, x + 44.0, y));
    tick(&mut engine, 3.05);
    assert_eq!(
        engine.state("screens/app.dsn#app", "pinches"),
        Some(Value::Number(0.0)),
        "within the touch SLOP"
    );
    // Each move in its own frame: moves between ticks coalesce.
    engine.send(touch(3.1, 4, 8, PointerPhase::Move, x + 80.0, y));
    tick(&mut engine, 3.12);
    engine.send(touch(3.15, 5, 8, PointerPhase::Move, x + 120.0, y));
    tick(&mut engine, 3.17);
    engine.send(touch(3.2, 6, 8, PointerPhase::Up, x + 120.0, y));
    engine.send(touch(3.25, 7, 7, PointerPhase::Up, x, y));
    tick(&mut engine, 3.5);
    assert_eq!(
        engine.state("screens/app.dsn#app", "pinches"),
        Some(Value::Number(3.0)),
        "start, change, end"
    );
    assert_eq!(
        engine.state("screens/app.dsn#app", "on"),
        Some(Value::Boolean(false)),
        "the first press was cancelled"
    );
    assert_eq!(engine.state("screens/app.dsn#app", "taps"), Some(Value::Number(0.0)));
}

fn tap(engine: &mut Engine, id: u64, path: &str) -> TickOutput {
    let (_, x, y) = inside(engine, path);
    let t = id as f64 + 3.0;
    engine.send(touch(t, id, 7, PointerPhase::Down, x, y));
    engine.send(touch(t + 0.1, id + 1, 7, PointerPhase::Up, x, y));
    tick(engine, t + 0.5)
}

fn text_activation(out: &TickOutput, id: u64) -> bool {
    out.inputs.iter().find(|result| result.id == id).expect("input result").text_input
}

#[test]
fn text_activation_receipts_require_a_real_text_press_or_tap() {
    let mut engine = running_app(&app());
    let first = tap(&mut engine, 1, "field");
    assert!(!text_activation(&first, 1), "a touch press has not activated text");
    assert!(text_activation(&first, 2), "the completed tap owns the live text session");
    let again = tap(&mut engine, 3, "field");
    assert!(text_activation(&again, 4), "an unchanged session can be activated again");
    assert!(!again.requests.iter().any(|request| matches!(request, Request::TextInput(_))));
    let (_, x, y) = inside(&engine, "field");
    engine.send(press(8.0, 5, PointerPhase::Down, x, y));
    assert!(text_activation(&tick(&mut engine, 8.5), 5), "a mouse press activates immediately");

    for prevent in ["interaction.pointer.press", "interaction.gesture.tap"] {
        let source =
            app().replace("    input.type: line", &format!("    {prevent}: prevent\n    input.type: line"));
        let mut prevented = running_app(&source);
        let out = tap(&mut prevented, 10, "field");
        assert!(!text_activation(&out, 11), "{prevent} prevents the built-in activation");
    }
    let out = tap(&mut engine, 12, "button");
    assert!(!text_activation(&out, 13), "a non-text tap does not activate the previous input");
}

#[test]
fn text_activation_receipts_do_not_survive_claim_cancel_or_multiple_contacts() {
    let mut engine = running_app(&app());
    assert!(text_activation(&tap(&mut engine, 1, "field"), 2));
    let (_, x, y) = inside(&engine, "list");
    engine.send(touch(7.0, 3, 7, PointerPhase::Down, x, y + 70.0));
    engine.send(touch(7.1, 4, 7, PointerPhase::Move, x, y + 10.0));
    engine.send(touch(7.2, 5, 7, PointerPhase::Up, x, y + 10.0));
    let out = tick(&mut engine, 7.5);
    assert!(out.inputs.iter().all(|result| !result.text_input), "a pan does not activate text");
    let (_, x, y) = inside(&engine, "field");
    engine.send(touch(8.0, 6, 7, PointerPhase::Down, x, y));
    engine.send(touch(8.1, 7, 7, PointerPhase::Cancel, x, y));
    assert!(tick(&mut engine, 8.5).inputs.iter().all(|result| !result.text_input));
    engine.send(touch(9.0, 8, 7, PointerPhase::Down, x, y));
    engine.send(touch(9.1, 9, 8, PointerPhase::Down, x + 20.0, y));
    engine.send(touch(9.2, 10, 8, PointerPhase::Up, x + 20.0, y));
    engine.send(touch(9.3, 11, 7, PointerPhase::Up, x, y));
    assert!(tick(&mut engine, 9.5).inputs.iter().all(|result| !result.text_input));
}

#[test]
fn text_activation_receipts_use_the_final_editable_focus_without_an_intervening_move() {
    let mut engine = running_app(&app());
    assert!(text_activation(&tap(&mut engine, 1, "field"), 2));
    for (id, path) in [(3, "field"), (5, "button"), (7, "field")] {
        let (_, x, y) = inside(&engine, path);
        engine.send(touch(10.0 + id as f64, id, 7, PointerPhase::Down, x, y));
        engine.send(touch(10.1 + id as f64, id + 1, 7, PointerPhase::Up, x, y));
    }
    let out = tick(&mut engine, 20.0);
    assert!(!text_activation(&out, 4), "returning to the same input does not revive an earlier tap");
    assert!(text_activation(&out, 8));
    for property in [
        "input.readonly: $on",
        "input.editable: not $on",
        "manipulation.editable: not $on",
        "existence.mounted: not $on",
        "existence.enabled: not $on",
        "existence.visible: not $on",
    ] {
        let source = app().replace(
            "    input.type: line",
            &format!("    {property}\n    interaction.pointer.click: set $on = true\n    input.type: line"),
        );
        let mut changed = running_app(&source);
        let out = tap(&mut changed, 1, "field");
        assert!(!text_activation(&out, 2), "the final frame rejects {property}");
    }
    let source = app().replace("$pinches = 0", "$pinches = 0, $locked = false")
        .replace("  interaction.gesture.pinch(start)", "  interaction.gesture.tap: set $on = true\n  lifecycle.layout: if $on then set $locked = true\n  interaction.gesture.pinch(start)")
        .replace("    input.type: line", "    input.readonly: $locked\n    input.type: line");
    let mut completed = running_app(&source);
    let out = tap(&mut completed, 1, "field");
    assert_eq!(completed.state("screens/app.dsn#app", "locked"), Some(Value::Boolean(true)));
    assert!(!text_activation(&out, 2), "layout completion cannot leave an editable activation receipt");
    let source = app().replace(
        "  interaction.gesture.pinch(start)",
        "  interaction.keyboard.key(\"F1\"): set $on = true\n  interaction.keyboard.key(\"F2\"): set $on = false\n  interaction.gesture.pinch(start)",
    ).replace("    input.type: line", "    input.readonly: $on\n    input.type: line");
    let mut reopened = running_app(&source);
    let (_, rx, ry) = inside(&reopened, "field");
    reopened.send(touch(3.0, 1, 7, PointerPhase::Down, rx, ry));
    reopened.send(touch(3.1, 2, 7, PointerPhase::Up, rx, ry));
    reopened.send(key(3.2, 3, "F1", false));
    reopened.send(key(3.3, 4, "F2", false));
    assert!(
        !text_activation(&tick(&mut reopened, 3.5), 2),
        "stopping and resuming editing does not revive the tap"
    );
    let (_, x, y) = inside(&engine, "field");
    engine.send(touch(21.0, 9, 7, PointerPhase::Down, x, y));
    engine.send(touch(21.1, 10, 7, PointerPhase::Up, x, y));
    engine.send(Message {
        t: 21.2,
        body: MessageBody::Environment(EnvironmentUpdate {
            window_focused: Some(false),
            ..EnvironmentUpdate::default()
        }),
    });
    assert!(!text_activation(&tick(&mut engine, 21.5), 10), "window blur invalidates activation");
}

fn focus_action_app(event: &str) -> String {
    let action =
        if event == "interaction.pointer.release" { "focus @field" } else { "[prevent, focus @field]" };
    app().replace(
        "  interaction.gesture.pinch(start)",
        &format!("  {event}: {action}\n  interaction.gesture.pinch(start)"),
    )
}

#[test]
fn text_activation_receipts_follow_successful_authored_focus_actions() {
    for event in [
        "interaction.pointer.press",
        "interaction.pointer.release",
        "interaction.gesture.tap",
        "interaction.pointer.click",
    ] {
        for separate_press_frame in [false, true] {
            let mut engine = running_app(&focus_action_app(event));
            let (field, _, _) = inside(&engine, "field");
            let (_, x, y) = inside(&engine, "button");
            engine.send(touch(3.0, 1, 7, PointerPhase::Down, x, y));
            if separate_press_frame {
                let down = tick(&mut engine, 3.05);
                assert!(!text_activation(&down, 1), "touch press waits for its actual release");
            }
            engine.send(touch(3.1, 2, 7, PointerPhase::Up, x, y));
            let out = tick(&mut engine, 3.5);
            assert_eq!(engine.focused(), Some(field), "the authored action ran: {event}");
            assert!(
                text_activation(&out, 2),
                "resolved {event}, separate press frame={separate_press_frame}"
            );
        }
    }
    let mut batched = running_app(&focus_action_app("interaction.pointer.press"));
    let (_, x, y) = inside(&batched, "button");
    for count in 0..32 {
        let id = 100 + count * 2;
        batched.send(touch(id as f64, id, 7, PointerPhase::Down, x, y));
        batched.send(touch(id as f64 + 0.1, id + 1, 7, PointerPhase::Up, x, y));
    }
    let out = tick(&mut batched, 200.0);
    assert_eq!(out.inputs.len(), 64);
    for result in out.inputs {
        assert_eq!(
            result.text_input,
            result.id % 2 == 1,
            "batched input {} keeps its own contact",
            result.id
        );
    }
}

#[test]
fn text_activation_receipts_discard_cancelled_authored_press_focus() {
    let source = focus_action_app("interaction.pointer.press");
    let mut control = running_app(&source);
    assert!(text_activation(&tap(&mut control, 1, "button"), 2));
    let mut ignored = running_app(&source);
    let (_, x, y) = inside(&ignored, "button");
    ignored.send(touch(3.0, 1, 7, PointerPhase::Down, x, y));
    tick(&mut ignored, 3.05);
    ignored.send(touch(3.1, 2, 99, PointerPhase::Cancel, x, y));
    ignored.send(touch(3.2, 3, 99, PointerPhase::Up, x, y));
    ignored.send(touch(3.3, 4, 7, PointerPhase::Up, x, y));
    assert!(text_activation(&tick(&mut ignored, 3.5), 4), "ignored contacts do not cancel the real press");
    let mut blurred = running_app(&focus_action_app("interaction.gesture.tap"));
    let (_, x, y) = inside(&blurred, "button");
    blurred.send(touch(3.0, 1, 7, PointerPhase::Down, x, y));
    blurred.send(touch(3.1, 2, 7, PointerPhase::Up, x, y));
    blurred.send(Message {
        t: 3.2,
        body: MessageBody::Environment(EnvironmentUpdate {
            window_focused: Some(false),
            ..EnvironmentUpdate::default()
        }),
    });
    assert!(
        !text_activation(&tick(&mut blurred, 3.5), 2),
        "deferred focus after blur cannot revive activation"
    );
    for separate_press_frame in [false, true] {
        for second_contact in [false, true] {
            let mut engine = running_app(&source);
            let (_, x, y) = inside(&engine, "button");
            engine.send(touch(3.0, 1, 7, PointerPhase::Down, x, y));
            if separate_press_frame {
                tick(&mut engine, 3.05);
            }
            if second_contact {
                engine.send(touch(3.1, 2, 8, PointerPhase::Down, x + 20.0, y));
                engine.send(touch(3.2, 3, 8, PointerPhase::Up, x + 20.0, y));
                engine.send(touch(3.3, 4, 7, PointerPhase::Up, x, y));
            } else {
                engine.send(touch(3.1, 2, 7, PointerPhase::Cancel, x, y));
            }
            let out = tick(&mut engine, 3.5);
            assert!(out.inputs.iter().all(|result| !result.text_input));
        }
    }
}

const MULTI_TAP_VALUE: &str = "alpha beta\ngamma 🙂 delta";

fn multi_tap_app(readonly: bool, prevent_third: bool) -> String {
    let prevent =
        if prevent_third { "    interaction.gesture.tap: if event.count >= 3 then prevent\n" } else { "" };
    format!(
        "thing app
  geometry.size: 400
  layout.flow: free
  state.local: {{ $value: text = \"alpha beta\\ngamma 🙂 delta\" }}

  thing field
    geometry.position.x: 20
    geometry.position.y: 20
    geometry.size.width: 320
    geometry.size.height: 160
    layout.distribution.padding: 8
    content.text.font: mono
    content.text.size: 18
    input.type: multiline
    input.value: $value
    input.readonly: {readonly}
{prevent}"
    )
}

fn tap_point(engine: &mut Engine, t: f64, id: u64, point: Point, kind: PointerType) -> TickOutput {
    contact_tap_point(engine, t, id, 7, point, kind)
}

fn contact_tap_point(
    engine: &mut Engine,
    t: f64,
    id: u64,
    contact: u64,
    point: Point,
    kind: PointerType,
) -> TickOutput {
    for (offset, phase) in [(0, PointerPhase::Down), (1, PointerPhase::Up)] {
        let mut message = touch(t + offset as f64 * 0.1, id + offset, contact, phase, point.x, point.y);
        if let MessageBody::Input(Input { kind: InputKind::Pointer(pointer), .. }) = &mut message.body {
            pointer.pointer_type = kind;
        }
        engine.send(message);
    }
    let out = tick(engine, t + 0.5);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    out
}

fn tap_session(out: &TickOutput) -> Option<desen_frame::TextInputSession> {
    out.requests.iter().rev().find_map(|request| match request {
        Request::TextInput(session) => {
            assert_ne!(session.phase, desen_frame::TextInputPhase::Close);
            Some(session.clone())
        }
        _ => None,
    })
}

fn word_tap_point(engine: &mut Engine) -> (Point, desen_frame::TextInputSession) {
    let (_, x, y) = inside(engine, "field");
    tap_point(engine, 10.0, 1, Point { x, y }, PointerType::Touch);
    engine.send(text_event(
        11.0,
        3,
        TextEvent::Select { range: desen_frame::TextRange { start: 7, end: 7 } },
    ));
    let session = tap_session(&tick(engine, 11.5)).expect("the actual caret inside beta");
    let caret = session.caret;
    (Point { x: caret.x + caret.width / 2.0, y: caret.y + caret.height / 2.0 }, session)
}

#[test]
fn touch_multi_taps_select_a_word_then_all_text_and_keep_pointer_defaults() {
    use desen_frame::TextRange;
    let all = TextRange { start: 0, end: MULTI_TAP_VALUE.chars().count() as u32 };
    for (readonly, prevent_third) in [(false, false), (true, false), (false, true)] {
        let mut engine = running_app(&multi_tap_app(readonly, prevent_third));
        let field = engine.find("screens/app.dsn#app/field").unwrap();
        let (point, mut session) = word_tap_point(&mut engine);
        for count in 1..=3 {
            let id = 10 + (count - 1) * 2;
            let out = tap_point(&mut engine, 900.0 + count as f64 * 100.0, id, point, PointerType::Touch);
            if let Some(next) = tap_session(&out) {
                session = next;
            }
            let prevented = count == 3 && prevent_third;
            assert!(!text_activation(&out, id), "a touch press still waits for release");
            assert_eq!(text_activation(&out, id + 1), !readonly && !prevented);
            assert_eq!(engine.focused(), Some(field));
            let expected = match count {
                1 => TextRange { start: 7, end: 7 },
                2 => TextRange { start: 6, end: 10 },
                _ if prevent_third => TextRange { start: 6, end: 10 },
                _ => all,
            };
            assert_eq!(
                session.selection, expected,
                "count={count}, readonly={readonly}, prevent={prevent_third}"
            );
        }
        if !prevent_third {
            // A later independent tap lands on the whole selected value: it
            // keeps the range and asks for its callout (06 §5.8 item 2). The
            // next two taps form a fresh word/all sequence instead of
            // continuing count 4.
            for (t, id, expected, callout) in [
                (1801.0, 16, all, true),
                (1901.0, 18, TextRange { start: 6, end: 10 }, false),
                (2001.0, 20, all, false),
            ] {
                let out = tap_point(&mut engine, t, id, point, PointerType::Touch);
                if let Some(next) = tap_session(&out) {
                    session = next;
                }
                assert_eq!(session.selection, expected, "t={t}, readonly={readonly}");
                assert_eq!(text_activation(&out, id + 1), !readonly);
                if callout {
                    assert!(
                        out.requests.iter().any(|r| matches!(
                            r,
                            Request::EditMenu { kind: desen_frame::EditMenuKind::Callout, .. }
                        )),
                        "the independent tap asks for the callout: {:?}",
                        out.requests
                    );
                }
            }
        }
        engine.send(text_event(2101.0, 22, TextEvent::Insert { text: "X".into() }));
        tick(&mut engine, 2101.5);
        let expected = if readonly {
            MULTI_TAP_VALUE
        } else if prevent_third {
            "alpha X\ngamma 🙂 delta"
        } else {
            "X"
        };
        assert_eq!(engine.state("screens/app.dsn#app", "value"), Some(text(expected)));
    }

    // The touch policy does not turn a mouse or pen's paragraph
    // selection into a whole-value selection in a multiline input.
    for kind in [PointerType::Mouse, PointerType::Pen] {
        let mut engine = running_app(&multi_tap_app(false, false));
        let (point, _) = word_tap_point(&mut engine);
        let mut out = None;
        for count in 1..=3 {
            out = Some(tap_point(&mut engine, 900.0 + count as f64 * 100.0, 10 + count * 2, point, kind));
        }
        assert_eq!(tap_session(out.as_ref().unwrap()).unwrap().selection, TextRange { start: 0, end: 10 });
        engine.send(text_event(1301.0, 22, TextEvent::Insert { text: "X".into() }));
        tick(&mut engine, 1301.5);
        assert_eq!(engine.state("screens/app.dsn#app", "value"), Some(text("X\ngamma 🙂 delta")));
    }
}

#[test]
fn a_third_touch_tap_finishes_composition_before_selecting_the_whole_value() {
    let mut engine = running_app(&multi_tap_app(false, false));
    let (point, _) = word_tap_point(&mut engine);
    tap_point(&mut engine, 1000.0, 10, point, PointerType::Touch);
    let second = tap_point(&mut engine, 1100.0, 12, point, PointerType::Touch);
    assert_eq!(tap_session(&second).unwrap().selection, desen_frame::TextRange { start: 6, end: 10 });
    engine.send(text_event(1150.0, 14, TextEvent::Compose { text: "🙂".into(), cursor: 1 }));
    let composing = tap_session(&tick(&mut engine, 1150.5)).unwrap();
    assert!(composing.preedit.is_some());
    assert_eq!(engine.state("screens/app.dsn#app", "value"), Some(text(MULTI_TAP_VALUE)));

    let third = tap_point(&mut engine, 1200.0, 16, point, PointerType::Touch);
    let selected = tap_session(&third).expect("composition and selection share the tap's outcome");
    let committed = "alpha 🙂\ngamma 🙂 delta";
    assert_eq!(engine.state("screens/app.dsn#app", "value"), Some(text(committed)));
    assert_eq!(selected.value, committed);
    assert_eq!(selected.preedit, None);
    assert!(selected.reset, "the core finishes the shell's composition");
    assert_eq!(
        selected.selection,
        desen_frame::TextRange { start: 0, end: committed.chars().count() as u32 }
    );
    assert!(!text_activation(&third, 16));
    assert!(text_activation(&third, 17), "the actual third release owns activation");
    engine.send(text_event(1301.0, 18, TextEvent::Insert { text: "X".into() }));
    tick(&mut engine, 1301.5);
    assert_eq!(engine.state("screens/app.dsn#app", "value"), Some(text("X")));
}

fn counted_multi_tap_app() -> String {
    multi_tap_app(false, false)
        .replace("$value: text", "$count = 0, $holds = 0, $value: text")
        .replace(
            "\n\n  thing field",
            "\n  interaction.gesture.tap: set $count = event.count\n  interaction.pointer.click: set $count = event.count\n  interaction.gesture.long-press: increment $holds\n\n  thing field",
        )
}

fn touch_density(engine: &mut Engine, density: f64) {
    engine.send(Message {
        t: 3.0,
        body: MessageBody::Environment(EnvironmentUpdate {
            density: Some(density),
            shell: Some(desen_frame::ShellKind::Web),
            os: Some(desen_frame::Os::Ios),
            ..EnvironmentUpdate::default()
        }),
    });
    tick(engine, 3.5);
}

#[test]
fn displaced_touch_contacts_keep_word_and_whole_value_taps_at_every_density() {
    use desen_frame::TextRange;
    let all = TextRange { start: 0, end: MULTI_TAP_VALUE.chars().count() as u32 };
    for density in [1.0, 2.0, 3.0] {
        let mut engine = running_app(&counted_multi_tap_app());
        touch_density(&mut engine, density);
        let (point, mut session) = word_tap_point(&mut engine);
        // Every contact has its own browser pointer ID. Each stays still,
        // while successive fingers land 8 and then 12 viewport px apart.
        for (index, offset) in [0.0, 8.0, -4.0].into_iter().enumerate() {
            let id = 10 + index as u64 * 2;
            let out = contact_tap_point(
                &mut engine,
                1000.0 + index as f64 * 100.0,
                id,
                101 + index as u64,
                Point { x: point.x + offset, ..point },
                PointerType::Touch,
            );
            if let Some(next) = tap_session(&out) {
                session = next;
            }
            assert_eq!(
                engine.state("screens/app.dsn#app", "count"),
                Some(n((index + 1) as f64)),
                "successive touch locations keep their count at density {density}"
            );
            let expected = match index {
                0 => TextRange { start: 7, end: 7 },
                1 => TextRange { start: 6, end: 10 },
                _ => all,
            };
            assert_eq!(session.selection, expected, "density={density}, contact={index}");
            assert!(text_activation(&out, id + 1));
        }
        // The distance is still bounded, and a later press still resets
        // even when it returns to exactly the preceding point. Each such tap
        // lands on the whole selected value: it keeps the range and asks for
        // its callout (06 §5.8 item 2).
        for (t, id, contact) in [(1300.0, 16, 104), (1901.0, 18, 105)] {
            let out = contact_tap_point(
                &mut engine,
                t,
                id,
                contact,
                Point { x: point.x + 30.0, ..point },
                PointerType::Touch,
            );
            if let Some(next) = tap_session(&out) {
                session = next;
            }
            assert_eq!(engine.state("screens/app.dsn#app", "count"), Some(n(1.0)));
            assert_eq!(session.selection, all, "density={density}, t={t}");
            assert!(text_activation(&out, id + 1));
            assert!(
                out.requests
                    .iter()
                    .any(|r| matches!(r, Request::EditMenu { kind: desen_frame::EditMenuKind::Callout, .. })),
                "density={density}, t={t}: {:?}",
                out.requests
            );
        }

        // Mouse and pen retain their device-pixel spatial threshold.
        for kind in [PointerType::Mouse, PointerType::Pen] {
            let mut engine = running_app(&counted_multi_tap_app());
            touch_density(&mut engine, density);
            let (point, _) = word_tap_point(&mut engine);
            let first = contact_tap_point(&mut engine, 1000.0, 10, 201, point, kind);
            assert!(text_activation(&first, 10));
            let moved = Point { x: point.x + 8.0, ..point };
            let reset = contact_tap_point(&mut engine, 1100.0, 12, 202, moved, kind);
            assert_eq!(engine.state("screens/app.dsn#app", "count"), Some(n(1.0)));
            let reset = tap_session(&reset).expect("the pointer placed a different caret");
            assert_eq!(reset.selection.start, reset.selection.end);
            let second = contact_tap_point(&mut engine, 1200.0, 14, 203, moved, kind);
            assert_eq!(tap_session(&second).unwrap().selection, TextRange { start: 6, end: 10 });
            let third = contact_tap_point(&mut engine, 1300.0, 16, 204, moved, kind);
            assert_eq!(tap_session(&third).unwrap().selection, TextRange { start: 0, end: 10 });
        }
    }
}

#[test]
fn a_touch_caret_tolerates_finger_drift_before_taps_long_press_and_deliberate_drag() {
    use crate::interaction::pointer::ClaimKind;
    use desen_frame::TextRange;
    for density in [1.0, 2.0, 3.0] {
        let mut engine = running_app(&counted_multi_tap_app());
        touch_density(&mut engine, density);
        let (point, mut session) = word_tap_point(&mut engine);
        for index in 0..3 {
            let t = 1000.0 + index as f64 * 100.0;
            let id = 10 + index * 3;
            let contact = 101 + index;
            engine.send(touch(t, id, contact, PointerPhase::Down, point.x, point.y));
            tick(&mut engine, t + 0.5);
            engine.send(touch(t + 10.0, id + 1, contact, PointerPhase::Move, point.x + 4.0, point.y));
            tick(&mut engine, t + 10.5);
            assert_eq!(engine.input.claim(), None, "4 viewport px remains a tap at density {density}");
            engine.send(touch(t + 20.0, id + 2, contact, PointerPhase::Up, point.x + 4.0, point.y));
            let out = tick(&mut engine, t + 20.5);
            if let Some(next) = tap_session(&out) {
                session = next;
            }
            let expected = match index {
                0 => TextRange { start: 7, end: 7 },
                1 => TextRange { start: 6, end: 10 },
                _ => TextRange { start: 0, end: MULTI_TAP_VALUE.chars().count() as u32 },
            };
            assert_eq!(session.selection, expected, "density={density}, contact={index}");
            assert!(text_activation(&out, id + 2), "the short touch still activates the keyboard");
        }

        engine.send(text_event(2000.0, 30, TextEvent::Select { range: TextRange { start: 7, end: 7 } }));
        tick(&mut engine, 2000.5);
        engine.send(touch(2100.0, 31, 110, PointerPhase::Down, point.x, point.y));
        tick(&mut engine, 2100.5);
        engine.send(touch(2110.0, 32, 110, PointerPhase::Move, point.x + 10.0, point.y));
        tick(&mut engine, 2110.5);
        assert_eq!(engine.input.claim(), None, "the caret drag starts strictly past 10 viewport px");
        engine.send(touch(2120.0, 33, 110, PointerPhase::Move, point.x + 12.0, point.y));
        let moved = tick(&mut engine, 2120.5);
        assert_eq!(engine.input.claim(), Some(ClaimKind::TextSelection));
        let dragged = tap_session(&moved).expect("the deliberate drag moves the actual caret");
        assert_eq!(dragged.selection.start, dragged.selection.end);
        assert!(dragged.selection.start > 7);
        tick(&mut engine, 2700.0);
        assert_eq!(engine.state("screens/app.dsn#app", "holds"), Some(n(0.0)));
        engine.send(touch(2710.0, 34, 110, PointerPhase::Up, point.x + 12.0, point.y));
        assert!(!text_activation(&tick(&mut engine, 2710.5), 34), "a drag release is not a tap");

        engine.send(text_event(2800.0, 35, TextEvent::Select { range: TextRange { start: 7, end: 7 } }));
        tick(&mut engine, 2800.5);
        engine.send(touch(3000.0, 36, 111, PointerPhase::Down, point.x, point.y));
        tick(&mut engine, 3000.5);
        engine.send(touch(3010.0, 37, 111, PointerPhase::Move, point.x + 4.0, point.y));
        tick(&mut engine, 3010.5);
        assert_eq!(engine.input.claim(), None);
        let held = tick(&mut engine, 3500.5);
        assert_eq!(engine.state("screens/app.dsn#app", "holds"), Some(n(1.0)));
        assert_eq!(tap_session(&held).unwrap().selection, TextRange { start: 6, end: 10 });
        engine.send(touch(3510.0, 38, 111, PointerPhase::Up, point.x + 4.0, point.y));
        assert!(!text_activation(&tick(&mut engine, 3510.5), 38));
    }

    // A touch pan that is not a pending caret retains its device-pixel
    // threshold: 4 viewport px at density 3 already claims the scroller.
    let mut engine = running_app(&app());
    touch_density(&mut engine, 3.0);
    let (_, x, y) = inside(&engine, "list");
    engine.send(touch(1000.0, 10, 120, PointerPhase::Down, x, y + 70.0));
    tick(&mut engine, 1000.5);
    engine.send(touch(1010.0, 11, 120, PointerPhase::Move, x, y + 66.0));
    tick(&mut engine, 1010.5);
    assert_eq!(engine.input.claim(), Some(ClaimKind::ScrollPan));
    engine.send(touch(1020.0, 12, 120, PointerPhase::Up, x, y + 66.0));
    tick(&mut engine, 1020.5);
    assert_eq!(engine.state("screens/app.dsn#app", "taps"), Some(n(0.0)));
}
