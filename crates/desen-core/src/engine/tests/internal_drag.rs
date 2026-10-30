//! Public Engine/Frame controls for one native drag/reorder owner.
use super::*;
use desen_frame::PointerButton;
const APP: &str = "screens/app.dsn#app";
const CARD: &str = "screens/app.dsn#app/card";

fn dnd_pointer(
    engine: &mut Engine,
    t: f64,
    id: u64,
    phase: PointerPhase,
    x: f32,
    y: f32,
    touch: bool,
) -> TickOutput {
    engine.send(Message {
        t,
        body: MessageBody::Input(Input {
            id,
            kind: InputKind::Pointer(PointerInput {
                kind: phase,
                pointer: 1,
                pointer_type: if touch { PointerType::Touch } else { PointerType::Mouse },
                button: Some(PointerButton::Primary),
                buttons: if phase == PointerPhase::Up || phase == PointerPhase::Cancel {
                    Vec::new()
                } else {
                    vec![PointerButton::Primary]
                },
                position: Point { x, y },
                pressure: 0.5,
                modifiers: Modifiers::default(),
            }),
        }),
    });
    let out = tick(engine, t + 0.5);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    out
}
fn payload_source(preview: &str) -> String {
    format!(
        r#"thing app
  geometry.size.width: 320
  geometry.size.height: 200
  layout.flow: horizontal
  state.local: {{ $events: list<text> = [], $value: any, $accepted = false, $clicks = 0, $lock = false, $show = true }}
  state.derived: {{ $over = @target.manipulation.drag-over }}
  interaction.keyboard.key("l"): set $lock = true
  interaction.keyboard.key("h"): set $show = false

  thing card
    existence.mounted: $show
    geometry.size: 50
    appearance.fill.color: #0000FF
    interaction.focus.focusable: true
    accessibility.label: "Card"
    state.local: {{ $uid: text = uid() }}
    state.derived: {{ $dragging = self.manipulation.dragging }}
    manipulation.draggable.effect: copy
    manipulation.draggable.preview: {preview}
    manipulation.payload: "Card value"
    manipulation.draggable.start: set $events = concat($events, ["start"])
    manipulation.draggable.end: [set $events = concat($events, ["end"]), set $accepted = event.dropped]
    interaction.pointer.click: increment $clicks

  thing target
    geometry.size.width: 200
    geometry.size.height: 100
    accessibility.label: "Receiver"
    manipulation.editable: not $lock
    manipulation.droppable.accepts: [payload]
    manipulation.droppable.drop: [set $events = concat($events, ["drop"]), set $value = event.payload]
"#
    )
}
fn texts(values: &[&str]) -> Value {
    Value::list(values.iter().map(|value| text(value)).collect())
}
fn frame_ids(layer: &desen_frame::Layer, ids: &mut Vec<u64>) {
    ids.push(layer.id);
    if let Some(mask) = &layer.mask {
        frame_ids(mask, ids);
    }
    for part in &layer.parts {
        ids.push(part.id);
        if let PartKind::Layer(child) = &part.kind {
            frame_ids(child, ids);
        }
    }
}
fn blue_parts(layer: &desen_frame::Layer, opacity: f32, out: &mut Vec<(u64, f32)>) {
    let opacity = opacity * layer.opacity;
    for part in &layer.parts {
        match &part.kind {
            PartKind::Rect(rect)
                if rect.fill == Some(desen_frame::Paint::Solid(Rgba8::new(0, 0, 255, 255))) =>
            {
                out.push((part.id, opacity))
            }
            PartKind::Layer(child) => blue_parts(child, opacity, out),
            _ => {}
        }
    }
}
#[test]
fn internal_payload_drag_repaints_one_real_preview_and_drops_before_end() {
    let mut engine = running_app(&payload_source("snapshot"));
    let id = engine.find(CARD);
    let uid = engine.state(CARD, "uid");
    dnd_pointer(&mut engine, 10.0, 1, PointerPhase::Down, 20.0, 20.0, false);
    let active = dnd_pointer(&mut engine, 12.0, 2, PointerPhase::Move, 120.0, 20.0, false);
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start"])));
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(true)));
    assert_eq!(engine.state(APP, "over"), Some(Value::Boolean(true)));
    let frame = active.frame.as_ref().expect("actual preview Frame");
    let mut blue = Vec::new();
    blue_parts(&frame.root, 1.0, &mut blue);
    assert_eq!(blue.len(), 2, "source and one native preview");
    assert!(blue.iter().any(|(_, opacity)| *opacity == 0.6_f32), "DRAG_PREVIEW_OPACITY: {blue:?}");
    let mut ids = Vec::new();
    frame_ids(&frame.root, &mut ids);
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), count, "distinct real render-use IDs");
    dnd_pointer(&mut engine, 14.0, 3, PointerPhase::Up, 120.0, 20.0, false);
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start", "drop", "end"])));
    assert_eq!(engine.state(APP, "value"), Some(text("Card value")));
    assert_eq!(engine.state(APP, "accepted"), Some(Value::Boolean(true)));
    assert_eq!(engine.state(APP, "over"), Some(Value::Boolean(false)));
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(false)));
    assert_eq!(engine.state(APP, "clicks"), Some(n(0.0)));
    assert_eq!(engine.find(CARD), id);
    assert_eq!(engine.state(CARD, "uid"), uid);
}
#[test]
fn internal_hidden_preview_and_live_target_lock_clear_real_feedback() {
    let mut engine = running_app(&payload_source("hidden"));
    dnd_pointer(&mut engine, 10.0, 1, PointerPhase::Down, 20.0, 20.0, false);
    let active = dnd_pointer(&mut engine, 12.0, 2, PointerPhase::Move, 120.0, 20.0, false);
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start"])));
    if let Some(frame) = active.frame {
        let mut blue = Vec::new();
        blue_parts(&frame.root, 1.0, &mut blue);
        assert_eq!(blue.len(), 1, "hidden adds no preview");
    }
    engine.send(key(13.0, 4, "l", false));
    let out = tick(&mut engine, 13.5);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(engine.state(APP, "over"), Some(Value::Boolean(false)));
    dnd_pointer(&mut engine, 14.0, 3, PointerPhase::Up, 120.0, 20.0, false);
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start", "end"])));
    assert_eq!(engine.state(APP, "accepted"), Some(Value::Boolean(false)));
}
fn reorder_source(flow: &str) -> String {
    format!(
        r#"thing app
  geometry.size.width: 300
  geometry.size.height: 220
  state.local: {{ $from = -1, $to = -1, $count = 0 }}

  thing list
    geometry.size.width: 120
    geometry.size.height: 160
    layout.flow: {flow}
    accessibility.label: "Cards"
    manipulation.reorderable.scope: within
    manipulation.reorderable.reorder: [set $from = event.from, set $to = event.to, increment $count]

    thing a
      geometry.size.width: 50
      geometry.size.height: 20
      appearance.fill.color: #0000FF
      identity.id: "a"
      accessibility.label: "A"
      interaction.focus.focusable: true
      state.local: {{ $uid: text = uid() }}
      manipulation.payload: "A"

    thing b
      geometry.size.width: 50
      geometry.size.height: 40
      identity.id: "b"
      accessibility.label: "B"

    thing c
      geometry.size.width: 50
      geometry.size.height: 20
      identity.id: "c"
      accessibility.label: "C"

    thing d
      geometry.size.width: 50
      geometry.size.height: 20
      identity.id: "d"
      accessibility.label: "D"
"#
    )
}
fn own_bounds(engine: &Engine, name: &str) -> crate::layout::Rect {
    engine.bounds(engine.find(name).expect("real authored item")).expect("actual native box")
}
#[test]
fn native_reorder_gap_moves_siblings_and_restores_the_same_authored_tree() {
    let mut engine = running_app(&reorder_source("vertical"));
    let item = "screens/app.dsn#app/list/a";
    let id = engine.find(item);
    let uid = engine.state(item, "uid");
    dnd_pointer(&mut engine, 10.0, 1, PointerPhase::Down, 10.0, 10.0, false);
    let active = dnd_pointer(&mut engine, 12.0, 2, PointerPhase::Move, 10.0, 95.0, false);
    assert_eq!(own_bounds(&engine, "screens/app.dsn#app/list/b").y, 0.0, "vacated source closes");
    assert_eq!(own_bounds(&engine, "screens/app.dsn#app/list/c").y, 40.0, "actual sibling projection");
    let mut blue = Vec::new();
    blue_parts(&active.frame.expect("lifted native Frame").root, 1.0, &mut blue);
    assert_eq!(blue.len(), 1, "only lifted presentation paints; gap has no visual node");
    dnd_pointer(&mut engine, 14.0, 3, PointerPhase::Up, 10.0, 95.0, false);
    assert_eq!(engine.state(APP, "from"), Some(n(0.0)));
    assert_eq!(engine.state(APP, "to"), Some(n(3.0)));
    assert_eq!(engine.state(APP, "count"), Some(n(1.0)));
    assert_eq!(
        own_bounds(&engine, "screens/app.dsn#app/list/b").y,
        20.0,
        "only authored data could persist a new order"
    );
    assert_eq!(engine.find(item), id);
    assert_eq!(engine.state(item, "uid"), uid);
}
#[test]
fn native_reorder_wrap_and_grid_use_real_solver_row_bands() {
    for flow in ["wrap", "grid"] {
        let mut source = reorder_source(flow);
        if flow == "grid" {
            source = source.replace(
                "    layout.flow: grid",
                "    layout.flow: grid\n    layout.flow.grid.columns: [60, 60]",
            );
        }
        let mut engine = running_app(&source);
        dnd_pointer(&mut engine, 10.0, 1, PointerPhase::Down, 10.0, 10.0, false);
        dnd_pointer(&mut engine, 12.0, 2, PointerPhase::Move, 110.0, 50.0, false);
        assert_eq!(
            own_bounds(&engine, "screens/app.dsn#app/list/c").y,
            0.0,
            "{flow} uses current native gap placement"
        );
        dnd_pointer(&mut engine, 14.0, 3, PointerPhase::Up, 110.0, 50.0, false);
        assert_eq!(
            engine.state(APP, "to"),
            Some(n(3.0)),
            "{flow}: prior rows then physical within-row centers"
        );
        assert_eq!(engine.state(APP, "count"), Some(n(1.0)));
    }
}
fn across_source(group: &str) -> String {
    format!(
        r#"thing app
  geometry.size.width: 300
  geometry.size.height: 180
  layout.flow: horizontal
  state.local: {{ $from = -1, $to = -1, $count = 0 }}

  thing left
    geometry.size.width: 100
    geometry.size.height: 150
    accessibility.label: "Left"
    manipulation.reorderable.scope: across
    manipulation.reorderable.group: "cards"

    thing a
      geometry.size: 30
      appearance.fill.color: #0000FF
      accessibility.label: "A"
      state.local: {{ $uid: text = uid() }}

    thing b
      geometry.size: 30
      accessibility.label: "B"

  thing right
    geometry.size.width: 100
    geometry.size.height: 150
    accessibility.label: "Right"
    manipulation.reorderable.scope: across
    manipulation.reorderable.group: "{group}"
    manipulation.reorderable.reorder: [set $from = event.from, set $to = event.to, increment $count]

    thing c
      geometry.size: 20
      accessibility.label: "C"
"#
    )
}
#[test]
fn native_across_reorder_uses_only_equal_groups_and_keeps_source_identity() {
    for group in ["cards", "other"] {
        let mut engine = running_app(&across_source(group));
        let item = "screens/app.dsn#app/left/a";
        let id = engine.find(item);
        let uid = engine.state(item, "uid");
        dnd_pointer(&mut engine, 10.0, 1, PointerPhase::Down, 10.0, 10.0, false);
        dnd_pointer(&mut engine, 12.0, 2, PointerPhase::Move, 110.0, 45.0, false);
        assert_eq!(
            own_bounds(&engine, "screens/app.dsn#app/left/b").y,
            0.0,
            "real source gap closes while lifted"
        );
        dnd_pointer(&mut engine, 14.0, 3, PointerPhase::Up, 110.0, 45.0, false);
        assert_eq!(engine.state(APP, "count"), Some(n(if group == "cards" { 1.0 } else { 0.0 })), "{group}");
        if group == "cards" {
            assert_eq!(engine.state(APP, "from"), Some(n(0.0)));
            assert_eq!(engine.state(APP, "to"), Some(n(1.0)));
        }
        assert_eq!(engine.find(item), id);
        assert_eq!(engine.state(item, "uid"), uid);
        assert_eq!(own_bounds(&engine, "screens/app.dsn#app/left/b").y, 30.0);
    }
}
#[test]
fn native_reorder_alt_arrows_follow_physical_rtl_and_do_not_write_source_order() {
    for rtl in [false, true] {
        let source = reorder_source("horizontal").replace(
            "    layout.flow: horizontal",
            &format!(
                "    layout.flow: horizontal\n    layout.direction: {}",
                if rtl { "rtl" } else { "ltr" }
            ),
        );
        let mut engine = running_app(&source);
        let item = "screens/app.dsn#app/list/a";
        let rect = own_bounds(&engine, item);
        dnd_pointer(
            &mut engine,
            10.0,
            1,
            PointerPhase::Down,
            (rect.x + 5.0) as f32,
            (rect.y + 5.0) as f32,
            false,
        );
        dnd_pointer(
            &mut engine,
            11.0,
            2,
            PointerPhase::Up,
            (rect.x + 5.0) as f32,
            (rect.y + 5.0) as f32,
            false,
        );
        let mut input = key(12.0, 3, if rtl { "ArrowLeft" } else { "ArrowRight" }, false);
        let MessageBody::Input(Input { kind: InputKind::Key(key), .. }) = &mut input.body else {
            panic!("key")
        };
        key.modifiers.alt = true;
        engine.send(input);
        let out = tick(&mut engine, 12.5);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert_eq!(engine.state(APP, "from"), Some(n(0.0)));
        assert_eq!(engine.state(APP, "to"), Some(n(1.0)));
        assert_eq!(engine.state(APP, "count"), Some(n(1.0)));
        assert_eq!(
            own_bounds(&engine, item),
            rect,
            "native keyboard reports; authored source order is unchanged"
        );
    }
}
#[test]
fn a_touch_reorder_lifts_before_claim_and_cancel_removes_only_physical_feedback() {
    let mut engine = running_app(&reorder_source("vertical"));
    let item = "screens/app.dsn#app/list/a";
    let uid = engine.state(item, "uid");
    dnd_pointer(&mut engine, 10.0, 1, PointerPhase::Down, 10.0, 10.0, true);
    let due = tick(&mut engine, 511.0);
    assert!(due.diagnostics.is_empty(), "{:?}", due.diagnostics);
    assert_eq!(engine.state(APP, "count"), Some(n(0.0)), "lift alone is not a reorder");
    dnd_pointer(&mut engine, 520.0, 2, PointerPhase::Move, 10.0, 95.0, true);
    assert_eq!(own_bounds(&engine, "screens/app.dsn#app/list/b").y, 0.0);
    dnd_pointer(&mut engine, 530.0, 3, PointerPhase::Cancel, 10.0, 95.0, true);
    assert_eq!(engine.state(APP, "count"), Some(n(0.0)));
    assert_eq!(own_bounds(&engine, "screens/app.dsn#app/list/b").y, 20.0);
    assert_eq!(engine.state(item, "uid"), uid);
}
#[test]
fn internal_drag_autoscroll_uses_the_real_target_ancestor_and_stops_on_release() {
    let source=payload_source("snapshot").replace("  thing target\n    geometry.size.width: 200\n    geometry.size.height: 100", "  thing scroller\n    geometry.size.width: 150\n    geometry.size.height: 80\n    scroll.scrollable: true\n    state.derived: { $offset = self.scroll.offset.y }\n\n    thing target\n      geometry.size.width: 150\n      geometry.size.height: 300")
        .replace("    accessibility.label: \"Receiver\"","      accessibility.label: \"Receiver\"")
        .replace("    manipulation.editable: not $lock","      manipulation.editable: not $lock")
        .replace("    manipulation.droppable.accepts: [payload]","      manipulation.droppable.accepts: [payload]")
        .replace("    manipulation.droppable.drop: [set $events = concat($events, [\"drop\"]), set $value = event.payload]","      manipulation.droppable.drop: [set $events = concat($events, [\"drop\"]), set $value = event.payload]")
        .replace("  state.derived: { $over = @target.manipulation.drag-over }\n", "");
    let mut engine = running_app(&source);
    dnd_pointer(&mut engine, 10.0, 1, PointerPhase::Down, 20.0, 20.0, false);
    dnd_pointer(&mut engine, 12.0, 2, PointerPhase::Move, 75.0, 75.0, false);
    let out = tick(&mut engine, 40.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let offset = engine.state("screens/app.dsn#app/scroller", "offset").expect("actual offset");
    assert!(matches!(offset,Value::Number(value)if value>0.0), "target ancestor scrolls: {offset:?}");
    dnd_pointer(&mut engine, 42.0, 3, PointerPhase::Up, 75.0, 75.0, false);
    let before = engine.state("screens/app.dsn#app/scroller", "offset");
    let quiet = tick(&mut engine, 100.0);
    assert!(quiet.diagnostics.is_empty(), "{:?}", quiet.diagnostics);
    assert_eq!(
        engine.state("screens/app.dsn#app/scroller", "offset"),
        before,
        "no retained autoscroll after release"
    );
}
