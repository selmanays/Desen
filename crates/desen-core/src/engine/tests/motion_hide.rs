//! Effective hide keeps real source lifetime and hands physical values back.
use super::package::MANIFEST;
use super::*;
fn hide_engine(extra: &str, frame: bool) -> (Engine, TickOutput) {
    let properties = if frame {
        "    motion.transition.exit.to: { geometry.size.width: 0 }\n"
    } else {
        "    motion.transition.exit.to: { existence.opacity: 0 }\n"
    };
    let source = format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  state.local: {{ $show = true, $mounted = true, $mutated = false, $gone = 0, $observed = 0, $destroyed = 0, $hits = 0 }}\n  interaction.keyboard.key(\"b\"): [set $show = false, set $mounted = false]\n  interaction.keyboard.key(\"u\"): set $mounted = false\n  interaction.keyboard.key(\"h\"): [set $show = false, set $mutated = true]\n  interaction.keyboard.key(\"s\"): set $show = true\n  logic.when($show, changes): set $observed = $gone\n\n  thing box\n    existence.visible: $show\n    existence.mounted: $mounted\n    state.local: {{ $uid: text = uid() }}\n    geometry.size.width: 100\n    geometry.size.height: 60\n    appearance.fill.color: $mutated ? #FF0000 : #0000FF\n    interaction.pointer.click: increment $hits\n    lifecycle.disappear: increment $gone\n    lifecycle.destroy: increment $destroyed\n{properties}    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n{extra}\n    thing child\n      geometry.size: 20\n      appearance.fill.color: $mutated ? #FF0000 : #FF9900\n\n  thing after\n    geometry.size: 20\n    appearance.fill.color: #00FF00\n"
    );
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", &source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, 2.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    (engine, out)
}
fn has_opacity(out: &TickOutput, value: f32) -> bool {
    fn has(layer: &desen_frame::Layer, value: f32) -> bool {
        (layer.opacity - value).abs() < 0.0001
            || layer.parts.iter().any(|part| match &part.kind {
                PartKind::Layer(layer) => has(layer, value),
                _ => false,
            })
    }
    out.frame.as_ref().is_some_and(|frame| has(&frame.root, value))
}
fn box_width(out: &TickOutput, color: Rgba8) -> f32 {
    frame_parts(out)
        .into_iter()
        .find_map(|part| match part {
            PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(color)) => Some(rect.bounds.width),
            _ => None,
        })
        .expect("actual authored/frozen box")
}
#[test]
fn effective_hide_keeps_state_and_slot_but_freezes_paint_and_runs_disappear_in_its_task() {
    let (mut engine, _) = hide_engine("", false);
    let root = "screens/app.dsn#app";
    let box_name = "screens/app.dsn#app/box";
    let id = engine.find(box_name).unwrap();
    let uid = engine.state(box_name, "uid");
    engine.send(key(10.0, 1, "h", false));
    let first = tick(&mut engine, 12.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    assert_eq!(engine.find(box_name), Some(id));
    assert_eq!(engine.state(box_name, "uid"), uid);
    assert_eq!(engine.state(root, "destroyed"), Some(n(0.0)));
    assert_eq!(engine.state(root, "gone"), Some(n(1.0)));
    assert_eq!(
        engine.state(root, "observed"),
        Some(n(1.0)),
        "the same hiding task's watcher sees committed disappearance"
    );
    let after = engine.find("screens/app.dsn#app/after").unwrap();
    assert_eq!(bounds(&engine, after).y, 60.0);
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    assert!(has_opacity(&middle, 0.5));
    box_width(&middle, rgba(0x0000FF));
    box_width(&middle, rgba(0xFF9900));
    assert!(
        !frame_parts(&middle).iter().any(
            |part| matches!(part,PartKind::Rect(rect)if rect.fill==Some(FramePaint::Solid(rgba(0xFF0000))))
        ),
        "hidden live descendants did not paint over their snapshot"
    );
    click(&mut engine, 63.0, 2, 5.0, 5.0);
    tick(&mut engine, 64.0);
    assert_eq!(engine.state(root, "hits"), Some(n(0.0)));
    let ended = tick(&mut engine, 112.0);
    assert_eq!(bounds(&engine, after).y, 0.0);
    assert_eq!(engine.find(box_name), Some(id));
    assert_eq!(engine.state(box_name, "uid"), uid);
    assert!(!ended.schedule.vsync);
}
#[test]
fn becoming_visible_during_exit_returns_from_its_current_value_with_exit_fallback() {
    let (mut engine, _) = hide_engine("", false);
    engine.send(key(10.0, 1, "h", false));
    tick(&mut engine, 12.0);
    assert!(has_opacity(&tick(&mut engine, 62.0), 0.5));
    engine.send(key(70.0, 2, "s", false));
    let returning = tick(&mut engine, 72.0);
    assert!(returning.diagnostics.is_empty(), "{:?}", returning.diagnostics);
    assert!(has_opacity(&returning, 0.4));
    let middle = tick(&mut engine, 122.0);
    assert!(has_opacity(&middle, 0.7));
    let ended = tick(&mut engine, 172.0);
    assert!(!ended.schedule.vsync);
    let quiet = tick(&mut engine, 182.0);
    assert!(quiet.frame.is_none() && !quiet.schedule.vsync);
}
#[test]
fn reappearance_uses_enter_timing_and_current_exit_value_instead_of_enter_from() {
    let (mut engine, _) = hide_engine(
        "    motion.transition.enter.from: { existence.opacity: 0 }\n    motion.transition.enter.duration: 200ms\n    motion.transition.enter.easing: linear\n",
        false,
    );
    tick(&mut engine, 202.0);
    engine.send(key(210.0, 1, "h", false));
    tick(&mut engine, 212.0);
    assert!(has_opacity(&tick(&mut engine, 262.0), 0.5));
    engine.send(key(270.0, 2, "s", false));
    let returning = tick(&mut engine, 272.0);
    assert!(returning.diagnostics.is_empty(), "{:?}", returning.diagnostics);
    assert!(has_opacity(&returning, 0.4));
    assert!(has_opacity(&tick(&mut engine, 372.0), 0.7));
    assert!(!tick(&mut engine, 472.0).schedule.vsync);
}
#[test]
fn frame_reappearance_samples_the_ghost_then_waits_for_its_real_settled_target() {
    let (mut engine, _) = hide_engine("", true);
    let id = engine.find("screens/app.dsn#app/box").unwrap();
    engine.send(key(10.0, 1, "h", false));
    tick(&mut engine, 12.0);
    assert_eq!(box_width(&tick(&mut engine, 62.0), rgba(0x0000FF)), 50.0);
    assert_eq!(bounds(&engine, id).width, 100.0);
    engine.send(key(70.0, 2, "s", false));
    let returning = tick(&mut engine, 72.0);
    assert!(returning.diagnostics.is_empty(), "{:?}", returning.diagnostics);
    assert_eq!(box_width(&returning, rgba(0xFF0000)), 40.0);
    let middle = tick(&mut engine, 122.0);
    assert_eq!(box_width(&middle, rgba(0xFF0000)), 70.0);
    assert_eq!(bounds(&engine, id).width, 100.0);
}

#[test]
fn unmount_during_hidden_exit_keeps_the_same_physical_trajectory_and_destroys_source_once() {
    let (mut engine, _) = hide_engine("", false);
    engine.send(key(10.0, 1, "h", false));
    tick(&mut engine, 12.0);
    assert!(has_opacity(&tick(&mut engine, 62.0), 0.5));
    engine.send(key(70.0, 2, "u", false));
    let detached = tick(&mut engine, 72.0);
    assert!(detached.diagnostics.is_empty(), "{:?}", detached.diagnostics);
    assert_eq!(engine.find("screens/app.dsn#app/box"), None);
    assert_eq!(engine.state("screens/app.dsn#app", "destroyed"), Some(n(1.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "gone"), Some(n(1.0)));
    let after = engine.find("screens/app.dsn#app/after").unwrap();
    assert_eq!(bounds(&engine, after).y, 60.0);
    let ended = tick(&mut engine, 112.0);
    assert_eq!(bounds(&engine, after).y, 0.0);
    assert!(!ended.schedule.vsync);
}

#[test]
fn a_commit_that_hides_and_unmounts_dispatches_disappear_then_destroy_once() {
    let (mut engine, _) = hide_engine("", false);
    engine.send(key(10.0, 1, "b", false));
    let removed = tick(&mut engine, 12.0);
    assert!(removed.diagnostics.is_empty(), "{:?}", removed.diagnostics);
    assert_eq!(engine.state("screens/app.dsn#app", "gone"), Some(n(1.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "destroyed"), Some(n(1.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "observed"), Some(n(1.0)));
    assert!(has_opacity(&tick(&mut engine, 62.0), 0.5));
    assert!(!tick(&mut engine, 112.0).schedule.vsync);
}
