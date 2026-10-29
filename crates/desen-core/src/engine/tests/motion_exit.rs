//! The ordinary source unmount is separate from its frozen/inert paint slot.
use super::package::MANIFEST;
use super::*;
fn exit_engine(source: &str) -> (Engine, TickOutput) {
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, 2.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    (engine, out)
}
fn opacity_count(out: &TickOutput, value: f32) -> usize {
    fn visit(layer: &desen_frame::Layer, value: f32) -> usize {
        usize::from((layer.opacity - value).abs() < 0.0001)
            + layer
                .parts
                .iter()
                .map(|part| match &part.kind {
                    PartKind::Layer(layer) => visit(layer, value),
                    _ => 0,
                })
                .sum::<usize>()
    }
    out.frame.as_ref().map_or(0, |frame| visit(&frame.root, value))
}
fn fill_box(out: &TickOutput, color: Rgba8) -> desen_frame::Rect {
    frame_parts(out)
        .into_iter()
        .find_map(|part| match part {
            PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(color)) => Some(rect.bounds),
            _ => None,
        })
        .expect("actual frozen authored fill")
}
#[test]
fn unmount_destroys_the_source_but_frozen_exit_stays_inert_in_its_flow_slot() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  state.local: { $show = true, $destroyed = 0, $hits = 0 }\n  interaction.keyboard.key(\"x\"): set $show = false\n\n  thing box\n    existence.mounted: $show\n    geometry.size.width: 100\n    geometry.size.height: 60\n    appearance.fill.color: $show ? #0000FF : #FF0000\n    accessibility.role: button\n    accessibility.label: \"Departing\"\n    interaction.pointer.click: increment $hits\n    lifecycle.destroy: increment $destroyed\n    motion.transition.exit.to: { existence.opacity: 0 }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n\n    thing child\n      geometry.size: 10\n      appearance.fill.color: #FF9900\n\n  thing after\n    geometry.size: 20\n    appearance.fill.color: #00FF00\n";
    let (mut engine, _) = exit_engine(source);
    let old = engine.find("screens/app.dsn#app/box").unwrap();
    engine.send(key(10.0, 1, "x", false));
    let gone = tick(&mut engine, 12.0);
    assert!(gone.diagnostics.is_empty(), "{:?}", gone.diagnostics);
    assert_eq!(engine.state("screens/app.dsn#app", "destroyed"), Some(n(1.0)));
    assert_eq!(engine.find("screens/app.dsn#app/box"), None);
    assert_eq!(engine.find("screens/app.dsn#app/box/child"), None);
    assert!(engine.bounds(old).is_none(), "a ghost is not a geometry readout target");
    let after = engine.find("screens/app.dsn#app/after").unwrap();
    assert_eq!(bounds(&engine, after).y, 60.0, "the real last settled slot survives source removal");
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    assert_eq!(opacity_count(&middle, 0.5), 1);
    fill_box(&middle, rgba(0x0000FF));
    fill_box(&middle, rgba(0xFF9900));
    assert!(
        !frame_parts(&middle).iter().any(
            |part| matches!(part,PartKind::Rect(rect)if rect.fill==Some(FramePaint::Solid(rgba(0xFF0000))))
        ),
        "source changes at removal did not repaint the frozen body"
    );
    click(&mut engine, 63.0, 2, 5.0, 5.0);
    let inert = tick(&mut engine, 64.0);
    assert!(inert.diagnostics.is_empty(), "{:?}", inert.diagnostics);
    assert_eq!(engine.state("screens/app.dsn#app", "hits"), Some(n(0.0)));
    let ended = tick(&mut engine, 112.0);
    assert_eq!(bounds(&engine, after).y, 0.0);
    assert!(!ended.schedule.vsync);
    let quiet = tick(&mut engine, 122.0);
    assert!(quiet.frame.is_none() && !quiet.schedule.vsync);
}
#[test]
fn frame_exit_interpolates_the_actual_last_paint_and_keeps_children_unscaled() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: free\n  state.local: { $show = true }\n  interaction.keyboard.key(\"x\"): set $show = false\n\n  thing box\n    existence.mounted: $show\n    geometry.position.x: $show ? 10 : 100\n    geometry.size.width: $show ? 100 : 200\n    geometry.size.height: 60\n    appearance.fill.color: #0000FF\n    motion.transition.exit.to: { geometry.position.x: 0, geometry.size.width: 0 }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n\n    thing child\n      geometry.position.x: 10\n      geometry.size: 20\n      appearance.fill.color: #FF0000\n";
    let (mut engine, _) = exit_engine(source);
    engine.send(key(10.0, 1, "x", false));
    tick(&mut engine, 12.0);
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    let box_rect = fill_box(&middle, rgba(0x0000FF));
    assert_eq!((box_rect.x, box_rect.width), (5.0, 50.0));
    let child = fill_box(&middle, rgba(0xFF0000));
    assert_eq!((child.x, child.width), (15.0, 20.0));
}
#[test]
fn exit_delay_holds_actual_paint_until_its_real_due_then_releases_its_slot() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $show = true }\n  interaction.keyboard.key(\"x\"): set $show = false\n\n  thing box\n    existence.mounted: $show\n    geometry.size: 60\n    appearance.fill.color: #0000FF\n    motion.transition.exit.to: { existence.opacity: 0 }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.delay: 50ms\n    motion.transition.exit.easing: linear\n";
    let (mut engine, _) = exit_engine(source);
    engine.send(key(10.0, 1, "x", false));
    let delayed = tick(&mut engine, 12.0);
    assert!(delayed.diagnostics.is_empty(), "{:?}", delayed.diagnostics);
    assert_eq!(delayed.schedule.due, Some(62.0));
    assert!(!delayed.schedule.vsync);
    let middle = tick(&mut engine, 112.0);
    assert_eq!(opacity_count(&middle, 0.5), 1);
    let ended = tick(&mut engine, 162.0);
    assert!(!ended.schedule.vsync && ended.schedule.due.is_none());
}
#[test]
fn a_fixed_descendant_with_its_own_exit_is_a_separate_ghost_root() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $show = true }\n  interaction.keyboard.key(\"x\"): set $show = false\n\n  thing box\n    existence.mounted: $show\n    geometry.size: 60\n    appearance.fill.color: #0000FF\n    motion.transition.exit.to: { existence.opacity: 0 }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n\n    thing fixed\n      geometry.position: fixed\n      geometry.position.x: 200\n      geometry.size: 20\n      appearance.fill.color: #FF0000\n      motion.transition.exit.to: { existence.opacity: 0 }\n      motion.transition.exit.duration: 100ms\n      motion.transition.exit.easing: linear\n\n    thing immediate\n      geometry.position: fixed\n      geometry.position.x: 250\n      geometry.size: 20\n      appearance.fill.color: #000000\n";
    let (mut engine, _) = exit_engine(source);
    engine.send(key(10.0, 1, "x", false));
    tick(&mut engine, 12.0);
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    assert_eq!(opacity_count(&middle, 0.5), 2);
    assert_eq!(fill_box(&middle, rgba(0xFF0000)).x, 200.0);
    assert!(!frame_parts(&middle).iter().any(
        |part| matches!(part,PartKind::Rect(rect)if rect.fill==Some(FramePaint::Solid(rgba(0x000000))))
    ));
}
