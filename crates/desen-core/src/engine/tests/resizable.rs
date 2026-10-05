//! A generic resize gesture reports geometry; ordinary design handlers write it.

use super::program::{Field, Payload, PayloadCall};
use super::*;

type Reports = Rc<RefCell<Vec<(&'static str, Payload)>>>;

fn fixture(axis: &str, locked: bool, width: f64, height: f64) -> (Rc<RefCell<Fake>>, Live, Reports) {
    let mut fake = Fake::default();
    fake.add(
        1,
        None,
        &[
            ("geometry.size.width", n(400.0)),
            ("geometry.size.height", n(300.0)),
            ("layout.flow", sym("free")),
        ],
    );
    fake.add(
        2,
        Some(1),
        &[
            ("geometry.size.width", n(width)),
            ("geometry.size.height", n(height)),
            ("geometry.position.x", n(50.0)),
            ("geometry.position.y", n(50.0)),
            ("manipulation.resizable.axis", sym(axis)),
            ("manipulation.resizable.hit-size", n(8.0)),
            ("manipulation.resizable.lock-aspect-ratio", Value::Boolean(locked)),
            ("interaction.focus.focusable", Value::Boolean(true)),
        ],
    );
    let fake = Rc::new(RefCell::new(fake));
    let live = Live::new(&fake);
    let reports: Reports = Rc::default();
    for path in
        ["manipulation.resizable.start", "manipulation.resizable.resize", "manipulation.resizable.end"]
    {
        let reports = reports.clone();
        live.on(
            2,
            path,
            Box::new(move |_, payload| {
                reports.borrow_mut().push((path, payload.clone()));
                false
            }),
        );
    }
    (fake, live, reports)
}

fn launched(live: Live, density: f64) -> Engine {
    let mut engine = Engine::with_program(Box::new(live));
    let mut message = launch(1.0, 400.0, 300.0);
    if let MessageBody::Launch(launch) = &mut message.body {
        launch.environment.density = density;
    }
    engine.send(message);
    assert!(tick(&mut engine, 2.0).diagnostics.is_empty());
    engine
}

fn field(payload: &Payload, name: &str) -> Value {
    payload
        .fields
        .as_ref()
        .unwrap()
        .iter()
        .find_map(|(key, field)| {
            if &**key == name
                && let Field::Value(value) = field
            {
                Some(value.clone())
            } else {
                None
            }
        })
        .unwrap()
}

fn offset(payload: &Payload) -> (f64, f64) {
    let call = payload.calls.iter().find(|(name, _)| &**name == "offset").unwrap().1;
    let PayloadCall::Delta { from, to } = call else { panic!("a vector") };
    (to.0 - from.0, to.1 - from.1)
}

fn drag(engine: &mut Engine, start: (f32, f32), end: (f32, f32)) -> TickOutput {
    engine.send(press(3.0, 1, PointerPhase::Down, start.0, start.1));
    engine.send(press(4.0, 2, PointerPhase::Move, end.0, end.1));
    tick(engine, 5.0)
}

#[test]
fn resizable_reports_every_zone_without_writing_geometry_and_clamps_crossing() {
    for (name, start, movement) in [
        ("left", (50.0, 90.0), (-20.0, 9.0)),
        ("right", (150.0, 90.0), (20.0, 9.0)),
        ("top", (100.0, 50.0), (9.0, -20.0)),
        ("bottom", (100.0, 130.0), (9.0, 20.0)),
        ("top-left", (50.0, 50.0), (-20.0, -10.0)),
        ("top-right", (150.0, 50.0), (20.0, -10.0)),
        ("bottom-left", (50.0, 130.0), (-20.0, 10.0)),
        ("bottom-right", (150.0, 130.0), (20.0, 10.0)),
    ] {
        let (fake, live, reports) = fixture("both", false, 100.0, 80.0);
        let mut engine = launched(live, 1.0);
        let output = drag(&mut engine, start, (start.0 + movement.0, start.1 + movement.1));
        assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
        let events = reports.borrow();
        assert_eq!(events.len(), 2, "{name}");
        assert_eq!(field(&events[0].1, "zone"), sym(name));
        let expected = match name {
            "left" | "right" => (f64::from(movement.0), 0.0),
            "top" | "bottom" => (0.0, f64::from(movement.1)),
            _ => (f64::from(movement.0), f64::from(movement.1)),
        };
        assert_eq!(offset(&events[1].1), expected, "{name}");
        assert_eq!(fake.borrow().leaf(2, "geometry.size.width"), Some(n(100.0)));
        drop(events);
        engine.send(press(6.0, 3, PointerPhase::Up, start.0 + movement.0, start.1 + movement.1));
        tick(&mut engine, 7.0);
        assert_eq!(field(&reports.borrow().last().unwrap().1, "cancelled"), Value::Boolean(false));
    }
    let (_, live, reports) = fixture("horizontal", false, 100.0, 80.0);
    let mut engine = launched(live, 1.0);
    drag(&mut engine, (50.0, 90.0), (250.0, 90.0));
    assert_eq!(offset(&reports.borrow()[1].1), (100.0, 0.0));
}

#[test]
fn resizable_locks_the_measured_ratio_for_corner_and_centered_edge_motion() {
    for (start, end, expected) in [
        ((150.0, 75.0), (170.0, 75.0), (20.0, 10.0)),
        ((50.0, 75.0), (30.0, 75.0), (-20.0, 10.0)),
        ((100.0, 100.0), (100.0, 120.0), (40.0, 20.0)),
        ((150.0, 100.0), (180.0, 120.0), (32.0, 16.0)),
        ((50.0, 50.0), (80.0, 70.0), (32.0, 16.0)),
    ] {
        let (_, live, reports) = fixture("both", true, 100.0, 50.0);
        let mut engine = launched(live, 1.0);
        drag(&mut engine, start, end);
        assert_eq!(reports.borrow().len(), 2, "resize start and resize events");
        let actual = offset(&reports.borrow()[1].1);
        assert!((actual.0 - expected.0).abs() < 0.000001, "{actual:?} {expected:?}");
        assert!((actual.1 - expected.1).abs() < 0.000001, "{actual:?} {expected:?}");
    }
}

#[test]
fn resizable_zero_size_locked_ratio_reports_missing_measurement_without_guessing() {
    let (fake, live, reports) = fixture("both", true, 0.0, 80.0);
    let mut engine = launched(live, 1.0);
    let output = drag(&mut engine, (50.0, 90.0), (70.0, 90.0));
    assert!(output.diagnostics.iter().any(|d| d.code == "R7005"), "{:?}", output.diagnostics);
    assert!(reports.borrow().is_empty());
    assert_eq!(fake.borrow().readout(2, "manipulation.dragging"), None);
}

#[test]
fn resizable_zones_survive_passthrough_but_the_body_reaches_children() {
    let (fake, live, reports) = fixture("both", false, 100.0, 80.0);
    fake.borrow_mut().set(2, "interaction.pointer.passthrough", Value::Boolean(true));
    fake.borrow_mut().set(2, "layout.flow", sym("free"));
    fake.borrow_mut().add(
        3,
        Some(2),
        &[("geometry.size.width", n(100.0)), ("geometry.size.height", n(80.0))],
    );
    let mut engine = launched(live.clone(), 1.0);
    engine.send(press(3.0, 1, PointerPhase::Down, 100.0, 90.0));
    engine.send(press(4.0, 2, PointerPhase::Up, 100.0, 90.0));
    tick(&mut engine, 5.0);
    assert!(live.take().iter().any(|&(thing, ref path)| thing == 3 && path == "interaction.pointer.press"));
    engine.send(press(6.0, 3, PointerPhase::Down, 150.0, 90.0));
    engine.send(press(7.0, 4, PointerPhase::Move, 170.0, 90.0));
    let output = tick(&mut engine, 8.0);
    assert_eq!(reports.borrow().len(), 2, "resize start and resize events");
    assert_eq!(field(&reports.borrow()[0].1, "zone"), sym("right"));
    assert!(
        output.requests.iter().any(|r| matches!(r, Request::Cursor { kind: Cursor::ResizeHorizontal, .. }))
    );
    sibling_camera_case();
}

#[test]
fn resizable_uses_physical_screen_zones_and_ancestor_clipping() {
    let (_, live, _) = fixture("horizontal", false, 100.0, 80.0);
    let mut engine = launched(live, 2.0);
    // 8 physical pixels gives a 2 logical-pixel half-band at density 2.
    engine.send(press(3.0, 1, PointerPhase::Move, 151.5, 90.0));
    let output = tick(&mut engine, 4.0);
    assert!(
        output.requests.iter().any(|r| matches!(r, Request::Cursor { kind: Cursor::ResizeHorizontal, .. }))
    );
    engine.send(press(5.0, 2, PointerPhase::Move, 153.0, 90.0));
    let output = tick(&mut engine, 6.0);
    assert!(output.requests.iter().any(|r| matches!(r, Request::Cursor { kind: Cursor::Default, .. })));
    let (fake, live, reports) = fixture("horizontal", false, 100.0, 80.0);
    fake.borrow_mut().set(1, "geometry.size.width", n(150.0));
    fake.borrow_mut().set(1, "appearance.clipping", Value::Boolean(true));
    let mut engine = launched(live, 2.0);
    engine.send(press(8.0, 3, PointerPhase::Down, 151.0, 90.0));
    engine.send(press(9.0, 4, PointerPhase::Move, 171.0, 90.0));
    tick(&mut engine, 10.0);
    assert!(reports.borrow().is_empty());
    engine.send(press(11.0, 5, PointerPhase::Up, 171.0, 90.0));
    tick(&mut engine, 12.0);
    engine.send(press(13.0, 6, PointerPhase::Down, 149.0, 90.0));
    engine.send(press(14.0, 7, PointerPhase::Move, 169.0, 90.0));
    tick(&mut engine, 15.0);
    assert_eq!(reports.borrow().len(), 2);
}

#[test]
fn resizable_ancestor_lock_and_press_activation_are_read_before_layout() {
    let (fake, live, reports) = fixture("none", false, 100.0, 80.0);
    fake.borrow_mut().set(1, "manipulation.editable", Value::Boolean(false));
    live.on(
        2,
        "interaction.pointer.press",
        Box::new(|fake, _| {
            fake.set(2, "manipulation.resizable.axis", sym("both"));
            false
        }),
    );
    let mut engine = launched(live, 1.0);
    drag(&mut engine, (149.0, 90.0), (170.0, 90.0));
    assert!(reports.borrow().is_empty());
    engine.send(press(6.0, 3, PointerPhase::Up, 170.0, 90.0));
    tick(&mut engine, 7.0);
    fake.borrow_mut().set(1, "manipulation.editable", Value::Boolean(true));
    fake.borrow_mut().set(2, "manipulation.resizable.axis", Value::None);
    tick(&mut engine, 8.0);
    engine.send(press(9.0, 4, PointerPhase::Down, 149.0, 90.0));
    engine.send(press(10.0, 5, PointerPhase::Move, 170.0, 90.0));
    tick(&mut engine, 11.0);
    assert_eq!(reports.borrow().len(), 2);
}

#[test]
fn resizable_pen_escape_cancel_and_final_release_position_are_reported() {
    let (_, live, reports) = fixture("both", false, 100.0, 80.0);
    let mut engine = launched(live, 1.0);
    for (t, id, phase, x) in [(3.0, 1, PointerPhase::Down, 150.0), (4.0, 2, PointerPhase::Move, 170.0)] {
        let mut message = press(t, id, phase, x, 90.0);
        if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut message.body {
            p.pointer_type = PointerType::Pen;
        }
        engine.send(message);
    }
    tick(&mut engine, 5.0);
    engine.send(key(6.0, 3, "Escape", false));
    tick(&mut engine, 7.0);
    assert_eq!(reports.borrow().len(), 3, "resize start, motion and cancelled end");
    assert_eq!(field(&reports.borrow().last().unwrap().1, "cancelled"), Value::Boolean(true));
    let mut message = press(8.0, 4, PointerPhase::Up, 170.0, 90.0);
    if let MessageBody::Input(Input { kind: InputKind::Pointer(p), .. }) = &mut message.body {
        p.pointer_type = PointerType::Pen;
    }
    engine.send(message);
    tick(&mut engine, 9.0);
    reports.borrow_mut().clear();
    engine.send(press(10.0, 5, PointerPhase::Down, 150.0, 90.0));
    engine.send(press(11.0, 6, PointerPhase::Move, 170.0, 90.0));
    tick(&mut engine, 12.0);
    engine.send(press(13.0, 7, PointerPhase::Up, 190.0, 90.0));
    tick(&mut engine, 14.0);
    assert_eq!(reports.borrow().len(), 4);
    assert_eq!(offset(&reports.borrow()[2].1), (40.0, 0.0));
    assert_eq!(offset(&reports.borrow()[3].1), (40.0, 0.0));
}

#[test]
fn resizable_design_writes_reflow_children_and_final_up_uses_latest_endpoint() {
    let source = r#"page app

thing app
  structure.screen: true
  geometry.size.width: 400
  geometry.size.height: 300
  layout.flow: free
  scroll.scrollable: true
  scroll.axis: both
  scroll.pan.bounds: unbounded
  scroll.zoom.min: 1
  scroll.zoom.max: 4
  scroll.zoom.value: $zoom
  scroll.scrollbar.visibility: hidden
  state.local: { $zoom: number = 2 }

  thing box
    geometry.position.x: 50
    geometry.position.y: 20
    geometry.size.width: $w
    geometry.size.height: $h
    layout.flow: vertical
    state.local: { $armed = false, $w: number = 100, $h: number = 80, $sw: number = 0, $sh: number = 0, $offset: number = 0, $starts: number = 0, $ends: number = 0 }
    interaction.pointer.press: set $armed = true
    manipulation.resizable.axis: $armed ? both : none
    manipulation.resizable.hit-size: $armed ? 8 : none
    manipulation.resizable.start: [set $sw = $w, set $sh = $h, set $starts = $starts + 1]
    manipulation.resizable.resize: [set $w = $sw + event.offset(local).x, set $h = $sh + event.offset(local).y, set $offset = event.offset(local).x]
    manipulation.resizable.end: [set $ends = $ends + 1, if event.cancelled then [set $w = $sw, set $h = $sh]]

    thing child
      geometry.size.width: fill
      geometry.size.height: 50%
"#;
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("pages/app.dsn", source.as_bytes()),
    ]);
    let box_path = "screens/app.dsn#app/box";
    engine.send(press(4.0, 1, PointerPhase::Down, 299.0, 199.0));
    engine.send(press(5.0, 2, PointerPhase::Move, 339.0, 219.0));
    let output = tick(&mut engine, 6.0);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert_eq!(engine.state(box_path, "starts"), Some(n(1.0)));
    assert_eq!(engine.state(box_path, "w"), Some(n(120.0)));
    assert_eq!(engine.state(box_path, "h"), Some(n(90.0)));
    let child = engine.find("screens/app.dsn#app/box/child").unwrap();
    let child_bounds = engine.bounds(child).unwrap();
    assert_eq!(child_bounds.width, 240.0);
    assert_eq!(child_bounds.height, 90.0);
    engine.send(wheel_at(
        7.0,
        3,
        (339.0, 219.0),
        (0.0, -100.0),
        Modifiers { ctrl: true, ..Modifiers::default() },
    ));
    tick(&mut engine, 8.0);
    engine.send(press(9.0, 4, PointerPhase::Move, 339.0, 219.0));
    let output = tick(&mut engine, 10.0);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert_eq!(engine.state(box_path, "offset"), Some(n(20.0)));
    engine.send(press(11.0, 5, PointerPhase::Up, 379.0, 239.0));
    let output = tick(&mut engine, 12.0);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert_eq!(engine.state(box_path, "w"), Some(n(130.0)));
    assert_eq!(engine.state(box_path, "h"), Some(n(95.0)));
    assert_eq!(engine.state(box_path, "ends"), Some(n(1.0)));
}

