//! Direct movement of an anchor keeps the scroller's camera stable.

use super::*;

const SOURCE: &str = r#"page app

thing app
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: free
  scroll.scrollable: true
  scroll.axis: both
  scroll.pan.bounds: unbounded
  scroll.zoom.min: 2
  scroll.zoom.max: 2
  scroll.zoom.value: 2
  scroll.scrollbar.visibility: hidden
  interaction.focus.focusable: true
  accessibility.label: "Stage"
  state.local: { $position: any = { x: 20, y: 30 }, $start: any = { x: 0, y: 0 } }
  state.derived: { $node = { properties: { geometry.size.width: 40, geometry.size.height: 20 } } }
  interaction.keyboard.key("Enter"): set $position = { x: 100, y: 120 }
  manipulation.movable.axis: both
  manipulation.movable.start: set $start = $position
  manipulation.movable.move: set $position = { x: $start.x + event.offset(world).x, y: $start.y + event.offset(world).y }
  manipulation.movable.end: if event.cancelled then set $position = $start
  structure.screen: true

  thing board
    node: $node
    geometry.position.x: $position.x
    geometry.position.y: $position.y
    geometry.position.alignment: top-left
    structure.instance: block
"#;

fn loaded() -> Engine {
    let template = "thing block\n  structure.template: true\n  structure.parameters: { $node: any }\n  structure.spread: $node.properties\n";
    package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("pages/app.dsn", SOURCE.as_bytes()),
        ("templates/block.dsn", template.as_bytes()),
    ])
}

fn point(engine: &Engine) -> layout::Point {
    engine.bounds(engine.find("screens/app.dsn#app/board").unwrap()).unwrap().origin()
}

fn frame(engine: &mut Engine, t: f64) {
    let output = tick(engine, t);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
}

#[test]
fn movable_scroller_keeps_the_camera_for_move_release_and_cancel() {
    let mut engine = loaded();
    engine.send(press(4.0, 1, PointerPhase::Down, 50.0, 70.0));
    engine.send(press(5.0, 2, PointerPhase::Move, 90.0, 110.0));
    frame(&mut engine, 6.0);
    assert_eq!(point(&engine), layout::Point::new(80.0, 100.0));
    engine.send(press(7.0, 3, PointerPhase::Move, 90.0, 110.0));
    frame(&mut engine, 8.0);
    assert_eq!(point(&engine), layout::Point::new(80.0, 100.0));
    engine.send(press(9.0, 4, PointerPhase::Up, 110.0, 130.0));
    frame(&mut engine, 10.0);
    assert_eq!(point(&engine), layout::Point::new(100.0, 120.0));
    engine.send(press(11.0, 5, PointerPhase::Down, 110.0, 130.0));
    engine.send(press(12.0, 6, PointerPhase::Move, 150.0, 170.0));
    frame(&mut engine, 13.0);
    assert_eq!(point(&engine), layout::Point::new(140.0, 160.0));
    engine.send(key(14.0, 7, "Escape", false));
    frame(&mut engine, 15.0);
    assert_eq!(point(&engine), layout::Point::new(100.0, 120.0));
}

#[test]
fn movable_keyboard_keeps_the_camera_until_key_release_then_normal_anchoring_resumes() {
    let mut engine = loaded();
    engine.send(press(4.0, 1, PointerPhase::Down, 50.0, 70.0));
    engine.send(press(5.0, 2, PointerPhase::Up, 50.0, 70.0));
    engine.send(key(6.0, 3, "ArrowRight", false));
    frame(&mut engine, 7.0);
    assert_eq!(point(&engine), layout::Point::new(42.0, 60.0));
    let mut release = key(8.0, 4, "ArrowRight", false);
    if let MessageBody::Input(Input { kind: InputKind::Key(k), .. }) = &mut release.body {
        k.kind = desen_frame::KeyPhase::Up;
    }
    engine.send(release);
    frame(&mut engine, 9.0);
    assert_eq!(point(&engine), layout::Point::new(42.0, 60.0));
    engine.send(key(10.0, 5, "Enter", false));
    frame(&mut engine, 11.0);
    assert_eq!(point(&engine), layout::Point::new(42.0, 60.0), "ordinary data changes still anchor");
}

#[test]
fn movable_surface_keeps_descendant_scroller_cameras_through_cancellation() {
    let (root, _) = SOURCE.split_once("\n  thing board\n").unwrap();
    let source = format!(
        r#"{}

  thing nested
    geometry.size.width: 300
    geometry.size.height: 250
    layout.flow: free
    scroll.scrollable: true
    scroll.axis: both
    scroll.pan.bounds: unbounded
    scroll.zoom.min: 2
    scroll.zoom.max: 2
    scroll.zoom.value: 2
    scroll.scrollbar.visibility: hidden

    thing board
      geometry.size.width: 40
      geometry.size.height: 20
      geometry.position.x: $position.x
      geometry.position.y: $position.y
"#,
        root.replace("event.offset(world).x", "event.offset(world).x / 2")
            .replace("event.offset(world).y", "event.offset(world).y / 2")
    );
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("pages/app.dsn", source.as_bytes()),
    ]);
    let board = engine.find("screens/app.dsn#app/nested/board").unwrap();
    engine.send(press(4.0, 1, PointerPhase::Down, 90.0, 130.0));
    engine.send(press(5.0, 2, PointerPhase::Move, 130.0, 170.0));
    frame(&mut engine, 6.0);
    assert_eq!(engine.bounds(board).unwrap().origin(), layout::Point::new(120.0, 160.0));
    engine.send(press(7.0, 3, PointerPhase::Up, 150.0, 190.0));
    frame(&mut engine, 8.0);
    assert_eq!(engine.bounds(board).unwrap().origin(), layout::Point::new(140.0, 180.0));
    engine.send(press(9.0, 4, PointerPhase::Down, 150.0, 190.0));
    engine.send(press(10.0, 5, PointerPhase::Move, 190.0, 230.0));
    frame(&mut engine, 11.0);
    assert_eq!(engine.bounds(board).unwrap().origin(), layout::Point::new(180.0, 220.0));
    engine.send(key(12.0, 6, "Escape", false));
    frame(&mut engine, 13.0);
    frame(&mut engine, 14.0);
    assert_eq!(engine.bounds(board).unwrap().origin(), layout::Point::new(140.0, 180.0));
}
