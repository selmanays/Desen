//! Physical slots keep real identity and sleep while no exit value varies.
use super::package::MANIFEST;
use super::*;
fn slot_engine(easing: &str, target: u32) -> Engine {
    let source = format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  state.local: {{ $show = true }}\n  interaction.keyboard.key(\"x\"): set $show = false\n\n  thing box\n    existence.mounted: $show\n    geometry.size: 60\n    appearance.fill.color: #0000FF\n    motion.transition.exit.to: {{ existence.opacity: {target} }}\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: {easing}\n\n  thing after\n    geometry.size: 20\n    appearance.fill.color: #00FF00\n"
    );
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", &source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let first = tick(&mut engine, 2.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    engine
}
#[test]
fn an_equal_exit_keeps_its_real_slot_until_deadline_without_busy_frames() {
    let mut engine = slot_engine("linear", 1);
    engine.send(key(10.0, 1, "x", false));
    let first = tick(&mut engine, 12.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    let after = engine.find("screens/app.dsn#app/after").unwrap();
    assert_eq!(bounds(&engine, after).y, 60.0);
    assert!(!first.schedule.vsync);
    assert_eq!(first.schedule.due, Some(112.0));
    let waiting = tick(&mut engine, 62.0);
    assert!(waiting.frame.is_none() && !waiting.schedule.vsync);
    assert_eq!(waiting.schedule.due, Some(112.0));
    let done = tick(&mut engine, 112.0);
    assert_eq!(bounds(&engine, after).y, 0.0);
    assert!(!done.schedule.vsync && done.schedule.due.is_none());
}
#[test]
fn step_end_exit_sleeps_until_its_actual_removal_boundary() {
    let mut engine = slot_engine("step-end", 0);
    engine.send(key(10.0, 1, "x", false));
    let first = tick(&mut engine, 12.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    assert_eq!(first.schedule.due, Some(112.0));
    assert!(!first.schedule.vsync);
    let waiting = tick(&mut engine, 62.0);
    assert!(waiting.frame.is_none() && !waiting.schedule.vsync);
    assert_eq!(waiting.schedule.due, Some(112.0));
    let after = engine.find("screens/app.dsn#app/after").unwrap();
    assert_eq!(bounds(&engine, after).y, 60.0);
    tick(&mut engine, 112.0);
    assert_eq!(bounds(&engine, after).y, 0.0);
}
#[test]
fn step_start_exit_draws_its_jump_then_waits_for_slot_completion() {
    let mut engine = slot_engine("step-start", 0);
    engine.send(key(10.0, 1, "x", false));
    let first = tick(&mut engine, 12.0);
    let jumped = tick(&mut engine, 13.0);
    assert!(first.diagnostics.is_empty() && jumped.diagnostics.is_empty());
    assert!(first.frame.is_some() || jumped.frame.is_some(), "the actual visual jump is painted");
    let after = engine.find("screens/app.dsn#app/after").unwrap();
    assert_eq!(bounds(&engine, after).y, 60.0);
    assert!(!jumped.schedule.vsync);
    assert_eq!(jumped.schedule.due, Some(112.0));
    let waiting = tick(&mut engine, 62.0);
    assert!(waiting.frame.is_none() && !waiting.schedule.vsync);
    tick(&mut engine, 112.0);
    assert_eq!(bounds(&engine, after).y, 0.0);
}
#[test]
fn detached_fixed_exit_moves_its_existing_layout_slot_to_a_physical_root() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $show = true }\n  interaction.keyboard.key(\"x\"): set $show = false\n\n  thing box\n    existence.mounted: $show\n    geometry.size: 60\n    appearance.fill.color: #0000FF\n    motion.transition.exit.to: { existence.opacity: 0 }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n\n    thing fixed\n      geometry.position: fixed\n      geometry.position.x: 200\n      geometry.position.y: 20\n      geometry.size: 40\n      appearance.fill.color: #FF0000\n      motion.transition.exit.to: { existence.opacity: 0 }\n      motion.transition.exit.duration: 100ms\n      motion.transition.exit.easing: linear\n\n      thing child\n        geometry.position.x: 10\n        geometry.position.y: 10\n        geometry.size: 10\n        appearance.fill.color: #FF9900\n";
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    let fixed = engine.find("screens/app.dsn#app/box/fixed").unwrap();
    let node = engine.pipeline.node_of(fixed).unwrap();
    let generation = engine.pipeline.tree().generation(node);
    engine.send(key(10.0, 1, "x", false));
    let first = tick(&mut engine, 12.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    assert!(engine.pipeline.tree().contains(node), "the actual frozen slot survives source unmount");
    assert_eq!(
        engine.pipeline.tree().parent(node),
        None,
        "a detached fixed exit has an independent physical layout root"
    );
    assert_eq!(
        engine.pipeline.tree().generation(node),
        generation,
        "physical reparenting preserved node identity"
    );
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    let child = frame_parts(&middle)
        .into_iter()
        .find_map(|part| match part {
            PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(rgba(0xFF9900))) => Some(rect.bounds),
            _ => None,
        })
        .expect("the frozen fixed subtree");
    assert_eq!((child.x, child.y, child.width), (210.0, 30.0, 10.0));
    assert_eq!(engine.find("screens/app.dsn#app/box/fixed"), None);
    assert!(engine.bounds(fixed).is_none());
}
