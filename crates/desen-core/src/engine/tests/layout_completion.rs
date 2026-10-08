//! Layout completion observes converged geometry, including unchanged boxes.

use super::*;

const ROOT: &str = "screens/app.dsn#app";

fn state(engine: &mut Engine, name: &str) -> Value {
    engine.state(ROOT, name).unwrap()
}

fn send_key(engine: &mut Engine, time: f64, id: u64, name: &str) -> TickOutput {
    engine.send(key(time, id, name, false));
    tick(engine, time + 0.1)
}

#[test]
fn completion_runs_when_the_final_box_is_unchanged_or_clamped() {
    let mut engine = running_app(
        r#"thing app
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $width = 150, $pending = false, $seen = 0, $calls = 0 }
  interaction.keyboard.key("n"): [set $width = 180, set $pending = true]
  interaction.keyboard.key("p"): set $pending = true
  lifecycle.layout: [increment $calls, if $pending then [set $seen = @box.geometry.space.bounds(local).width, set $pending = false]]

  thing box
    geometry.size.width: $width
    geometry.size.max.width: 120
    geometry.size.height: 40
"#,
    );
    assert_eq!(state(&mut engine, "calls"), n(1.0), "first layout completes");
    let thing = engine.find(&format!("{ROOT}/box")).unwrap();
    let before = bounds(&engine, thing);
    for (time, id, name) in [(3.0, 1, "n"), (4.0, 2, "p")] {
        let out = send_key(&mut engine, time, id, name);
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        assert_eq!(bounds(&engine, thing), before);
        assert_eq!(state(&mut engine, "seen"), n(120.0));
        assert_eq!(state(&mut engine, "pending"), Value::Boolean(false));
    }
    assert_eq!(state(&mut engine, "calls"), n(3.0));
    tick(&mut engine, 5.0);
    assert_eq!(state(&mut engine, "calls"), n(3.0), "an empty tick has no completion");
}

#[test]
fn completion_reads_feedback_after_it_settles_and_runs_once() {
    let mut engine = running_app(
        r#"thing app
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: free
  state.local: { $left = 0, $seen = 0, $calls = 0, $log: list<text> = [] }
  lifecycle.layout: [add "root" to $log, increment $calls, set $seen = @second.geometry.space.bounds(local).width, set $left = $seen]
  events.listen.app.lifecycle.layout: add "listener" to $log

  thing first
    geometry.size.width: 80
    geometry.size.height: 40
    lifecycle.layout: add "first" to $log

  thing second
    geometry.position: absolute
    geometry.position.x: $left
    geometry.size.width: @first.geometry.space.bounds(local).width
    geometry.size.height: 40
    lifecycle.layout: add "second" to $log
"#,
    );
    assert_eq!(state(&mut engine, "seen"), n(80.0));
    assert_eq!(state(&mut engine, "calls"), n(1.0));
    assert_eq!(
        state(&mut engine, "log"),
        Value::list(["root", "listener", "first", "second"].iter().map(|value| text(value)).collect())
    );
    let second = engine.find(&format!("{ROOT}/second")).unwrap();
    assert_eq!(bounds(&engine, second).x, 80.0, "completion writes use the remaining passes");
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(state(&mut engine, "calls"), n(1.0));
}

#[test]
fn overflow_defers_completion_until_layout_converges() {
    let mut engine = running_app(
        r#"thing app
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $running = false, $calls = 0, $seen = 0 }
  interaction.keyboard.key("n"): set $running = true
  interaction.keyboard.key("x"): set $running = false
  lifecycle.layout: [increment $calls, set $seen = @box.geometry.space.bounds(viewport).x]

  thing box
    geometry.position: absolute
    geometry.position.x: $running ? self.geometry.space.bounds(viewport).x + 10 : 0
    geometry.size.width: 40
    geometry.size.height: 40
"#,
    );
    assert_eq!(state(&mut engine, "calls"), n(1.0));
    let out = send_key(&mut engine, 3.0, 1, "n");
    assert_eq!(out.diagnostics.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(), ["R7205"]);
    assert!(out.schedule.vsync);
    assert_eq!(state(&mut engine, "calls"), n(1.0));
    let out = tick(&mut engine, 4.0);
    assert_eq!(out.diagnostics.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(), ["R7205"]);
    assert_eq!(state(&mut engine, "calls"), n(1.0));
    let out = send_key(&mut engine, 5.0, 2, "x");
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(state(&mut engine, "calls"), n(2.0));
    assert_eq!(state(&mut engine, "seen"), n(0.0));
}

#[test]
fn completion_keeps_drawn_documents_inert() {
    let source = r#"page app

thing app
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $calls = 0, $opened: time = now() }
  state.derived: { $drawing = first(expand(parse-package(self.data.package.files).document, "pages/art.dsn#art", { environment: {}, modes: {}, arguments: {}, example: none, states: {}, data: {}, statuses: {}, forced: {}, now: $opened, seed: 7 })) }
  content.text.value: $drawing.properties["content.text.value"]
  interaction.keyboard.key("n"): increment $calls
  lifecycle.layout: increment $calls
  structure.screen: true
