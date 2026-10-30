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

#[test]
fn native_payload_drag_prepares_one_offer_and_local_drop_retires_its_transport() {
    let source = payload_source("hidden")
        .replace("$show = true", "$show = true, $changed = false")
        .replace(
            "manipulation.draggable.effect: copy",
            "manipulation.draggable.effect: $changed ? move : copy",
        )
        .replace(
            "manipulation.draggable.start: set $events = concat($events, [\"start\"])",
            "manipulation.draggable.start: [set $changed = true, set $events = concat($events, [\"start\"])]",
        );
    let mut engine = running_app(&source);
    engine.send(Message {
        t: 2.5,
        body: MessageBody::Environment(desen_frame::EnvironmentUpdate {
            shell: Some(desen_frame::ShellKind::Native),
            ..Default::default()
        }),
    });
    dnd_pointer(&mut engine, 10.0, 1, PointerPhase::Down, 20.0, 20.0, false);
    let active = dnd_pointer(&mut engine, 12.0, 2, PointerPhase::Move, 120.0, 20.0, false);
    let offers: Vec<_> = active
        .requests
        .iter()
        .filter(|request| !matches!(request, desen_frame::Request::Cursor { .. }))
        .collect();
    assert_eq!(offers.len(), 1, "the actual transferable payload prepares one native request: {offers:?}");
    assert_eq!(
        engine.state(APP, "changed"),
        Some(Value::Boolean(true)),
        "the actual start handler changed the authored effect"
    );
    let cursor = active.requests.iter().find_map(|request| match request {
        desen_frame::Request::Cursor { kind, .. } => Some(*kind),
        _ => None,
    });
    assert_eq!(
        cursor,
        Some(desen_frame::Cursor::Copy),
        "the running local gesture retains its captured effect"
    );
    let offer = match offers[0] {
        desen_frame::Request::DragOffer(offer) => offer,
        other => panic!("expected actual native drag offer, got {other:?}"),
    };
    assert_eq!(
        offer.effect,
        desen_frame::DragEffect::Copy,
        "native continuation must retain the same effect as the local gesture even after its start handler changes the leaf"
    );
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start"])));
    let ended = dnd_pointer(&mut engine, 14.0, 3, PointerPhase::Up, 120.0, 20.0, false);
    let cancelled: Vec<_> = ended
        .requests
        .iter()
        .filter(|request| matches!(request, desen_frame::Request::RequestCancel { .. }))
        .collect();
    assert_eq!(cancelled.len(), 1, "unused platform offer retires at actual local drop");
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start", "drop", "end"])));
    assert_eq!(engine.state(APP, "accepted"), Some(Value::Boolean(true)));

    // A retired native offer cannot acquire the next real gesture.
    let mut retired = offers[0].clone();
    let retired = *crate::runtime::forwarded_system::system_id(&mut retired).expect("actual native id");
    native_drag_reply(
        &mut engine,
        15.0,
        retired,
        desen_frame::DataPart::Update { value: desen_frame::ReplyValue::Bool(true) },
    );
    let before = engine.find(CARD);
    dnd_pointer(&mut engine, 20.0, 4, PointerPhase::Down, 20.0, 20.0, false);
    let active = dnd_pointer(&mut engine, 22.0, 5, PointerPhase::Move, 120.0, 20.0, false);
    let ids: Vec<_> = active
        .requests
        .into_iter()
        .filter_map(|mut request| crate::runtime::forwarded_system::system_id(&mut request).copied())
        .collect();
    assert_eq!(ids.len(), 1);
    assert!(ids[0] > retired, "the same ledger never reuses a retired offer id");
    native_drag_reply(
        &mut engine,
        23.0,
        ids[0],
        desen_frame::DataPart::Update { value: desen_frame::ReplyValue::Bool(true) },
    );
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(true)));
    dnd_pointer(&mut engine, 24.0, 6, PointerPhase::Up, 120.0, 20.0, false);
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(true)), "OS owns the terminal");
    native_drag_reply(
        &mut engine,
        25.0,
        ids[0],
        desen_frame::DataPart::End { value: desen_frame::ReplyValue::Bool(true) },
    );
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start", "drop", "end", "start", "end"])));
    assert_eq!(engine.state(APP, "accepted"), Some(Value::Boolean(true)));
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(false)));
    assert_eq!(engine.find(CARD), before);
    native_drag_reply(
        &mut engine,
        26.0,
        ids[0],
        desen_frame::DataPart::End { value: desen_frame::ReplyValue::Bool(false) },
    );
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start", "drop", "end", "start", "end"])));
}

