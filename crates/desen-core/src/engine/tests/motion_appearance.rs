//! Paint-only appearance is prepared at real geometry convergence, not late.
use super::package::MANIFEST;
use super::*;
fn appearance_engine(extra: &str) -> (Engine, TickOutput) {
    let source = format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n\n  thing box\n    geometry.size.width: 80\n    geometry.size.height: 40\n    appearance.fill.color: #0000FF\n{extra}"
    );
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", &source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, 2.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    (engine, out)
}
fn blue_alpha(out: &TickOutput) -> f32 {
    fn visit(layer: &desen_frame::Layer, parent: f32) -> f32 {
        let opacity = parent * layer.opacity;
        layer
            .parts
            .iter()
            .map(|part| match &part.kind {
                PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(rgba(0x0000FF))) => opacity,
                PartKind::Layer(layer) => visit(layer, opacity),
                _ => 0.0,
            })
            .fold(0.0, f32::max)
    }
    out.frame.as_ref().map_or(0.0, |frame| visit(&frame.root, 1.0))
}
#[test]
fn an_unassigned_paint_only_enter_starts_in_the_first_actual_frame() {
    let (mut engine, first) = appearance_engine(
        "    motion.transition.enter.from: { existence.opacity: 0 }\n    motion.transition.enter.duration: 100ms\n    motion.transition.enter.easing: linear\n",
    );
    assert_eq!(
        blue_alpha(&first),
        0.0,
        "the first actual frame uses enter.from, never a resolved-value flash"
    );
    assert!(first.schedule.vsync);
    let middle = tick(&mut engine, 52.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    assert!((blue_alpha(&middle) - 0.5).abs() < 0.0001);
    let id = engine.find("screens/app.dsn#app/box").unwrap();
    let geometry = engine.pipeline.geometry();
    assert_eq!(engine.program.leaf(&geometry, id, crate::leaf!("existence.opacity")), n(1.0));
    assert!(!tick(&mut engine, 102.0).schedule.vsync);
}
#[test]
fn a_computed_enter_map_uses_actual_settled_geometry_before_first_paint() {
    let (mut engine, first) = appearance_engine(
        "    motion.transition.enter.from: self.geometry.space.bounds(local).width > 0 ? { existence.opacity: 0 } : {}\n    motion.transition.enter.duration: 100ms\n    motion.transition.enter.easing: linear\n",
    );
    assert_eq!(blue_alpha(&first), 0.0);
    assert!(first.schedule.vsync);
    let id = engine.find("screens/app.dsn#app/box").unwrap();
    assert_eq!(bounds(&engine, id).width, 80.0);
    let middle = tick(&mut engine, 52.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    assert!((blue_alpha(&middle) - 0.5).abs() < 0.0001);
}
#[test]
fn a_paint_only_change_transition_keeps_its_actual_first_layout_baseline() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $red = false }\n  interaction.keyboard.key(\"c\"): set $red = true\n\n  thing box\n    geometry.size.width: 80\n    geometry.size.height: 40\n    appearance.fill.color: $red ? #FF0000 : #0000FF\n    motion.transition.properties: [appearance.fill.color]\n    motion.transition.duration: 100ms\n    motion.transition.easing: linear\n";
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    engine.send(key(10.0, 1, "c", false));
    tick(&mut engine, 12.0);
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    assert!(frame_parts(&middle).iter().any(|part|matches!(part,PartKind::Rect(rect)if rect.fill==Some(FramePaint::Solid(Rgba8::new(128,0,128,255))))),"the actual initial blue value transitions through purple");
    let id = engine.find("screens/app.dsn#app/box").unwrap();
    let geometry = engine.pipeline.geometry();
    assert_eq!(
        engine.program.leaf(&geometry, id, crate::leaf!("appearance.fill.color")),
        Value::Color(crate::value::Color { r: 255, g: 0, b: 0, a: 255 })
    );
}
