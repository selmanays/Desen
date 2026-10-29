//! Native G12 homography, settled spaces, physical hits and frozen frames.
use super::package::MANIFEST;
use super::*;
use crate::base::archive::{Archive, Entry};
#[derive(Clone, Copy)]
struct Orbit {
    x: f64,
    y: f64,
    z: f64,
    skew: [f64; 2],
    scale: [f64; 2],
    origin: [f64; 2],
    translate: [f64; 2],
    distance: Option<f64>,
}
fn g12(point: crate::layout::Point, o: Orbit) -> crate::layout::Point {
    // Independent 3D point sequence: scale, simultaneous skew, Rz, Ry,
    // Rx, perspective, origin+translation. No production matrix builder.
    let mut x = (point.x - o.origin[0]) * o.scale[0];
    let mut y = (point.y - o.origin[1]) * o.scale[1];
    (x, y) = (x + o.skew[0].to_radians().tan() * y, o.skew[1].to_radians().tan() * x + y);
    let (sz, cz) = o.z.to_radians().sin_cos();
    (x, y) = (cz * x - sz * y, sz * x + cz * y);
    let (sy, cy) = o.y.to_radians().sin_cos();
    let mut z = -sy * x;
    x *= cy;
    let (sx, cx) = o.x.to_radians().sin_cos();
    (y, z) = (cx * y - sx * z, sx * y + cx * z);
    if let Some(d) = o.distance {
        let w = 1.0 - z / d;
        x /= w;
        y /= w;
    }
    crate::layout::Point::new(
        x + o.origin[0] + o.translate[0] + 80.0,
        y + o.origin[1] + o.translate[1] + 60.0,
    )
}
fn camera_scene(properties: &str, exit: &str) -> (Engine, TickOutput) {
    let source = format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  layout.flow: free\n  state.local: {{ $shown = true, $hits = 0, $at: desen::Point?, $gone = 0 }}\n  state.derived: {{ $bounds = @panel.geometry.space.bounds(viewport) }}\n  interaction.keyboard.key(\"x\"): set $shown = false\n\n  thing panel\n    existence.mounted: $shown\n    geometry.position.x: 80\n    geometry.position.y: 60\n    geometry.size.width: 100\n    geometry.size.height: 50\n    appearance.fill.color: #0066FF\n    interaction.pointer.click: [increment $hits, set $at = event.position(local)]\n    lifecycle.destroy: increment $gone\n{properties}{exit}\n"
    );
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "screens/app.dsn".into(), bytes: source.into_bytes() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("actual package load")
    };
    assert!(result.ok && result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    engine.send(launch(2.0, 400.0, 300.0));
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    (engine, out)
}
fn close_point(actual: crate::layout::Point, expected: crate::layout::Point, tolerance: f64) {
    assert!(
        (actual.x - expected.x).abs() <= tolerance && (actual.y - expected.y).abs() <= tolerance,
        "{actual:?} != {expected:?}"
    );
}
fn painted_camera_point(out: &TickOutput, point: crate::layout::Point) -> crate::layout::Point {
    fn walk(
        layer: &desen_frame::Layer,
        parent: crate::layout::Matrix,
        point: crate::layout::Point,
    ) -> Option<crate::layout::Point> {
        let matrix = parent.then_apply(&crate::layout::Matrix(layer.transform.map(f64::from)));
        for part in &layer.parts {
            match &part.kind {
                PartKind::Rect(rect) if rect.fill == Some(FramePaint::Solid(rgba(0x0066FF))) => {
                    return matrix.apply(crate::layout::Point::new(
                        f64::from(rect.bounds.x) + point.x,
                        f64::from(rect.bounds.y) + point.y,
                    ));
                }
                PartKind::Layer(child) => {
                    if let Some(point) = walk(child, matrix, point) {
                        return Some(point);
                    }
                }
                _ => {}
            }
        }
        None
    }
    walk(&out.frame.as_ref().expect("actual camera frame").root, crate::layout::Matrix::IDENTITY, point)
        .expect("actual authored camera part")
}
fn camera_state(engine: &mut Engine, name: &str) -> Value {
    engine.state("screens/app.dsn#app", name).unwrap()
}
#[test]
fn native_projective_g12_order_origin_spaces_readouts_and_physical_hits_agree() {
    let orbit = Orbit {
        x: 30.0,
        y: 45.0,
        z: 20.0,
        skew: [10.0, -5.0],
        scale: [1.2, 0.8],
        origin: [25.0, 5.0],
        translate: [10.0, 10.0],
        distance: Some(400.0),
    };
    let (mut engine, out) = camera_scene(
        "    geometry.transform.rotate.x: 30deg\n    geometry.transform.rotate.y: 45deg\n    geometry.transform.rotate.z: 20deg\n    geometry.transform.skew.x: 10deg\n    geometry.transform.skew.y: -5deg\n    geometry.transform.scale.x: 1.2\n    geometry.transform.scale.y: 0.8\n    geometry.transform.origin.x: 25%\n    geometry.transform.origin.y: 10%\n    geometry.transform.translate.x: 10%\n    geometry.transform.translate.y: 20%\n    geometry.transform.perspective: 400\n",
        "",
    );
    let point = crate::layout::Point::new(20.0, 10.0);
    let expected = g12(point, orbit);
    let panel = engine.find("screens/app.dsn#app/panel").unwrap();
    let geometry = engine.pipeline().geometry();
    close_point(
        geometry.convert_point(panel, point, scene::Space::Local, scene::Space::Viewport).unwrap(),
        expected,
        1e-10,
    );
    close_point(painted_camera_point(&out, point), expected, 0.0001);
    let corners = [(0.0, 0.0), (100.0, 0.0), (100.0, 50.0), (0.0, 50.0)]
        .map(|(x, y)| g12(crate::layout::Point::new(x, y), orbit));
    let low_x = corners.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
    let low_y = corners.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
    let high_x = corners.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
    let high_y = corners.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
    let expected_bounds = crate::layout::Rect::new(low_x, low_y, high_x - low_x, high_y - low_y);
    let Value::Record(bounds) = camera_state(&mut engine, "bounds") else { panic!("actual bounds readout") };
    for (name, value) in [
        ("x", expected_bounds.x),
        ("y", expected_bounds.y),
        ("width", expected_bounds.width),
        ("height", expected_bounds.height),
    ] {
        let Some(Value::Number(actual)) = bounds.get(name) else { panic!("native bounds number") };
        assert!((actual - value).abs() < 1e-10, "{name}: {actual} != {value}");
    }
    click(&mut engine, 10.0, 1, expected.x as f32, expected.y as f32);
    let hit = tick(&mut engine, 12.0);
    assert!(hit.diagnostics.is_empty(), "{:?}", hit.diagnostics);
    assert_eq!(camera_state(&mut engine, "hits"), n(1.0));
    let Value::Record(at) = camera_state(&mut engine, "at") else { panic!("native event position") };
    for (name, value) in [("x", point.x), ("y", point.y)] {
        let Some(Value::Number(actual)) = at.get(name) else { panic!("actual local coordinate") };
        assert!((actual - value).abs() < 0.001);
    }
}
#[test]
fn native_orthographic_xy_rotation_keeps_cross_axis_coupling_without_camera_defaults() {
    let (engine, out) = camera_scene(
        "    geometry.transform.origin: 0%\n    geometry.transform.rotate.x: 60deg\n    geometry.transform.rotate.y: 60deg\n",
        "",
    );
    let panel = engine.find("screens/app.dsn#app/panel").unwrap();
    let point = crate::layout::Point::new(20.0, 10.0);
    let expected = crate::layout::Point::new(90.0, 80.0);
    close_point(
        engine
            .pipeline()
            .geometry()
            .convert_point(panel, point, scene::Space::Local, scene::Space::Viewport)
            .unwrap(),
        expected,
        1e-10,
    );
    close_point(painted_camera_point(&out, point), expected, 0.0001);
}
#[test]
fn frozen_xy_camera_motion_uses_the_same_projective_owner_after_real_unmount() {
    let (mut engine, _) = camera_scene(
        "    geometry.transform.origin: 0%\n",
        "    motion.transition.exit.to: { geometry.transform.rotate.x: 60deg, geometry.transform.rotate.y: 90deg, geometry.transform.perspective: 400 }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n",
    );
    engine.send(key(10.0, 1, "x", false));
    let first = tick(&mut engine, 12.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    let orbit = Orbit {
        x: 30.0,
        y: 45.0,
        z: 0.0,
        skew: [0.0, 0.0],
        scale: [1.0, 1.0],
        origin: [0.0, 0.0],
        translate: [0.0, 0.0],
        distance: Some(400.0),
    };
    let point = crate::layout::Point::new(20.0, 10.0);
    let expected = g12(point, orbit);
    close_point(painted_camera_point(&middle, point), expected, 0.0001);
    assert_eq!(camera_state(&mut engine, "gone"), n(1.0));
    click(&mut engine, 70.0, 2, expected.x as f32, expected.y as f32);
    let inert = tick(&mut engine, 72.0);
    assert!(inert.diagnostics.is_empty(), "{:?}", inert.diagnostics);
    assert_eq!(
        camera_state(&mut engine, "hits"),
        n(0.0),
        "actual detached projective ghost has no hit target"
    );
    let ended = tick(&mut engine, 112.0);
    assert!(!ended.schedule.vsync && ended.schedule.due.is_none());
}
