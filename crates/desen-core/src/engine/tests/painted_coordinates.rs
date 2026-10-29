//! Physical payload/selection/caret/semantics consume the last painted frame.
//! Settled geometry and pointer readouts remain separate (06 §4.2).
use super::package::MANIFEST;
use super::*;
fn coordinate_engine(source: &str) -> (Engine, TickOutput) {
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, 2.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    (engine, out)
}
fn number_state(engine: &mut Engine, key: &str) -> Value {
    engine.state("screens/app.dsn#app", key).unwrap()
}
const MOVING: &str = "    geometry.position.x: 100\n    geometry.position.y: 100\n    geometry.size.width: 120\n    geometry.size.height: 80\n    motion.timeline: progress\n    motion.timeline.progress.value: 0.5\n    motion.animation.from: { geometry.position.x: 20, geometry.position.y: 20 }\n    motion.animation.to: { geometry.position.x: 60, geometry.position.y: 60 }\n    motion.animation.easing: linear\n";
#[test]
fn payload_local_and_thing_points_use_paint_while_pointer_readouts_stay_settled() {
    let source = format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: {{ $local = 0, $target = 0, $world = 0, $readout: desen::Point? }}\n\n  thing panel\n{MOVING}\n    thing child\n      geometry.position.x: 10\n      geometry.position.y: 5\n      geometry.size.width: 30\n      geometry.size.height: 20\n      interaction.pointer.click: [set $local = event.position(local).y, set $target = event.position(@panel).y, set $world = event.position(world).y, set $readout = self.interaction.pointer.position(local)]\n"
    );
    let (mut engine, _) = coordinate_engine(&source);
    click(&mut engine, 10.0, 1, 52.0, 47.0);
    let out = tick(&mut engine, 12.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(number_state(&mut engine, "local"), n(2.0));
    assert_eq!(number_state(&mut engine, "target"), n(7.0));
    assert_eq!(number_state(&mut engine, "world"), n(47.0));
    assert_eq!(number_state(&mut engine, "readout"), pipeline::point_value(-58.0, -58.0));
}
#[test]
fn a_moving_scroller_world_uses_its_painted_origin_and_actual_camera() {
    let source = format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: {{ $world = 0, $local = 0, $fixed = 0 }}\n\n  thing panel\n{MOVING}    layout.flow: free\n    scroll.scrollable: true\n    scroll.axis: vertical\n    scroll.offset: {{ x: 0, y: 10 }}\n\n    thing child\n      geometry.position.y: 20\n      geometry.size.width: 40\n      geometry.size.height: 20\n      interaction.pointer.click: [set $world = event.position(world).y, set $local = event.position(@panel).y]\n\n    thing extent\n      geometry.position.y: 200\n      geometry.size.width: 10\n      geometry.size.height: 10\n\n    thing pinned\n      geometry.position: fixed\n      geometry.position.x: 200\n      geometry.position.y: 10\n      geometry.size.width: 20\n      geometry.size.height: 20\n      interaction.pointer.click: set $fixed = event.position(local).y\n"
    );
    let (mut engine, _) = coordinate_engine(&source);
    click(&mut engine, 10.0, 1, 45.0, 52.0);
    let out = tick(&mut engine, 12.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    assert_eq!(number_state(&mut engine, "world"), n(22.0));
    assert_eq!(number_state(&mut engine, "local"), n(12.0));
    click(&mut engine, 20.0, 3, 205.0, 13.0);
    tick(&mut engine, 22.0);
    assert_eq!(number_state(&mut engine, "fixed"), n(3.0));
}
#[test]
fn semantics_bounds_match_the_painted_box_while_settled_width_is_unchanged() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n\n  thing button\n    geometry.size.width: 300\n    geometry.size.height: 40\n    accessibility.role: button\n    accessibility.label: \"Resize\"\n    motion.timeline: progress\n    motion.timeline.progress.value: 0.5\n    motion.animation.from: { geometry.size.width: 100 }\n    motion.animation.to: { geometry.size.width: 200 }\n    motion.animation.easing: linear\n";
    let (engine, out) = coordinate_engine(source);
    let semantics = out.semantics.expect("actual first semantics diff");
    let button = semantics.add.iter().find(|node| node.name == "Resize").expect("authored button");
    assert_eq!(button.bounds.width, 150.0);
    let thing = engine.find("screens/app.dsn#app/button").unwrap();
    assert_eq!(bounds(&engine, thing).width, 300.0);
}
#[test]
fn text_input_session_caret_follows_the_painted_chain_without_changing_its_readout() {
    let source = format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n\n  thing panel\n{MOVING}\n    thing field\n      geometry.position.y: 5\n      geometry.size.width: 100\n      geometry.size.height: 40\n      input.type: line\n      input.value: \"abc\"\n      content.text.font: mono\n      content.text.size: 12\n"
    );
    let (mut engine, _) = coordinate_engine(&source);
    click(&mut engine, 10.0, 1, 45.0, 55.0);
    let out = tick(&mut engine, 12.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    let session = out
        .requests
        .iter()
        .find_map(|request| match request {
            Request::TextInput(session) => Some(session),
            _ => None,
        })
        .expect("input session at the painted field");
    let (thing, local) = engine.pipeline.live.caret.expect("actual local caret");
    let settled = engine
        .pipeline
        .geometry()
        .convert_rect(thing, local, scene::Space::Local, scene::Space::Viewport)
        .unwrap();
    assert!((f64::from(session.caret.y) - (settled.y - 60.0)).abs() < 0.001);
    assert!((f64::from(session.caret.x) - (settled.x - 60.0)).abs() < 0.001);
}
#[test]
fn resize_edge_detection_uses_the_painted_width_not_the_resolved_width() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n\n  thing panel\n    geometry.size.width: 300\n    geometry.size.height: 40\n    manipulation.resizable.axis: horizontal\n    manipulation.resizable.hit-size: 8\n    motion.timeline: progress\n    motion.timeline.progress.value: 0.5\n    motion.animation.from: { geometry.size.width: 100 }\n    motion.animation.to: { geometry.size.width: 200 }\n    motion.animation.easing: linear\n";
    let (mut engine, _) = coordinate_engine(source);
    engine.send(pointer(10.0, 1, PointerPhase::Move, 150.0, 20.0));
    let out = tick(&mut engine, 12.0);
    assert!(
        out.requests.iter().any(|request| matches!(
            request,
            Request::Cursor { kind: desen_frame::Cursor::ResizeHorizontal, .. }
        )),
        "physical right edge follows width150: {:?}",
        out.requests
    );
    let panel = engine.find("screens/app.dsn#app/panel").unwrap();
    assert_eq!(bounds(&engine, panel).width, 300.0);
}