#[test]
fn resizable_autoscroll_reports_motion_under_a_stationary_pointer() {
    let (fake, live, reports) = fixture("horizontal", false, 100.0, 80.0);
    for (path, value) in [
        ("scroll.scrollable", Value::Boolean(true)),
        ("scroll.axis", sym("both")),
        ("scroll.pan.bounds", sym("unbounded")),
        ("scroll.zoom.min", n(1.0)),
        ("scroll.zoom.max", n(4.0)),
        ("scroll.zoom.value", n(1.0)),
        ("scroll.scrollbar.visibility", sym("hidden")),
    ] {
        fake.borrow_mut().set(1, path, value);
    }
    let mut engine = launched(live, 1.0);
    drag(&mut engine, (150.0, 90.0), (398.0, 90.0));
    assert_eq!(reports.borrow().len(), 2);
    assert_eq!(offset(&reports.borrow()[1].1), (248.0, 0.0));
    let output = tick(&mut engine, 15.0);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert_eq!(reports.borrow().len(), 3);
    assert_eq!(offset(&reports.borrow()[2].1), (259.25, 0.0));
    // A pending wheel zoom and the frame's autoscroll must compose before
    // layout, rather than resetting the newly anchored camera to its old one.
    engine.send(wheel_at(
        16.0,
        3,
        (398.0, 90.0),
        (0.0, -100.0),
        Modifiers { ctrl: true, ..Modifiers::default() },
    ));
    let output = tick(&mut engine, 17.0);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert_eq!(reports.borrow().len(), 4);
    let viewport = offset(&reports.borrow()[3].1);
    let local = engine
        .pipeline
        .geometry()
        .convert_vector(2, layout::Point::new(viewport.0, viewport.1), Space::Viewport, Space::Local)
        .unwrap();
    assert_eq!(local, layout::Point::new(260.375, 0.0));
}

