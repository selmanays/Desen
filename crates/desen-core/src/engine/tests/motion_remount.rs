//! A new source lifetime takes only the current painted values of matching enter keys.
use super::package::MANIFEST;
use super::*;
fn start(source: &str, types: &str) -> Engine {
    let mut files = vec![("package.dsn", MANIFEST), ("screens/app.dsn", source)];
    if !types.is_empty() {
        files.push(("types.dsn", types));
    }
    let package = crate::compile::tests::package_of(&files);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    checked(&mut engine, 2.0);
    checked(&mut engine, 102.0);
    engine
}
fn checked(engine: &mut Engine, time: f64) -> TickOutput {
    let out = tick(engine, time);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    out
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
fn near(actual: f32, expected: f32) {
    assert!((actual - expected).abs() < 0.0001, "{actual} != {expected}");
}
fn width(out: &TickOutput, color: Rgba8) -> f32 {
    frame_parts(out)
        .into_iter()
        .find_map(|part| match part {
            PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(color)) => Some(rect.bounds.width),
            _ => None,
        })
        .expect("actual authored or frozen rectangle")
}
fn source(extra: &str, enter: &str, exit: &str) -> String {
    format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  state.local: {{ $shown = true, $red = false, $wide = false, $created = 0, $destroyed = 0 }}\n  interaction.keyboard.key(\"h\"): set $shown = false\n  interaction.keyboard.key(\"r\"): [set $shown = true, set $red = true, set $wide = true]\n{extra}\n  thing box\n    existence.mounted: $shown\n    state.local: {{ $uid: text = uid(), $fresh = 0 }}\n    lifecycle.create: increment $created\n    lifecycle.destroy: increment $destroyed\n    interaction.keyboard.key(\"m\"): set $fresh = 7\n    geometry.size.width: $wide ? 200 : 100\n    geometry.size.height: 60\n    appearance.fill.color: $red ? #FF0000 : #0000FF\n    motion.transition.enter.from: {enter}\n    motion.transition.enter.duration: 100ms\n    motion.transition.enter.easing: linear\n    motion.transition.exit.to: {exit}\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n\n    thing child\n      geometry.size: 20\n      appearance.fill.color: #FF9900\n\n  thing after\n    geometry.size: 20\n    appearance.fill.color: #00FF00\n"
    )
}
#[test]
fn remount_matches_actual_identity_but_never_transplants_old_source_state() {
    let source = source("", "{ existence.opacity: 0 }", "{ existence.opacity: 0 }");
    let mut engine = start(&source, "");
    let name = "screens/app.dsn#app/box";
    let old = engine.find(name).unwrap();
    let old_uid = engine.state(name, "uid");
    // The root's state remains alive while the box gets a genuinely new mounting.
    engine.send(key(110.0, 1, "h", false));
    checked(&mut engine, 112.0);
    near(alpha(&checked(&mut engine, 162.0), rgba(0x0000FF)), 0.5);
    assert_eq!(engine.find(name), None);
    assert_eq!(engine.state("screens/app.dsn#app", "destroyed"), Some(n(1.0)));
    engine.send(key(170.0, 2, "r", false));
    let first = checked(&mut engine, 172.0);
    near(alpha(&first, rgba(0xFF0000)), 0.4);
    assert_ne!(engine.find(name), Some(old));
    assert_ne!(engine.state(name, "uid"), old_uid);
    assert_eq!(engine.state(name, "fresh"), Some(n(0.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "created"), Some(n(2.0)));
    near(alpha(&checked(&mut engine, 222.0), rgba(0xFF0000)), 0.7);
    let id = engine.find(name).unwrap();
    let geometry = engine.pipeline.geometry();
    assert_eq!(engine.program.leaf(&geometry, id, crate::leaf!("existence.opacity")), n(1.0));
    assert!(!checked(&mut engine, 272.0).schedule.vsync);
}
#[test]
fn keyed_remount_matches_its_key_and_leaves_the_unchanged_copy_lifetime_intact() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  state.local: { $show = true, $items: list<Item> = [{ id: \"a\" }, { id: \"b\" }] }\n  interaction.keyboard.key(\"h\"): set $show = false\n  interaction.keyboard.key(\"r\"): set $show = true\n\n  thing row\n    structure.each: ($show ? $items : [$items[1]]) as $item\n    state.local: { $uid: text = uid() }\n    geometry.size: 40\n    appearance.fill.color: $item.id == \"a\" ? #0000FF : #00FF00\n    motion.transition.enter.from: { existence.opacity: 0 }\n    motion.transition.enter.duration: 100ms\n    motion.transition.enter.easing: linear\n    motion.transition.exit.to: { existence.opacity: 0 }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n";
    let mut engine = start(source, "type Item key id\n  id: text\n");
    let a = "screens/app.dsn#app/row[\"a\"]";
    let b = "screens/app.dsn#app/row[\"b\"]";
    let old_a = engine.state(a, "uid");
    let old_b = engine.state(b, "uid");
    let b_id = engine.find(b);
    engine.send(key(110.0, 1, "h", false));
    checked(&mut engine, 112.0);
    near(alpha(&checked(&mut engine, 162.0), rgba(0x0000FF)), 0.5);
    engine.send(key(170.0, 2, "r", false));
    near(alpha(&checked(&mut engine, 172.0), rgba(0x0000FF)), 0.4);
    assert_ne!(engine.state(a, "uid"), old_a);
    assert_eq!(engine.state(b, "uid"), old_b);
    assert_eq!(engine.find(b), b_id);
    near(alpha(&checked(&mut engine, 222.0), rgba(0x0000FF)), 0.7);
    assert!(!checked(&mut engine, 272.0).schedule.vsync);
}
#[test]
fn remount_frame_handoff_waits_for_the_new_actual_settled_target_and_never_scales_children() {
    let source = source("", "{ geometry.size.width: 0 }", "{ geometry.size.width: 0 }");
    let mut engine = start(&source, "");
    engine.send(key(110.0, 1, "h", false));
    checked(&mut engine, 112.0);
    near(width(&checked(&mut engine, 162.0), rgba(0x0000FF)), 50.0);
    engine.send(key(170.0, 2, "r", false));
    let first = checked(&mut engine, 172.0);
    near(width(&first, rgba(0xFF0000)), 40.0);
    near(width(&first, rgba(0xFF9900)), 20.0);
    let id = engine.find("screens/app.dsn#app/box").unwrap();
    assert_eq!(bounds(&engine, id).width, 200.0);
    near(width(&checked(&mut engine, 222.0), rgba(0xFF0000)), 120.0);
    assert!(!checked(&mut engine, 272.0).schedule.vsync);
}
#[test]
fn remount_only_hands_off_the_intersection_with_the_new_enter_keys() {
    let source =
        source("", "{ existence.opacity: 0 }", "{ existence.opacity: 0, appearance.fill.color: #00FF00 }");
    let mut engine = start(&source, "");
    engine.send(key(110.0, 1, "h", false));
    checked(&mut engine, 112.0);
    let middle = checked(&mut engine, 162.0);
    near(alpha(&middle, Rgba8::new(0, 128, 128, 255)), 0.5);
    engine.send(key(170.0, 2, "r", false));
    let first = checked(&mut engine, 172.0);
    near(alpha(&first, rgba(0xFF0000)), 0.4);
    assert!(frame_parts(&first).iter().all(|part|!matches!(part,PartKind::Rect(rect)if rect.fill.as_ref().is_some_and(|paint|matches!(paint,FramePaint::Solid(color)if color.r==0&&color.b>0&&color.g>0)))),"the new source's color is immediate because enter does not name it");
}
#[test]
fn delayed_first_frame_keeps_the_actual_mount_time_separate_from_its_start_timestamp() {
    for (mount_at, from) in [(170.0, 0.5), (250.0, 0.0)] {
        let source = source("", "{ existence.opacity: 0 }", "{ existence.opacity: 0.5 }");
        let mut engine = start(&source, "");
        engine.send(key(110.0, 1, "h", false));
        checked(&mut engine, 112.0);
        near(alpha(&checked(&mut engine, 162.0), rgba(0x0000FF)), 0.75);
        engine.send(key(mount_at, 2, "r", false));
        let first = checked(&mut engine, 372.0);
        near(alpha(&first, rgba(0xFF0000)), from);
        near(alpha(&checked(&mut engine, 422.0), rgba(0xFF0000)), (from + 1.0) * 0.5);
        assert!(!checked(&mut engine, 472.0).schedule.vsync);
    }
}
#[test]
fn a_real_mount_then_unmount_before_paint_still_cancels_the_old_identity_ghost() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  state.local: { $stage = 0, $created = 0, $destroyed = 0 }\n  interaction.keyboard.key(\"h\"): set $stage = 1\n  interaction.keyboard.key(\"r\"): set $stage = 2\n  logic.when($stage == 2): set $stage = 3\n\n  thing box\n    existence.mounted: $stage == 0 or $stage == 2\n    lifecycle.create: increment $created\n    lifecycle.destroy: increment $destroyed\n    geometry.size.width: 100\n    geometry.size.height: 60\n    appearance.fill.color: #0000FF\n    motion.transition.exit.to: { existence.opacity: 0 }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n\n  thing after\n    geometry.size: 20\n    appearance.fill.color: #00FF00\n";
    let mut engine = start(source, "");
    engine.send(key(110.0, 1, "h", false));
    checked(&mut engine, 112.0);
    near(alpha(&checked(&mut engine, 162.0), rgba(0x0000FF)), 0.5);
    engine.send(key(170.0, 2, "r", false));
    let out = checked(&mut engine, 172.0);
    assert_eq!(engine.state("screens/app.dsn#app", "created"), Some(n(2.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "destroyed"), Some(n(2.0)));
    assert_eq!(engine.find("screens/app.dsn#app/box"), None);
    let after = engine.find("screens/app.dsn#app/after").unwrap();
    assert_eq!(bounds(&engine, after).y, 0.0);
    assert!(!out.schedule.vsync);
    near(alpha(&out, rgba(0x0000FF)), 0.0);
}