fn native_drag_reply(engine: &mut Engine, t: f64, request: u64, part: desen_frame::DataPart) {
    engine.send(Message { t, body: MessageBody::Data(desen_frame::DataReply { request, part }) });
    let out = tick(engine, t + 0.5);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
}

fn blue_widths(layer: &desen_frame::Layer, out: &mut Vec<f32>) {
    for part in &layer.parts {
        match &part.kind {
            PartKind::Rect(rect)
                if rect.fill == Some(desen_frame::Paint::Solid(Rgba8::new(0, 0, 255, 255))) =>
            {
                out.push(rect.bounds.width)
            }
            PartKind::Layer(layer) => blue_widths(layer, out),
            _ => {}
        }
    }
}
#[test]
fn native_drag_preview_captures_actual_painted_size_during_a_size_transition() {
    let source = r#"thing app
  geometry.size.width: 400
  geometry.size.height: 240
  state.local: { $wide = false }
  interaction.keyboard.key("g"): set $wide = true

  thing card
    geometry.size.width: $wide ? 200 : 100
    geometry.size.height: 40
    appearance.fill.color: #0000FF
    accessibility.label: "Card"
    manipulation.draggable.effect: copy
    manipulation.payload: "Card"
    motion.transition.properties: [geometry.size.width]
    motion.transition.duration: 100ms
    motion.transition.easing: linear
"#;
    let mut engine = running_app(source);
    let id = engine.find(CARD);
    engine.send(key(10.0, 1, "g", false));
    tick(&mut engine, 12.0);
    let middle = tick(&mut engine, 62.0);
    let mut widths = Vec::new();
    blue_widths(&middle.frame.expect("actual transition").root, &mut widths);
    assert_eq!(widths, [150.0]);
    assert_eq!(own_bounds(&engine, CARD).width, 200.0, "settled size remains the authored target");
    let press = dnd_pointer(&mut engine, 63.0, 2, PointerPhase::Down, 10.0, 10.0, false);
    let mut pressed = Vec::new();
    blue_widths(&press.frame.expect("current painted size at press").root, &mut pressed);
    assert_eq!(pressed.len(), 1);
    assert!(pressed[0] > 100.0 && pressed[0] < 200.0, "the actual source is mid-transition");
    let moved = dnd_pointer(&mut engine, 64.0, 3, PointerPhase::Move, 60.0, 70.0, false);
    let mut lifted = Vec::new();
    blue_widths(&moved.frame.expect("actual live source and preview").root, &mut lifted);
    assert_eq!(lifted.len(), 2);
    assert!(
        lifted.contains(&pressed[0]),
        "preview must use the actual last-painted size {:?}, not target200: {lifted:?}",
        pressed
    );
    assert_eq!(engine.find(CARD), id);
    dnd_pointer(&mut engine, 65.0, 4, PointerPhase::Cancel, 60.0, 70.0, false);
    assert_eq!(engine.find(CARD), id);
}