fn sibling_camera_case() {
    let source = r#"page app

thing app
  structure.screen: true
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
  state.local: { $position: any = { x: 20, y: 30 }, $start: any = { x: 0, y: 0 } }
  interaction.keyboard.key("Enter"): set $position = { x: 100, y: 120 }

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

  thing handle
    geometry.size.width: 80
    geometry.size.height: 40
    geometry.position.x: 40
    geometry.position.y: 60
    interaction.pointer.passthrough: true
    interaction.focus.focusable: true
    accessibility.label: "Resize"
    manipulation.resizable.axis: both
    manipulation.resizable.hit-size: 8
    manipulation.resizable.start: set $start = $position
    manipulation.resizable.resize: set $position = { x: $start.x + event.offset(world).x / 2, y: $start.y + event.offset(world).y / 2 }
    manipulation.resizable.end: if event.cancelled then set $position = $start
"#;
    let mut engine = package::loaded(&[
        ("package.dsn", package::MANIFEST.as_bytes()),
        ("pages/app.dsn", source.as_bytes()),
    ]);
    let board = engine.find("screens/app.dsn#app/nested/board").unwrap();
    engine.send(press(4.0, 1, PointerPhase::Down, 240.0, 200.0));
    engine.send(press(5.0, 2, PointerPhase::Move, 280.0, 240.0));
    let output = tick(&mut engine, 6.0);
    assert!(output.diagnostics.is_empty(), "{:?}", output.diagnostics);
    assert_eq!(engine.bounds(board).unwrap().origin(), layout::Point::new(120.0, 160.0));
    engine.send(press(7.0, 3, PointerPhase::Up, 280.0, 240.0));
    tick(&mut engine, 8.0);
    assert_eq!(engine.bounds(board).unwrap().origin(), layout::Point::new(120.0, 160.0));
    engine.send(press(9.0, 4, PointerPhase::Down, 240.0, 200.0));
    engine.send(press(10.0, 5, PointerPhase::Move, 280.0, 240.0));
    tick(&mut engine, 11.0);
    assert_eq!(engine.bounds(board).unwrap().origin(), layout::Point::new(160.0, 200.0));
    engine.send(key(12.0, 6, "Escape", false));
    tick(&mut engine, 13.0);
    assert_eq!(engine.bounds(board).unwrap().origin(), layout::Point::new(120.0, 160.0));
    engine.send(press(14.0, 7, PointerPhase::Up, 280.0, 240.0));
    tick(&mut engine, 15.0);
    engine.send(key(16.0, 8, "Enter", false));
    tick(&mut engine, 17.0);
    assert_eq!(
        engine.bounds(board).unwrap().origin(),
        layout::Point::new(120.0, 160.0),
        "ordinary geometry changes anchor after the gesture"
    );
}

