//! Frozen effects use actual last-paint typed inputs and the ordinary effect renderer.
use super::package::MANIFEST;
use super::*;
fn checked(engine: &mut Engine, time: f64) -> TickOutput {
    let out = tick(engine, time);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    out
}
fn start(source: &str) -> Engine {
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    checked(&mut engine, 2.0);
    engine
}
fn source(visibility: &str, initial: &str, target: &str, extra: &str, child: &str) -> String {
    format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: vertical\n  state.local: {{ $show = true, $changed = false }}\n  interaction.keyboard.key(\"h\"): [set $show = false, set $changed = true]\n  interaction.keyboard.key(\"s\"): set $show = true\n\n  thing box\n    existence.{visibility}: $show\n    state.local: {{ $uid: text = uid() }}\n    geometry.size.width: 100\n    geometry.size.height: 60\n    appearance.fill.color: $changed ? #FF0000 : #0000FF\n{initial}    motion.transition.exit.to: {target}\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n{extra}\n    thing child\n      geometry.size: 20\n      appearance.fill.color: #FF9900\n{child}\n  thing after\n    geometry.size: 20\n    appearance.fill.color: #00FF00\n"
    )
}
fn rect(out: &TickOutput, color: Rgba8) -> desen_frame::RectPart {
    frame_parts(out)
        .into_iter()
        .find_map(|part| match part {
            PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(color)) => Some(rect),
            _ => None,
        })
        .expect("actual frozen rectangle")
}
fn layer_with<'a>(
    layer: &'a desen_frame::Layer,
    test: &impl Fn(&desen_frame::Layer) -> bool,
) -> Option<&'a desen_frame::Layer> {
    if test(layer) {
        return Some(layer);
    }
    layer.parts.iter().find_map(|part| match &part.kind {
        PartKind::Layer(child) => layer_with(child, test),
        _ => None,
    })
}
fn filter(out: &TickOutput, kind: desen_frame::FilterKind) -> f32 {
    let frame = out.frame.as_ref().expect("actual effect frame");
    let layer = layer_with(&frame.root, &|layer| layer.filters.iter().any(|filter| filter.kind == kind))
        .expect("actual filtered layer");
    layer.filters.iter().find(|filter| filter.kind == kind).unwrap().amount
}
#[test]
fn a_frozen_empty_shadow_list_fades_into_a_ring_without_changing_child_spans() {
    let source = source(
        "mounted",
        "",
        "{ appearance.effect.shadow: [{ x: 10, y: 20, blur: 4, spread: 2, color: #000000, inset: false }] }",
        "",
        "      appearance.effect.shadow: [{ x: 3, y: 0, blur: 0, spread: 1, color: #FF0000, inset: false }]\n",
    );
    let mut engine = start(&source);
    engine.send(key(110.0, 1, "h", false));
    checked(&mut engine, 112.0);
    let middle = checked(&mut engine, 162.0);
    let root = rect(&middle, rgba(0x0000FF));
    assert_eq!(root.shadows.len(), 1);
    assert_eq!(root.shadows[0].color.a, 128);
    assert_eq!(root.shadows[0].x, 10.0);
    let child = rect(&middle, rgba(0xFF9900));
    assert_eq!(child.bounds.width, 20.0);
    assert_eq!(child.shadows.len(), 1);
    assert_eq!(child.shadows[0].color, rgba(0xFF0000));
    assert_eq!(child.shadows[0].x, 3.0);
    assert_eq!(engine.find("screens/app.dsn#app/box"), None);
    assert!(!checked(&mut engine, 212.0).schedule.vsync);
}
#[test]
fn frozen_filter_amounts_interpolate_while_the_child_keeps_its_own_filter_span() {
    let source = source(
        "mounted",
        "    appearance.effect.filter: [{ kind: brightness, amount: 1 }]\n",
        "{ appearance.effect.filter: [{ kind: brightness, amount: 3 }] }",
        "",
        "      appearance.effect.filter: [{ kind: contrast, amount: 4 }]\n",
    );
    let mut engine = start(&source);
    engine.send(key(110.0, 1, "h", false));
    checked(&mut engine, 112.0);
    let middle = checked(&mut engine, 162.0);
    assert_eq!(filter(&middle, desen_frame::FilterKind::Brightness), 2.0);
    assert_eq!(filter(&middle, desen_frame::FilterKind::Contrast), 4.0);
    assert_eq!(rect(&middle, rgba(0x0000FF)).bounds.width, 100.0);
    assert!(!checked(&mut engine, 212.0).schedule.vsync);
}
#[test]
fn a_discrete_filter_list_switches_when_the_real_delay_ends_then_waits_quietly() {
    let source = source(
        "mounted",
        "",
        "{ appearance.effect.filter: [{ kind: brightness, amount: 2 }] }",
        "    motion.transition.exit.delay: 20ms\n",
        "",
    );
    let mut engine = start(&source);
    engine.send(key(110.0, 1, "h", false));
    let first = checked(&mut engine, 112.0);
    assert!(!first.schedule.vsync);
    assert_eq!(first.schedule.due, Some(132.0));
    let switched = checked(&mut engine, 132.0);
    assert_eq!(filter(&switched, desen_frame::FilterKind::Brightness), 2.0);
    assert!(!switched.schedule.vsync);
    assert_eq!(switched.schedule.due, Some(232.0));
    let waiting = checked(&mut engine, 152.0);
    assert!(waiting.frame.is_none() && !waiting.schedule.vsync);
    assert_eq!(waiting.schedule.due, Some(232.0));
    let after = engine.find("screens/app.dsn#app/after").unwrap();
    assert_eq!(bounds(&engine, after).y, 60.0);
    let ended = checked(&mut engine, 232.0);
    assert_eq!(bounds(&engine, after).y, 0.0);
    assert!(!ended.schedule.vsync && ended.schedule.due.is_none());
}
#[test]
fn frozen_blur_uses_the_last_painted_value_and_blend_switches_at_motion_start() {
    let source = source(
        "mounted",
        "    appearance.effect.blur: 2\n",
        "{ appearance.effect.blur: 10, appearance.effect.blend: multiply }",
        "",
        "",
    );
    let mut engine = start(&source);
    engine.send(key(110.0, 1, "h", false));
    let first = checked(&mut engine, 112.0);
    let frame = first.frame.as_ref().expect("blend changes at the actual first exit frame");
    let layer = layer_with(&frame.root, &|layer| layer.blend == desen_frame::Blend::Multiply)
        .expect("multiply switched at start");
    assert_eq!(layer.blur, 2.0);
    let middle = checked(&mut engine, 162.0);
    let frame = middle.frame.as_ref().unwrap();
    let layer = layer_with(&frame.root, &|layer| layer.blend == desen_frame::Blend::Multiply).unwrap();
    assert_eq!(layer.blur, 6.0);
    assert_eq!(rect(&middle, rgba(0x0000FF)).bounds.width, 100.0);
    assert!(!checked(&mut engine, 212.0).schedule.vsync);
}
#[test]
fn hidden_effect_return_uses_its_current_typed_value_and_preserves_the_mounted_source() {
    let source = source("visible", "", "{ appearance.effect.blur: 10 }", "", "");
    let mut engine = start(&source);
    let name = "screens/app.dsn#app/box";
    let id = engine.find(name);
    let uid = engine.state(name, "uid");
    engine.send(key(110.0, 1, "h", false));
    checked(&mut engine, 112.0);
    let middle = checked(&mut engine, 162.0);
    let frame = middle.frame.as_ref().unwrap();
    assert_eq!(layer_with(&frame.root, &|layer| layer.blur > 0.0).unwrap().blur, 5.0);
    engine.send(key(170.0, 2, "s", false));
    let first = checked(&mut engine, 172.0);
    let frame = first.frame.as_ref().unwrap();
    assert_eq!(layer_with(&frame.root, &|layer| layer.blur > 0.0).unwrap().blur, 6.0);
    assert_eq!(engine.find(name), id);
    assert_eq!(engine.state(name, "uid"), uid);
    let middle = checked(&mut engine, 222.0);
    let frame = middle.frame.as_ref().unwrap();
    assert_eq!(layer_with(&frame.root, &|layer| layer.blur > 0.0).unwrap().blur, 3.0);
    assert!(!checked(&mut engine, 272.0).schedule.vsync);
}