"#;
    let art = r#"page art

thing art
  geometry.size.width: 80
  geometry.size.height: 40
  state.local: { $calls = 0 }
  content.text.value: "{$calls}"
  lifecycle.layout: increment $calls
"#;
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("pages/app.dsn", source.as_bytes()),
        ("pages/art.dsn", art.as_bytes()),
    ]);
    for time in [3.0, 4.0] {
        let Value::Record(drawing) = state(&mut engine, "drawing") else { panic!("a canvas node") };
        let Value::Record(properties) = drawing.get("properties").unwrap() else {
            panic!("canvas properties")
        };
        assert_eq!(properties.get("content.text.value"), Some(&text("0")));
        assert!(properties.get("lifecycle.layout").is_none());
        let out = send_key(&mut engine, time + 0.1, time as u64, "n");
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    }
    assert_eq!(state(&mut engine, "calls"), n(5.0));
}

const MOUNTED_BY_COMPLETION: &str = r#"thing app
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $shown = false, $calls = 0 }
  lifecycle.layout: [increment $calls, set $shown = true]

  thing child
    existence.mounted: $shown
    geometry.size.width: 100
    geometry.size.height: self.responsive.viewport.height / 3
    appearance.fill.color: $seen == 0 ? #FF0000 : #0000FF
    state.local: { $seen = 0, $childCalls = 0, $offset: desen::Point = { x: 0, y: 50 }, $changes = 0 }
    state.history: { $offset, $changes }
    state.derived: { $canUndo = self.state.history.can-undo }
    scroll.scrollable: true
    scroll.offset: $offset
    logic.when($offset, changes): increment $changes
    lifecycle.layout: [increment $childCalls, set $seen = self.geometry.space.bounds(local).width]

    thing content
      geometry.size.width: 100
      geometry.size.height: 200
"#;

fn launching_app(source: &str) -> Engine {
    let package =
        crate::compile::tests::package_of(&[("package.dsn", package::MANIFEST), ("screens/app.dsn", source)]);
    let errors: Vec<Diagnostic> =
        crate::check::check_package(&package).into_iter().filter(Diagnostic::is_error).collect();
    assert!(errors.is_empty(), "{errors:#?}");
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    engine
}