#[test]
fn rotation_zones_report_angles_without_writing_geometry_and_do_not_replace_resize() {
    let (fake, live, reports) = fixture("both", false, 100.0, 80.0);
    fake.borrow_mut().set(2, "manipulation.rotatable.enabled", Value::Boolean(true));
    fake.borrow_mut().set(2, "manipulation.rotatable.hit-size", n(8.0));
    fake.borrow_mut().set(2, "manipulation.rotatable.hit-offset", n(4.0));
    fake.borrow_mut().set(2, "interaction.pointer.passthrough", Value::Boolean(true));
    for path in
        ["manipulation.rotatable.start", "manipulation.rotatable.rotate", "manipulation.rotatable.end"]
    {
        let reports = reports.clone();
        live.on(
            2,
            path,
            Box::new(move |_, payload| {
                reports.borrow_mut().push((path, payload.clone()));
                false
            }),
        );
    }
    let mut engine = launched(live, 1.0);
    engine.send(press(3.0, 1, PointerPhase::Move, 157.0, 137.0));
    assert!(
        tick(&mut engine, 4.0)
            .requests
            .iter()
            .any(|r| matches!(r, Request::Cursor { kind: Cursor::Rotate, .. }))
    );
    engine.send(press(5.0, 2, PointerPhase::Down, 157.0, 137.0));
    // A quarter turn about the actual center (100, 90).
    engine.send(press(6.0, 3, PointerPhase::Move, 53.0, 147.0));
    engine.send(press(7.0, 4, PointerPhase::Up, 53.0, 147.0));
    tick(&mut engine, 8.0);
    let reports = reports.borrow();
    assert_eq!(reports.first().unwrap().0, "manipulation.rotatable.start");
    let (path, payload) = reports.last().unwrap();
    assert_eq!(*path, "manipulation.rotatable.end");
    let Value::Angle(angle) = field(payload, "angle") else { panic!("an angle") };
    assert!((angle - 90.0).abs() < 1e-8);
    assert_eq!(field(payload, "cancelled"), Value::Boolean(false));
    assert!(reports.iter().all(|(path, _)| !path.starts_with("manipulation.resizable")));
    assert_eq!(fake.borrow().things[1].leaves.get("geometry.transform.rotate.z"), None);
    drop(reports);
    engine.send(press(9.0, 5, PointerPhase::Move, 150.0, 130.0));
    assert!(
        tick(&mut engine, 10.0)
            .requests
            .iter()
            .any(|r| matches!(r, Request::Cursor { kind: Cursor::ResizeDiagonalDown, .. }))
    );
}

