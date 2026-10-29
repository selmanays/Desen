//! A committed exit batch keeps real source order and outer physical ownership.
use super::package::MANIFEST;
use super::*;
fn checked(engine: &mut Engine, time: f64) -> TickOutput {
    let out = tick(engine, time);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    out
}
fn start(source: &str, types: &str) -> Engine {
    let mut files = vec![("package.dsn", MANIFEST), ("screens/app.dsn", source)];
    if !types.is_empty() {
        files.push(("types.dsn", types));
    }
    let package = crate::compile::tests::package_of(&files);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    checked(&mut engine, 2.0);
    engine
}
fn alpha(out: &TickOutput, color: Rgba8) -> f32 {
    fn visit(layer: &desen_frame::Layer, parent: f32, color: Rgba8) -> f32 {
        let opacity = parent * layer.opacity;
        layer
            .parts
            .iter()
            .map(|part| match &part.kind {
                PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(color)) => opacity,
                PartKind::Layer(layer) => visit(layer, opacity, color),
                _ => 0.0,
            })
            .fold(0.0, f32::max)
    }
    out.frame.as_ref().map_or(0.0, |frame| visit(&frame.root, 1.0, color))
}
#[test]
fn adjacent_exiting_siblings_keep_their_real_order_before_the_surviving_anchor() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  state.local: { $show = true }\n  interaction.keyboard.key(\"h\"): set $show = false\n\n  thing a\n    existence.mounted: $show\n    geometry.size.width: 100\n    geometry.size.height: 22\n    appearance.fill.color: #0000FF\n    motion.transition.exit.to: { existence.opacity: 0 }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n\n  thing b\n    existence.mounted: $show\n    geometry.size.width: 100\n    geometry.size.height: 33\n    appearance.fill.color: #FF0000\n    motion.transition.exit.to: { existence.opacity: 0 }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n\n  thing tail\n    geometry.size: 20\n    appearance.fill.color: #00FF00\n";
    let mut engine = start(source, "");
    let tail = engine.find("screens/app.dsn#app/tail").unwrap();
    assert_eq!(bounds(&engine, tail).y, 55.0);
    engine.send(key(110.0, 1, "h", false));
    let first = checked(&mut engine, 112.0);
    assert_eq!(bounds(&engine, tail).y, 55.0, "both frozen slots stay before their actual surviving sibling");
    assert!(first.schedule.vsync);
    let middle = checked(&mut engine, 162.0);
    assert!((alpha(&middle, rgba(0x0000FF)) - 0.5).abs() < 0.0001);
    assert!((alpha(&middle, rgba(0xFF0000)) - 0.5).abs() < 0.0001);
    assert_eq!(engine.find("screens/app.dsn#app/a"), None);
    assert_eq!(engine.find("screens/app.dsn#app/b"), None);
    let ended = checked(&mut engine, 212.0);
    assert_eq!(bounds(&engine, tail).y, 0.0);
    assert!(!ended.schedule.vsync);
}
#[test]
fn hiding_an_ancestor_absorbs_an_earlier_nonfixed_ghost_and_its_longer_schedule() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  state.local: { $child = true, $outer = true }\n  interaction.keyboard.key(\"c\"): set $child = false\n  interaction.keyboard.key(\"h\"): set $outer = false\n\n  thing outer\n    existence.visible: $outer\n    geometry.size.width: 100\n    geometry.size.height: 60\n    appearance.fill.color: #FF0000\n    motion.transition.exit.to: { existence.opacity: 0 }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n\n    thing child\n      existence.mounted: $child\n      geometry.size: 20\n      appearance.fill.color: #0000FF\n      motion.transition.exit.to: { existence.opacity: 0 }\n      motion.transition.exit.duration: 400ms\n      motion.transition.exit.easing: linear\n\n  thing tail\n    geometry.size: 20\n    appearance.fill.color: #00FF00\n";
    let mut engine = start(source, "");
    engine.send(key(110.0, 1, "c", false));
    checked(&mut engine, 112.0);
    let child = checked(&mut engine, 162.0);
    assert!((alpha(&child, rgba(0x0000FF)) - 0.875).abs() < 0.0001);
    engine.send(key(210.0, 2, "h", false));
    checked(&mut engine, 212.0);
    let middle = checked(&mut engine, 262.0);
    assert!((alpha(&middle, rgba(0xFF0000)) - 0.5).abs() < 0.0001);
    let ended = checked(&mut engine, 312.0);
    assert!(!ended.schedule.vsync, "the absorbed child no longer owns a second physical deadline");
    let tail = engine.find("screens/app.dsn#app/tail").unwrap();
    assert_eq!(bounds(&engine, tail).y, 0.0);
    let quiet = checked(&mut engine, 322.0);
    assert!(quiet.frame.is_none() && !quiet.schedule.vsync);
}
#[test]
fn a_keyed_exit_batch_keeps_all_slots_before_its_surviving_tail_at_three_scales() {
    for scale in [32, 128, 512] {
        let source = format!(
            "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  state.local: {{ $show = true, $items: list<Item> = map(range({scale}), $i -> {{ id: \"i{{$i}}\" }}) }}\n  interaction.keyboard.key(\"h\"): set $show = false\n\n  thing row\n    structure.each: $items as $item\n    existence.mounted: $show\n    geometry.size.width: 100\n    geometry.size.height: 10\n    appearance.fill.color: #0000FF\n    motion.transition.exit.to: {{ existence.opacity: 0 }}\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n\n  thing tail\n    geometry.size: 20\n    appearance.fill.color: #00FF00\n"
        );
        let mut engine = start(&source, "type Item key id\n  id: text\n");
        let tail = engine.find("screens/app.dsn#app/tail").unwrap();
        assert_eq!(bounds(&engine, tail).y, f64::from(scale) * 10.0);
        engine.send(key(110.0, 1, "h", false));
        checked(&mut engine, 112.0);
        assert_eq!(
            bounds(&engine, tail).y,
            f64::from(scale) * 10.0,
            "scale{scale}: every old flow slot precedes tail"
        );
        let middle = checked(&mut engine, 162.0);
        assert!((alpha(&middle, rgba(0x0000FF)) - 0.5).abs() < 0.0001);
        let ended = checked(&mut engine, 212.0);
        assert_eq!(bounds(&engine, tail).y, 0.0);
        assert!(!ended.schedule.vsync);
    }
}
