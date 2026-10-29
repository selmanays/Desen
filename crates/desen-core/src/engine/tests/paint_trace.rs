//! A newly consumed paint branch completes the existing retained record.
use super::package::MANIFEST;
use super::*;
use crate::engine::pipeline::View;
use crate::layout::{Direction, Size as LayoutSize};
const SOURCE: &str = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $label = \"\", $show = true, $edges = 0 }\n  interaction.keyboard.key(\"t\"): set $label = \"New text\"\n  interaction.keyboard.key(\"h\"): set $show = false\n  logic.when($label, changes): increment $edges\n\n  thing box\n    existence.mounted: $show\n    state.local: { $uid: text = uid() }\n    geometry.size.width: 100\n    geometry.size.height: 60\n    appearance.fill.color: #0000FF\n    content.text.value: $label\n";
fn checked(engine: &mut Engine, time: f64) -> TickOutput {
    let out = tick(engine, time);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    out
}
fn start(extra: &str) -> Engine {
    let source = format!("{SOURCE}{extra}");
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", &source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    checked(&mut engine, 2.0);
    engine
}
#[test]
fn adding_text_completes_the_actual_paint_trace_so_the_next_draw_reads_no_leaf_again() {
    let mut engine = start("");
    let name = "screens/app.dsn#app/box";
    let id = engine.find(name);
    let uid = engine.state(name, "uid");
    engine.send(key(10.0, 1, "t", false));
    let shown = checked(&mut engine, 12.0);
    assert!(
        frame_parts(&shown).iter().any(|part| matches!(part, PartKind::Text(_))),
        "the new text branch was actually painted"
    );
    assert_eq!(engine.state("screens/app.dsn#app", "edges"), Some(n(1.0)));
    let view = View { viewport: LayoutSize::new(400.0, 300.0), density: 1.0, direction: Direction::Ltr };
    crate::engine::draw::take_paint_reads();
    let quiet = engine.pipeline.draw(engine.program.as_scene(), &view, 14.0, None);
    let reads = crate::engine::draw::take_paint_reads();
    assert!(quiet.is_none(), "the retained Frame has no visual change");
    assert_eq!(reads, 0, "a real partial replay completes rather than discarding the record");
    assert_eq!(engine.find(name), id);
    assert_eq!(engine.state(name, "uid"), uid);
    assert_eq!(engine.state("screens/app.dsn#app", "edges"), Some(n(1.0)));
}
#[test]
fn an_exit_immediately_after_first_text_paint_keeps_the_actual_typed_shadow_input() {
    let extra = "    motion.transition.exit.to: { appearance.effect.shadow: [{ x: 0, y: 0, blur: 0, spread: 2, color: #000000, inset: false }] }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n";
    let mut engine = start(extra);
    engine.send(key(10.0, 1, "t", false));
    let shown = checked(&mut engine, 12.0);
    assert!(frame_parts(&shown).iter().any(|part| matches!(part, PartKind::Text(_))));
    engine.send(key(20.0, 2, "h", false));
    checked(&mut engine, 22.0);
    let middle = checked(&mut engine, 72.0);
    let root = frame_parts(&middle)
        .into_iter()
        .find_map(|part| match part {
            PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(rgba(0x0000FF))) => Some(rect),
            _ => None,
        })
        .expect("actual frozen blue box");
    assert_eq!(root.shadows.len(), 1);
    assert_eq!(root.shadows[0].color.a, 128);
    assert!(
        frame_parts(&middle).iter().any(|part| matches!(part, PartKind::Text(_))),
        "the newly painted text stays frozen with the same subtree"
    );
    assert_eq!(engine.find("screens/app.dsn#app/box"), None);
    assert_eq!(engine.state("screens/app.dsn#app", "edges"), Some(n(1.0)));
    assert!(!checked(&mut engine, 122.0).schedule.vsync);
}
