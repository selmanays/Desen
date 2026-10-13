use super::package::{MANIFEST, loaded, shown};
use super::*;

#[test]
fn scroll_activity_is_current_in_clock_tasks() {
    let source = r#"thing app
  geometry.size: 100
  scroll.scrollable: true
  state.local: { $seen: boolean? }
  state.derived: { $clock = now(200ms), $ready = not self.scroll.active }
  logic.when($clock, changes): set $seen = self.scroll.active

  thing content
    geometry.size.width: 50
    geometry.size.height: 500
"#;
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", source.as_bytes())]);
    assert_eq!(
        engine.state("screens/app.dsn#app", "ready"),
        Some(Value::Boolean(true)),
        "the inactive readout is false before the first gesture"
    );
    engine.send(Message {
        t: 10.0,
        body: MessageBody::Input(Input {
            id: 1,
            kind: InputKind::Wheel(desen_frame::WheelInput {
                position: Point { x: 25.0, y: 25.0 },
                delta: Point { x: 0.0, y: 30.0 },
                unit: desen_frame::WheelUnit::Px,
                modifiers: Modifiers::default(),
                source: desen_frame::WheelSource::Mouse,
                phase: None,
                momentum: false,
            }),
        }),
    });
    tick(&mut engine, 11.0);
    assert_eq!(engine.state("screens/app.dsn#app", "seen"), Some(Value::None));
    let out = tick(&mut engine, 201.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(
        engine.state("screens/app.dsn#app", "seen"),
        Some(Value::Boolean(false)),
        "the 200 ms task runs after the wheel sequence expired at 160 ms"
    );
}

#[test]
fn reactive_clock_wakes_quiet_frames_at_epoch_boundaries() {
    let source = r#"thing app
  state.local: { $hits = 0, $fired: time? }
  state.derived: { $clock = now(500ms), $unused = now(16ms) }
  logic.when($clock >= time("1970-01-01T00:00:00.500Z")): [increment $hits, set $fired = now()]

  thing value
    content.text.value: $clock >= time("1970-01-01T00:00:00.500Z") ? "after" : "before"
"#;
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", source.as_bytes())]);
    let early = tick(&mut engine, 499.0);
    assert_eq!(early.schedule.due, Some(500.0), "only the live 500 ms reader schedules a wake");
    assert!(!early.schedule.vsync);
    assert_eq!(engine.state("screens/app.dsn#app", "clock"), Some(Value::Time(0.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "hits"), Some(Value::Number(0.0)));
    let boundary = tick(&mut engine, 500.0);
    assert!(boundary.diagnostics.is_empty(), "{:?}", boundary.diagnostics);
    assert_eq!(engine.state("screens/app.dsn#app", "clock"), Some(Value::Time(500.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "fired"), Some(Value::Time(500.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "hits"), Some(Value::Number(1.0)));
    assert_eq!(boundary.schedule.due, Some(1000.0));
    assert!(boundary.frame.is_some());
    let value = shown(&mut engine, "value");
    let quiet = tick(&mut engine, 650.0);
    assert!(quiet.frame.is_none(), "the floor value stayed equal");
    assert_eq!(shown(&mut engine, "value"), value);
    assert_eq!(quiet.schedule.due, Some(1000.0));

    let fractional = r#"thing app
  geometry.size: 100
  state.local: { $at: time?, $action: time?, $before: time? }
  state.derived: { $clock = now(16.7ms) }
  interaction.pointer.press: set $before = $clock
  logic.when($clock, changes): [set $at = now(), set $action = now(16.7ms)]
"#;
    let mut engine =
        loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", fractional.as_bytes())]);
    engine.send(press(31.0 * 16.7, 1, PointerPhase::Down, 50.0, 50.0));
    let out = tick(&mut engine, 518.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    for name in ["clock", "at", "action"] {
        assert_eq!(engine.state("screens/app.dsn#app", name), Some(Value::Time(517.0)), "{name}");
    }
    assert_eq!(engine.state("screens/app.dsn#app", "before"), Some(Value::Time(501.0)));
    assert_eq!(out.schedule.due, Some(32.0 * 16.7));
}

#[test]
fn clock_readers_cancel_when_their_branch_or_owner_leaves() {
    for state in ["reading", "shown"] {
        let source = format!(
            "thing app\n  geometry.size: 100\n  state.local: {{ $shown = true, $reading = true }}\n  interaction.pointer.click: set ${state} = false\n\n  thing value\n    existence.mounted: $shown\n    state.derived: {{ $clock = $reading ? now(500ms) : none }}\n    content.text.value: $clock != none ? \"on\" : \"off\"\n"
        );
        let mut engine =
            loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", source.as_bytes())]);
        assert_eq!(tick(&mut engine, 4.0).schedule.due, Some(500.0));
        click(&mut engine, 10.0, 1, 50.0, 50.0);
        let stopped = tick(&mut engine, 11.0);
        assert!(stopped.diagnostics.is_empty(), "{:?}", stopped.diagnostics);
        assert_eq!(stopped.schedule.due, None, "{state} removes the final clock reader");
    }
}

#[test]
fn clock_tasks_coalesce_skipped_intervals_between_messages_without_future_reads() {
    let source = r#"thing app
  geometry.size: 100
  state.local: { $tie: time?, $later: time?, $task: time?, $action: time?, $born: time = now(16ms), $updates = 0, $updated: time? }
  state.derived: { $clock = now(500ms) }
  interaction.pointer.press: set $tie = $clock
  interaction.pointer.release: [set $later = $clock, set $task = now(), set $action = now(16ms)]
  logic.when($clock, changes): [increment $updates, set $updated = now()]
"#;
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", source.as_bytes())]);
    engine.send(press(500.0, 1, PointerPhase::Down, 50.0, 50.0));
    engine.send(press(501.0, 2, PointerPhase::Up, 50.0, 50.0));
    let out = tick(&mut engine, 1901.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    for (name, expected) in [
        ("tie", Value::Time(0.0)),
        ("later", Value::Time(500.0)),
        ("task", Value::Time(501.0)),
        ("action", Value::Time(496.0)),
        ("born", Value::Time(0.0)),
        ("clock", Value::Time(1500.0)),
        ("updates", Value::Number(2.0)),
        ("updated", Value::Time(1500.0)),
    ] {
        assert_eq!(engine.state("screens/app.dsn#app", name), Some(expected), "{name}");
    }
    assert_eq!(out.schedule.due, Some(2000.0), "action/default clocks do not subscribe");
}

#[test]
fn clock_sources_due_at_the_same_task_time_settle_atomically() {
    let source = r#"thing app
  state.local: { $seen: time?, $at: time? }
  state.derived: { $fast = now(500ms), $slow = now(1000ms) }
  logic.when($slow, changes): [set $seen = $fast, set $at = now()]

  thing value
    content.text.value: $fast >= time("1970-01-01T00:00:00.500Z") ? "after" : "before"
"#;
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", source.as_bytes())]);
    let out = tick(&mut engine, 1800.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(engine.state("screens/app.dsn#app", "seen"), Some(Value::Time(1000.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "at"), Some(Value::Time(1000.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "fast"), Some(Value::Time(1500.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "slow"), Some(Value::Time(1000.0)));
    assert_eq!(out.schedule.due, Some(2000.0));
}

#[test]
fn a_clock_reader_created_during_the_frame_waits_and_preserves_its_bucket_time() {
    let source = r#"thing app
  geometry.size: 100
  state.local: { $enabled = false, $at: time? }
  state.derived: { $clock = $enabled ? now(500ms) : none }
  interaction.pointer.press: set $enabled = true
  logic.when($clock, changes): set $at = now()
"#;
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", source.as_bytes())]);
    assert_eq!(tick(&mut engine, 4.0).schedule.due, None);
    engine.send(press(600.0, 1, PointerPhase::Down, 50.0, 50.0));
    let created = tick(&mut engine, 1600.0);
    assert_eq!(created.schedule.due, Some(1000.0));
    assert_eq!(engine.state("screens/app.dsn#app", "clock"), Some(Value::Time(500.0)));
    let delayed = tick(&mut engine, 1601.0);
    assert!(delayed.diagnostics.is_empty(), "{:?}", delayed.diagnostics);
    assert_eq!(engine.state("screens/app.dsn#app", "clock"), Some(Value::Time(1500.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "at"), Some(Value::Time(1500.0)));
    assert_eq!(delayed.schedule.due, Some(2000.0));
}
