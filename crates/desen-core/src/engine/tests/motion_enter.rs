//! Enter is actual appearance of an ordinary child, with source untouched.
use super::package::MANIFEST;
use super::*;
fn enter_engine(source: &str) -> (Engine, TickOutput) {
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, 2.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    (engine, out)
}
fn paint_alpha(layer: &Layer, inherited: f32) -> f32 {
    let alpha = inherited * layer.opacity;
    layer
        .parts
        .iter()
        .map(|part| match &part.kind {
            PartKind::Layer(layer) => paint_alpha(layer, alpha),
            PartKind::Rect(rect) => match &rect.fill {
                Some(FramePaint::Solid(color)) => alpha * f32::from(color.a) / 255.0,
                _ => 0.0,
            },
            _ => 0.0,
        })
        .fold(0.0, f32::max)
}
fn enter_alpha(out: &TickOutput) -> f32 {
    paint_alpha(&out.frame.as_ref().expect("an actual changed frame").root, 1.0)
}
#[test]
fn an_unassigned_opacity_enter_uses_its_map_and_keeps_self_resolved() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  motion.transition.enter.from: { existence.opacity: 0 }\n  motion.transition.enter.duration: 100ms\n  motion.transition.enter.easing: linear\n\n  thing dot\n    geometry.size.width: 40\n    geometry.size.height: 40\n    appearance.fill.color: #0000FF\n    state.derived: { $opacity = self.existence.opacity }\n    motion.transition.enter.from: { existence.opacity: 0 }\n    motion.transition.enter.duration: 100ms\n    motion.transition.enter.easing: linear\n";
    let (mut engine, first) = enter_engine(source);
    assert_eq!(enter_alpha(&first), 0.0);
    assert!(first.schedule.vsync);
    assert_eq!(engine.state("screens/app.dsn#app/dot", "opacity"), Some(n(1.0)));
    assert_eq!(enter_alpha(&tick(&mut engine, 52.0)), 0.5);
    let end = tick(&mut engine, 102.0);
    assert_eq!(enter_alpha(&end), 1.0);
    assert!(!end.schedule.vsync);
}
#[test]
fn enter_delay_holds_the_authored_from_until_the_real_deadline() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n\n  thing dot\n    geometry.size.width: 40\n    geometry.size.height: 40\n    appearance.fill.color: #0000FF\n    motion.transition.enter.from: { geometry.transform.translate.x: 20 }\n    motion.transition.enter.duration: 100ms\n    motion.transition.enter.delay: 100ms\n    motion.transition.enter.easing: linear\n";
    let (mut engine, first) = enter_engine(source);
    let dot = engine.find("screens/app.dsn#app/dot").unwrap();
    assert_eq!(bounds(&engine, dot).x, 20.0);
    assert!(!first.schedule.vsync);
    assert_eq!(first.schedule.due, Some(102.0));
    let held = tick(&mut engine, 52.0);
    assert!(held.frame.is_none());
    assert_eq!(held.schedule.due, Some(102.0));
    tick(&mut engine, 102.0);
    assert_eq!(bounds(&engine, dot).x, 20.0);
    tick(&mut engine, 152.0);
    assert_eq!(bounds(&engine, dot).x, 10.0);
}
#[test]
fn becoming_effectively_visible_restarts_only_the_authored_enter_keys() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $shown = true }\n  interaction.pointer.click: toggle $shown\n\n  thing dot\n    geometry.size.width: 40\n    geometry.size.height: 40\n    appearance.fill.color: #0000FF\n    existence.visible: $shown\n    motion.transition.enter.from: { existence.opacity: 0 }\n    motion.transition.enter.duration: 100ms\n    motion.transition.enter.easing: linear\n";
    let (mut engine, first) = enter_engine(source);
    assert_eq!(enter_alpha(&first), 0.0);
    assert_eq!(enter_alpha(&tick(&mut engine, 102.0)), 1.0);
    click(&mut engine, 110.0, 1, 100.0, 100.0);
    let hidden = tick(&mut engine, 112.0);
    assert_eq!(enter_alpha(&hidden), 0.0);
    assert!(!hidden.schedule.vsync);
    click(&mut engine, 120.0, 3, 100.0, 100.0);
    let shown = tick(&mut engine, 122.0);
    assert!(shown.frame.is_none(), "enter begins from the already transparent hidden frame");
    assert!(shown.schedule.vsync);
    assert_eq!(enter_alpha(&tick(&mut engine, 172.0)), 0.5);
}
#[test]
fn frame_enter_uses_settled_bounds_without_resizing_its_child() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n\n  thing panel\n    geometry.size.width: 100\n    geometry.size.height: 40\n    appearance.fill.color: #0000FF\n    motion.transition.enter.from: { geometry.size.width: 0 }\n    motion.transition.enter.duration: 100ms\n    motion.transition.enter.easing: linear\n\n    thing child\n      geometry.size.width: 20\n      geometry.size.height: 20\n      appearance.fill.color: #FF0000\n";
    let (mut engine, first) = enter_engine(source);
    let panel = engine.find("screens/app.dsn#app/panel").unwrap();
    assert_eq!(bounds(&engine, panel).width, 100.0);
    let width = |out: &TickOutput, color: Rgba8| {
        frame_parts(out)
            .into_iter()
            .find_map(|part| match part {
                PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(color)) => {
                    Some(rect.bounds.width)
                }
                _ => None,
            })
            .unwrap_or(0.0)
    };
    assert_eq!(width(&first, rgba(0x0000FF)), 0.0);
    assert_eq!(width(&first, rgba(0xFF0000)), 20.0);
    let middle = tick(&mut engine, 52.0);
    assert_eq!(width(&middle, rgba(0x0000FF)), 50.0);
    assert_eq!(width(&middle, rgba(0xFF0000)), 20.0);
    assert_eq!(bounds(&engine, panel).width, 100.0);
}