#[test]
fn native_drag_refreshes_only_the_current_preview_on_the_same_captured_offer() {
    let source = payload_source("snapshot")
        .replace("$show = true", "$show = true, $different = false")
        .replace(
            "  interaction.keyboard.key(\"l\")",
            "  interaction.keyboard.key(\"g\"): set $different = true\n  interaction.keyboard.key(\"l\")",
        )
        .replace("appearance.fill.color: #0000FF", "appearance.fill.color: $different ? #FF0000 : #0000FF")
        .replace(
            "manipulation.draggable.effect: copy",
            "manipulation.draggable.effect: $different ? move : copy",
        )
        .replace(
            "manipulation.payload: \"Card value\"",
            "manipulation.payload: $different ? \"Later value\" : \"Card value\"",
        );
    let mut engine = running_app(&source);
    engine.send(Message {
        t: 2.5,
        body: MessageBody::Environment(desen_frame::EnvironmentUpdate {
            shell: Some(desen_frame::ShellKind::Native),
            ..Default::default()
        }),
    });
    let identity = engine.find(CARD).expect("actual mounted source");
    dnd_pointer(&mut engine, 10.0, 1, PointerPhase::Down, 20.0, 20.0, false);
    let claimed = dnd_pointer(&mut engine, 12.0, 2, PointerPhase::Move, 120.0, 20.0, false);
    let first = claimed
        .requests
        .iter()
        .find_map(|request| match request {
            desen_frame::Request::DragOffer(offer) => Some(offer.as_ref().clone()),
            _ => None,
        })
        .expect("the genuine ClaimStart offer");
    let first_image = first.image.as_ref().expect("the real initial preview");
    assert_eq!(first.text.as_deref(), Some("Card value"));
    assert_eq!(first.effect, desen_frame::DragEffect::Copy);
    let moved = dnd_pointer(&mut engine, 14.0, 3, PointerPhase::Move, 180.0, 60.0, false);
    assert!(!moved.requests.iter().any(|request| matches!(request, desen_frame::Request::DragOffer(_))));
    engine.send(key(16.0, 4, "g", false));
    let changed = tick(&mut engine, 16.5);
    assert!(changed.diagnostics.is_empty(), "{:?}", changed.diagnostics);
    assert_eq!(engine.state(APP, "different"), Some(Value::Boolean(true)));
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start"])));
    assert!(!changed.requests.iter().any(|request| matches!(request, desen_frame::Request::DragOffer(_))));
    engine.send(Message {
        t: 18.0,
        body: MessageBody::Data(desen_frame::DataReply {
            request: first.id,
            part: desen_frame::DataPart::Update { value: desen_frame::ReplyValue::Bool(false) },
        }),
    });
    let refreshed = tick(&mut engine, 18.5);
    assert!(refreshed.diagnostics.is_empty(), "{:?}", refreshed.diagnostics);
    let offers: Vec<_> = refreshed
        .requests
        .iter()
        .filter_map(|request| match request {
            desen_frame::Request::DragOffer(offer) => Some(offer.as_ref()),
            _ => None,
        })
        .collect();
    assert_eq!(offers.len(), 1, "a pre-start refresh must return the same real offer once");
    let current = offers[0];
    assert_eq!((current.id, current.input, current.pointer), (first.id, first.input, first.pointer));
    assert_eq!(current.effect, desen_frame::DragEffect::Copy, "captured effect is not reread");
    assert_eq!(current.text.as_deref(), Some("Card value"), "captured payload is not reread");
    assert_eq!(current.files, first.files);
    let image = current.image.as_ref().expect("fresh real preview pose");
    assert_eq!(image.position, Point { x: 180.0, y: 60.0 });
    assert_ne!(image.bounds, first_image.bounds, "native start must not use the first bitmap's old pose");
    let actual = refreshed
        .frame
        .as_ref()
        .or(changed.frame.as_ref())
        .or(moved.frame.as_ref())
        .expect("the current or last retained real Frame");
    let mut ids = Vec::new();
    frame_ids(&actual.root, &mut ids);
    assert!(ids.contains(&image.layer), "the renewed image refers to this actual Frame owner");
    assert_eq!(engine.find(CARD), Some(identity));
    assert_eq!(
        engine.state(APP, "events"),
        Some(texts(&["start"])),
        "refresh dispatches no new user handler"
    );
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(true)));
    let quiet = tick(&mut engine, 19.0);
    assert!(!quiet.requests.iter().any(|request| matches!(request, desen_frame::Request::DragOffer(_))));
    assert!(quiet.frame.is_none(), "a completed refresh does not force continuous repaint");
    // Refresh is not native start: the original local pointer still owns release.
    let ended = dnd_pointer(&mut engine, 20.0, 5, PointerPhase::Up, 180.0, 60.0, false);
    assert_eq!(
        ended
            .requests
            .iter()
            .filter(|request| matches!(request,
        desen_frame::Request::RequestCancel { id } if *id == first.id))
            .count(),
        1
    );
    assert_eq!(engine.state(APP, "events"), Some(texts(&["start", "drop", "end"])));
    assert_eq!(engine.state(APP, "value"), Some(text("Card value")));
    assert_eq!(engine.state(CARD, "dragging"), Some(Value::Boolean(false)));
}