#[test]
fn rotation_respects_density_lock_clipping_pivot_snapping_and_escape() {
    for density in [1.0, 2.0] {
        for blocked in ["none", "lock", "clip"] {
            let (fake, live, reports) = fixture("both", false, 100.0, 80.0);
            fake.borrow_mut().set(2, "manipulation.rotatable.enabled", Value::Boolean(true));
            fake.borrow_mut().set(2, "manipulation.rotatable.hit-size", n(8.0));
            fake.borrow_mut().set(2, "manipulation.rotatable.hit-offset", n(4.0));
            fake.borrow_mut().set(2, "manipulation.rotatable.step", Value::Angle(45.0));
            fake.borrow_mut().set(2, "geometry.transform.origin.x", n(0.0));
            fake.borrow_mut().set(2, "geometry.transform.origin.y", n(0.0));
            if blocked == "lock" {
                fake.borrow_mut().set(1, "manipulation.editable", Value::Boolean(false));
            } else if blocked == "clip" {
                fake.borrow_mut().set(1, "geometry.size.width", n(150.0));
                fake.borrow_mut().set(1, "appearance.clipping", Value::Boolean(true));
            }
            for path in [
                "manipulation.rotatable.start",
                "manipulation.rotatable.rotate",
                "manipulation.rotatable.end",
            ] {
                let reports = reports.clone();
                live.on(
                    2,
                    path,
                    Box::new(move |_, payload| {
                        reports.borrow_mut().push((path, payload.clone()));
                        false
                    }),
                );
            }
            let mut engine = launched(live, density);
            let start = (150.0 + 7.0 / density, 130.0 + 7.0 / density);
            engine.send(press(3.0, 1, PointerPhase::Down, start.0 as f32, start.1 as f32));
            // This pivot was explicitly authored at (50, 50), not at the box center.
            let vector = (start.0 - 50.0, start.1 - 50.0);
            let angle = 30.0_f64.to_radians();
            let end = (
                50.0 + vector.0 * angle.cos() - vector.1 * angle.sin(),
                50.0 + vector.0 * angle.sin() + vector.1 * angle.cos(),
            );
            engine.send(press(4.0, 2, PointerPhase::Move, end.0 as f32, end.1 as f32));
            tick(&mut engine, 5.0);
            if blocked == "none" {
                assert_eq!(field(&reports.borrow().last().unwrap().1, "angle"), Value::Angle(45.0));
                engine.send(key(6.0, 3, "Escape", false));
                tick(&mut engine, 7.0);
                assert_eq!(field(&reports.borrow().last().unwrap().1, "cancelled"), Value::Boolean(true));
            } else {
                assert!(reports.borrow().is_empty(), "{blocked} suppresses rotation at density {density}");
            }
        }
    }
}

