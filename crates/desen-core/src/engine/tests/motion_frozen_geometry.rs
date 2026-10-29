//! Real Engine -> native Frame controls for frozen geometry's existing owner.
use super::package::MANIFEST;
use super::*;
use crate::base::archive::{Archive, Entry};

fn geometry_engine(properties: &str, targets: &str, siblings: &str) -> (Engine, TickOutput) {
    let source = format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: {{ $shown = true, $gone = 0 }}\n  interaction.keyboard.key(\"x\"): set $shown = false\n\n  thing box\n    existence.mounted: $shown\n    geometry.size.width: 100\n    geometry.size.height: 60\n    appearance.fill.color: #0000FF\n    lifecycle.destroy: increment $gone\n{properties}    motion.transition.exit.to: {{ {targets} }}\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n\n    thing child\n      geometry.position.x: 10\n      geometry.size: 10\n      appearance.fill.color: #FF9900\n{siblings}"
    );
    let entries = vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "screens/app.dsn".into(), bytes: source.into_bytes() },
    ];
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("actual package load")
    };
    assert!(result.ok && result.diagnostics.is_empty(), "{:?}", result.diagnostics);
    engine.send(launch(2.0, 400.0, 300.0));
    let initial = tick(&mut engine, 3.0);
    assert!(initial.diagnostics.is_empty(), "{:?}", initial.diagnostics);
    engine.send(key(10.0, 1, "x", false));
    let first = tick(&mut engine, 12.0);
    assert!(first.diagnostics.is_empty(), "{:?}", first.diagnostics);
    (engine, initial)
}
fn multiply(a: &[f32; 9], b: &[f32; 9]) -> [f32; 9] {
    let mut result = [0.0; 9];
    for row in 0..3 {
        for col in 0..3 {
            result[row * 3 + col] = (0..3).map(|k| a[row * 3 + k] * b[k * 3 + col]).sum();
        }
    }
    result
}
fn rectangles(out: &TickOutput) -> Vec<(desen_frame::RectPart, [f32; 9])> {
    fn walk(layer: &Layer, parent: &[f32; 9], out: &mut Vec<(desen_frame::RectPart, [f32; 9])>) {
        let world = multiply(parent, &layer.transform);
        for part in &layer.parts {
            match &part.kind {
                PartKind::Rect(rect) => out.push((rect.clone(), world)),
                PartKind::Layer(child) => walk(child, &world, out),
                _ => {}
            }
        }
    }
    let mut rects = Vec::new();
    walk(&out.frame.as_ref().expect("actual native frame").root, &desen_frame::IDENTITY, &mut rects);
    rects
}
fn rectangle(out: &TickOutput, color: Rgba8) -> (desen_frame::RectPart, [f32; 9]) {
    rectangles(out)
        .into_iter()
        .find(|(rect, _)| rect.fill == Some(FramePaint::Solid(color)))
        .expect("real authored/frozen rectangle")
}
fn origin(rect: &desen_frame::RectPart, m: &[f32; 9]) -> (f32, f32) {
    (m[0] * rect.bounds.x + m[1] * rect.bounds.y + m[2], m[3] * rect.bounds.x + m[4] * rect.bounds.y + m[5])
}
#[test]
fn frozen_translation_moves_the_actual_subtree_and_keeps_child_geometry() {
    let (mut engine, initial) =
        geometry_engine("    geometry.transform.translate.x: 10\n", "geometry.transform.translate.x: 30", "");
    let (body, m) = rectangle(&initial, rgba(0x0000FF));
    assert_eq!(origin(&body, &m), (10.0, 0.0));
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    let (body, m) = rectangle(&middle, rgba(0x0000FF));
    assert_eq!(origin(&body, &m), (20.0, 0.0));
    let (child, m) = rectangle(&middle, rgba(0xFF9900));
    assert_eq!(origin(&child, &m), (30.0, 0.0));
    assert_eq!(child.bounds.width, 10.0);
    assert_eq!(engine.state("screens/app.dsn#app", "gone"), Some(n(1.0)));
}
#[test]
fn frozen_rotation_uses_the_normal_matrix_without_reflowing_children() {
    let (mut engine, _) = geometry_engine(
        "    geometry.transform.origin: 0%\n    geometry.transform.rotate.z: 0deg\n",
        "geometry.transform.rotate.z: 90deg",
        "",
    );
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    let (body, m) = rectangle(&middle, rgba(0x0000FF));
    let (sin, cos) = 45.0_f64.to_radians().sin_cos();
    assert_eq!([m[0], m[1], m[3], m[4]], [cos as f32, -(sin as f32), sin as f32, cos as f32]);
    assert_eq!((body.bounds.width, body.bounds.height), (100.0, 60.0));
    assert_eq!(rectangle(&middle, rgba(0xFF9900)).0.bounds.width, 10.0);
}
#[test]
fn frozen_percentage_translation_resolves_against_the_actual_animated_frame() {
    let (mut engine, _) = geometry_engine(
        "    geometry.transform.translate.x: 0%\n",
        "geometry.transform.translate.x: 100%, geometry.size.width: 40",
        "",
    );
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    let (body, m) = rectangle(&middle, rgba(0x0000FF));
    assert_eq!(body.bounds.width, 70.0);
    assert_eq!(origin(&body, &m), (35.0, 0.0));
    assert_eq!(rectangle(&middle, rgba(0xFF9900)).0.bounds.width, 10.0);
}
#[test]
fn frozen_z_crossing_uses_the_native_paint_order_in_the_same_frame() {
    let (mut engine, initial) = geometry_engine(
        "    geometry.position.z: 0\n",
        "geometry.position.z: 20",
        "\n  thing sibling\n    geometry.position: absolute\n    geometry.position.z: 5\n    geometry.size: 100\n    appearance.fill.color: #00FF00\n",
    );
    let order = |out: &TickOutput| {
        let rects = rectangles(out);
        let index =
            |color| rects.iter().position(|(rect, _)| rect.fill == Some(FramePaint::Solid(color))).unwrap();
        (index(rgba(0x0000FF)), index(rgba(0x00FF00)))
    };
    let (blue, green) = order(&initial);
    assert!(blue < green);
    let middle = tick(&mut engine, 62.0);
    assert!(middle.diagnostics.is_empty(), "{:?}", middle.diagnostics);
    let (blue, green) = order(&middle);
    assert!(blue > green);
    assert_eq!(rectangle(&middle, rgba(0xFF9900)).0.bounds.width, 10.0);
    let ended = tick(&mut engine, 112.0);
    assert!(ended.diagnostics.is_empty(), "{:?}", ended.diagnostics);
    assert!(!ended.schedule.vsync && ended.schedule.due.is_none());
}
