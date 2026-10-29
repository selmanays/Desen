//! M2 boxes and hit geometry are observed separately from settled readouts.
use super::package::MANIFEST;
use super::*;
fn frame_engine(source: &str) -> (Engine, TickOutput) {
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, 2.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    (engine, out)
}
fn colored_box(out: &TickOutput, color: Rgba8) -> desen_frame::Rect {
    frame_parts(out)
        .into_iter()
        .find_map(|part| match part {
            PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(color)) => Some(rect.bounds),
            _ => None,
        })
        .expect("the authored colored box")
}
#[test]
fn frame_width_transition_changes_only_the_painted_box_not_layout_or_child_size() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $wide = false }\n  interaction.pointer.click: set $wide = true\n\n  thing panel\n    geometry.size.width: $wide ? 200 : 100\n    geometry.size.height: 60\n    appearance.fill.color: #0000FF\n    motion.transition.properties: [geometry.size.width]\n    motion.transition.duration: 100ms\n    motion.transition.easing: linear\n\n    thing child\n      geometry.position.x: 10\n      geometry.position.y: 10\n      geometry.size.width: 20\n      geometry.size.height: 20\n      appearance.fill.color: #FF0000\n";
    let (mut engine, _) = frame_engine(source);
    click(&mut engine, 10.0, 1, 5.0, 5.0);
    let start = tick(&mut engine, 12.0);
    let panel = engine.find("screens/app.dsn#app/panel").unwrap();
    assert_eq!(bounds(&engine, panel).width, 200.0);
    // Child and settled layout did not move, so u0 can reuse the old frame.
    assert!(start.frame.is_none());
    assert!(start.schedule.vsync);
    let middle = tick(&mut engine, 62.0);
    assert_eq!(colored_box(&middle, rgba(0x0000FF)).width, 150.0);
    assert_eq!(colored_box(&middle, rgba(0xFF0000)).width, 20.0);
    assert_eq!(colored_box(&middle, rgba(0xFF0000)).x, 10.0);
    assert_eq!(bounds(&engine, panel).width, 200.0);
}
#[test]
fn a_flow_moved_frame_and_its_child_paint_and_hit_at_the_current_origin() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  state.local: { $large = false, $hits = 0 }\n  interaction.keyboard.key(\"g\"): set $large = true\n\n  thing before\n    geometry.size.width: 100\n    geometry.size.height: $large ? 60 : 20\n\n  thing panel\n    geometry.size.width: 100\n    geometry.size.height: 30\n    appearance.fill.color: #0000FF\n    interaction.pointer.click: increment $hits\n    motion.transition.properties: [geometry.position.y]\n    motion.transition.duration: 100ms\n    motion.transition.easing: linear\n\n    thing child\n      geometry.position.x: 10\n      geometry.position.y: 5\n      geometry.size.width: 20\n      geometry.size.height: 10\n      appearance.fill.color: #FF0000\n";
    let (mut engine, _) = frame_engine(source);
    engine.send(key(10.0, 1, "g", false));
    let start = tick(&mut engine, 12.0);
    assert!(start.frame.is_none());
    let panel = engine.find("screens/app.dsn#app/panel").unwrap();
    assert_eq!(bounds(&engine, panel).y, 60.0);
    let middle = tick(&mut engine, 62.0);
    assert_eq!(colored_box(&middle, rgba(0x0000FF)).y, 40.0);
    assert_eq!(colored_box(&middle, rgba(0xFF0000)).y, 45.0);
    click(&mut engine, 63.0, 2, 80.0, 42.0);
    tick(&mut engine, 64.0);
    assert_eq!(
        engine.state("screens/app.dsn#app", "hits"),
        Some(n(1.0)),
        "hit testing follows the painted box above its settled bounds"
    );
}
#[test]
fn frame_progress_uses_the_actual_containing_box_for_percent_endpoints() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n\n  thing parent\n    geometry.size.width: 200\n    geometry.size.height: 100\n\n    thing dot\n      geometry.size.width: 300\n      geometry.size.height: 40\n      appearance.fill.color: #0000FF\n      motion.timeline: progress\n      motion.timeline.progress.value: 0.5\n      motion.animation.from: { geometry.size.width: 50% }\n      motion.animation.to: { geometry.size.width: 100% }\n      motion.animation.easing: linear\n";
    let (mut engine, first) = frame_engine(source);
    assert_eq!(colored_box(&first, rgba(0x0000FF)).width, 150.0);
    let dot = engine.find("screens/app.dsn#app/parent/dot").unwrap();
    assert_eq!(bounds(&engine, dot).width, 300.0);
    let geometry = engine.pipeline.geometry();
    assert_eq!(engine.program.leaf(&geometry, dot, crate::leaf!("geometry.size.width")), n(300.0));
    assert!(!first.schedule.vsync);
}
#[test]
fn viewport_changes_jump_frame_transitions_then_later_source_changes_transition_normally() {
    let source = "thing app\n  geometry.size.width: self.responsive.viewport.width\n  geometry.size.height: self.responsive.viewport.height\n  state.local: { $factor = 0.5 }\n  interaction.pointer.click: set $factor = 0.25\n\n  thing dot\n    geometry.size.width: self.responsive.viewport.width * $factor\n    geometry.size.height: 40\n    appearance.fill.color: #0000FF\n    motion.transition.properties: [geometry.size.width]\n    motion.transition.duration: 100ms\n    motion.transition.easing: linear\n";
    let (mut engine, first) = frame_engine(source);
    assert_eq!(colored_box(&first, rgba(0x0000FF)).width, 200.0);
    let update = EnvironmentUpdate {
        viewport: Some(Viewport { width: 800.0, height: 300.0, ..engine.environment().viewport }),
        ..EnvironmentUpdate::default()
    };
    engine.send(Message { t: 10.0, body: MessageBody::Environment(update) });
    let resized = tick(&mut engine, 12.0);
    assert_eq!(colored_box(&resized, rgba(0x0000FF)).width, 400.0);
    assert!(!resized.schedule.vsync);
    click(&mut engine, 20.0, 1, 10.0, 10.0);
    let start = tick(&mut engine, 22.0);
    assert!(start.frame.is_none());
    assert!(start.schedule.vsync);
    assert_eq!(colored_box(&tick(&mut engine, 72.0), rgba(0x0000FF)).width, 300.0);
}