#[test]
fn manipulation_hit_regions_are_authored_independently_without_invented_sizes() {
    for density in [1.0, 2.0] {
        let (fake, live, _) = fixture("both", false, 100.0, 80.0);
        fake.borrow_mut().set(2, "manipulation.resizable.hit-size", Value::None);
        fake.borrow_mut().set(2, "manipulation.rotatable.enabled", Value::Boolean(true));
        let mut engine = launched(live, density);
        let mut t = 3.0;
        let mut at = |engine: &mut Engine, distance: f64| {
            t += 4.0;
            tick(engine, t - 1.0);
            engine.send(press(
                t,
                t as u64,
                PointerPhase::Move,
                (150.0 + distance / density) as f32,
                (130.0 + distance / density) as f32,
            ));
            tick(engine, t + 1.0);
            engine.cursor.unwrap()
        };
        assert_eq!(at(&mut engine, 7.0), Cursor::Default, "no authored size, no invented zone");
        fake.borrow_mut().set(2, "manipulation.resizable.hit-size", n(24.0));
        assert_eq!(at(&mut engine, 11.0), Cursor::ResizeDiagonalDown);
        fake.borrow_mut().set(2, "manipulation.rotatable.hit-size", n(12.0));
        fake.borrow_mut().set(2, "manipulation.rotatable.hit-offset", n(2.0));
        assert_eq!(at(&mut engine, 11.0), Cursor::ResizeDiagonalDown, "resize wins an overlap");
        assert_eq!(at(&mut engine, 13.0), Cursor::Rotate);
        assert_eq!(at(&mut engine, 15.0), Cursor::Default, "rotation has its authored outer limit");
        fake.borrow_mut().set(2, "manipulation.resizable.hit-size", n(4.0));
        assert_eq!(at(&mut engine, 3.0), Cursor::Rotate, "resize does not move the rotation region");
        fake.borrow_mut().set(2, "manipulation.rotatable.hit-offset", n(6.0));
        assert_eq!(at(&mut engine, 3.0), Cursor::Default);
        assert_eq!(at(&mut engine, 7.0), Cursor::Rotate);
        fake.borrow_mut().set(2, "manipulation.rotatable.hit-size", n(0.0));
        assert_eq!(at(&mut engine, 7.0), Cursor::Default, "zero closes the rotation region");
    }
}