fn completion_mount() -> (Engine, TickOutput) {
    let mut engine = launching_app(MOUNTED_BY_COMPLETION);
    let out = tick(&mut engine, 2.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    (engine, out)
}

#[test]
fn completion_mounts_receive_their_first_event_without_an_external_input() {
    let (mut engine, initial) = completion_mount();
    assert!(initial.schedule.vsync, "the new mount requests its completion tick");
    let child_path = format!("{ROOT}/child");
    let child = engine.find(&child_path).unwrap();
    assert_eq!(state(&mut engine, "calls"), n(1.0));
    assert_eq!(engine.state(&child_path, "childCalls"), Some(n(0.0)));
    assert_eq!(engine.state(&child_path, "seen"), Some(n(0.0)));
    assert_eq!(bounds(&engine, child).width, 100.0);
    assert!(engine.program.layout_completion_pending());
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(state(&mut engine, "calls"), n(2.0));
    assert_eq!(engine.state(&child_path, "childCalls"), Some(n(1.0)));
    assert_eq!(engine.state(&child_path, "seen"), Some(n(100.0)));
    assert!(out.frame.is_some(), "the initial event's paint change is drawn");
    assert!(!out.schedule.vsync, "the new mount's completion was delivered");
    assert!(!engine.program.layout_completion_pending());
    let geometry = engine.pipeline.geometry();
    assert_eq!(engine.program.leaf(&geometry, child, crate::leaf!("appearance.fill.color")), hex(0x0000FF));
    let out = tick(&mut engine, 4.0);
    assert!(out.frame.is_none());
    assert_eq!(engine.state(&child_path, "childCalls"), Some(n(1.0)));
}

const THREE_PASS_COMPLETION: &str = r#"thing app
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: free
  state.local: { $newWork = false, $calls = 0 }
  lifecycle.layout: [increment $calls, set $newWork = true]

  thing first
    geometry.size.width: 80
    geometry.size.height: 40

  thing second
    geometry.size.width: @first.geometry.space.bounds(local).width
    geometry.size.height: 40

  thing third
    geometry.size.width: @second.geometry.space.bounds(local).width
    geometry.size.height: 40
"#;

#[test]
fn completion_defers_new_work_after_three_passes_and_keeps_its_initial_history() {
    let source = format!(
        r#"{THREE_PASS_COMPLETION}

  thing child
    existence.mounted: $newWork
    geometry.size.width: @content.geometry.space.bounds(local).width
    geometry.size.height: 300
    state.local: {{ $offset: desen::Point = {{ x: 0, y: 50 }}, $changes = 0 }}
    state.history: {{ $offset, $changes }}
    state.derived: {{ $canUndo = self.state.history.can-undo }}
    scroll.scrollable: true
    scroll.offset: $offset
    logic.when($offset, changes): increment $changes

    thing content
      geometry.size.width: 100
      geometry.size.height: 200
"#
    );
    let mut engine = launching_app(&source);
    let initial = tick(&mut engine, 2.0);
    assert!(initial.diagnostics.is_empty(), "{:?}", initial.diagnostics);
    let third = engine.find(&format!("{ROOT}/third")).unwrap();
    assert_eq!(bounds(&engine, third).width, 80.0, "the three-pass chain settled");
    let child_path = format!("{ROOT}/child");
    let child = engine.find(&child_path).unwrap();
    assert!(!engine.pipeline.geometry().laid_out(child), "new work did not get a fourth pass");
    assert!(engine.pipeline.needs_layout());
    assert!(initial.schedule.vsync, "deferred work requests the next frame");
    assert_eq!(state(&mut engine, "calls"), n(1.0));
    let next = tick(&mut engine, 3.0);
    assert!(next.diagnostics.is_empty(), "{:?}", next.diagnostics);
    assert_eq!(bounds(&engine, child).width, 100.0, "the new child's feedback settled");
    assert_eq!(bounds(&engine, child).height, 300.0);
    assert_eq!(engine.state(&child_path, "offset"), Some(pipeline::point_value(0.0, 0.0)));
    assert_eq!(engine.state(&child_path, "changes"), Some(n(1.0)));
    assert_eq!(engine.state(&child_path, "canUndo"), Some(Value::Boolean(false)));
    assert!(!engine.pipeline.needs_layout());
    assert!(!next.schedule.vsync);
    assert_eq!(state(&mut engine, "calls"), n(2.0));
}

#[test]
fn completion_feedback_with_three_available_passes_still_reports_overflow() {
    let mut engine = running_app(
        r#"thing app
  geometry.size.width: 400
  geometry.size.height: 300
  state.local: { $start = false, $running = false, $calls = 0 }
  interaction.keyboard.key("n"): set $start = true
  lifecycle.layout: [increment $calls, if $start then set $running = true]

  thing box
    geometry.position: absolute
    geometry.position.x: $running ? self.geometry.space.bounds(viewport).x + 10 : 0
    geometry.size.width: 40
    geometry.size.height: 40
"#,
    );
    let out = send_key(&mut engine, 3.0, 1, "n");
    assert_eq!(out.diagnostics.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(), ["R7205"]);
    assert!(out.schedule.vsync);
    assert!(engine.pipeline.needs_layout());
    assert_eq!(state(&mut engine, "calls"), n(2.0));
}

#[test]
fn deferred_completion_feedback_reports_overflow_on_its_next_full_attempt() {
    let source = format!(
        r#"{THREE_PASS_COMPLETION}

  thing box
    geometry.position: absolute
    geometry.position.x: $newWork ? self.geometry.space.bounds(viewport).x + 10 : 0
    geometry.size.width: 40
    geometry.size.height: 40
"#
    );
    let mut engine = launching_app(&source);
    let initial = tick(&mut engine, 2.0);
    assert!(initial.diagnostics.is_empty(), "{:?}", initial.diagnostics);
    let third = engine.find(&format!("{ROOT}/third")).unwrap();
    assert_eq!(bounds(&engine, third).width, 80.0);
    let box_thing = engine.find(&format!("{ROOT}/box")).unwrap();
    assert_eq!(bounds(&engine, box_thing).x, 0.0, "new feedback has not run yet");
    assert!(engine.pipeline.needs_layout());
    assert!(initial.schedule.vsync);
    assert_eq!(state(&mut engine, "calls"), n(1.0));
    let next = tick(&mut engine, 3.0);
    assert_eq!(next.diagnostics.iter().map(|d| d.code.as_str()).collect::<Vec<_>>(), ["R7205"]);
    assert!(next.schedule.vsync);
    assert!(engine.pipeline.needs_layout());
    assert_eq!(state(&mut engine, "calls"), n(1.0), "unfinished feedback has no completion");
    assert_eq!(bounds(&engine, box_thing).x, 30.0);
}

#[test]
fn completion_mounts_close_their_initial_history_before_a_later_sync() {
    let (mut engine, _) = completion_mount();
    let child_path = format!("{ROOT}/child");
    assert_eq!(engine.state(&child_path, "canUndo"), Some(Value::Boolean(false)));
    assert_eq!(engine.state(&child_path, "changes"), Some(n(0.0)));
    // The child's first geometry has already settled, although its event
    // is still pending. An independent environment change now clamps it.
    let update = EnvironmentUpdate {
        viewport: Some(Viewport { height: 900.0, ..engine.environment().viewport }),
        ..EnvironmentUpdate::default()
    };
    engine.send(Message { t: 3.0, body: MessageBody::Environment(update) });
    let out = tick(&mut engine, 3.1);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(engine.state(&child_path, "offset"), Some(pipeline::point_value(0.0, 0.0)));
    assert_eq!(engine.state(&child_path, "changes"), Some(n(1.0)));
    assert_eq!(engine.state(&child_path, "canUndo"), Some(Value::Boolean(true)));
    assert_eq!(engine.state(&child_path, "childCalls"), Some(n(1.0)));
}
