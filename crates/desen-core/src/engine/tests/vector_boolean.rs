//! VE3 through real source, native children, Frame geometry and CPU pixels.
use super::package::MANIFEST;
use super::*;
use crate::base::archive::{Archive, Entry};
fn boolean_scene(operation: &str, style: &str, children: &str) -> Result<(Engine, TickOutput), String> {
    let source = format!(
        "thing app\n  geometry.size.width: 100\n  geometry.size.height: 100\n  layout.flow: free\n  state.local: {{ $shown = true, $parent = 0, $child = 0, $moved = false }}\n  interaction.keyboard.key(\"x\"): set $shown = false\n  interaction.keyboard.key(\"m\"): set $moved = true\n\n  thing result\n    existence.mounted: $shown\n    geometry.size.width: 80\n    geometry.size.height: 80\n    layout.flow: free\n    content.vector.boolean: {operation}\n    content.vector.fill: #FF0000\n    interaction.focus.focusable: true\n    accessibility.role: button\n    accessibility.label: \"Boolean result\"\n    interaction.pointer.click: increment $parent\n{style}{children}"
    );
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: MANIFEST.as_bytes().to_vec() },
        Entry { path: "screens/app.dsn".into(), bytes: source.into_bytes() },
    ])
    .map_err(|error| format!("{error:?}"))?
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(reply) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        return Err("Expected the actual boolean load reply".into());
    };
    assert!(reply.ok && reply.diagnostics.is_empty(), "{:?}", reply.diagnostics);
    engine.send(launch(2.0, 100.0, 100.0));
    let out = tick(&mut engine, 3.0);
    Ok((engine, out))
}
const OVERLAP: &str = "\n    thing first\n      geometry.size: 30\n      content.vector.path: \"M0 0H30V30H0Z\"\n      content.vector.fill: #0000FF\n\n    thing second\n      geometry.position.x: 20\n      geometry.size: 30\n      content.vector.path: \"M0 0H30V30H0Z\"\n      content.vector.fill: #00FF00\n";
fn result_paths(out: &TickOutput) -> Vec<desen_frame::PathPart> {
    frame_parts(out)
        .into_iter()
        .filter_map(|part| match part {
            PartKind::Path(path) => Some(path),
            _ => None,
        })
        .collect()
}
fn boolean_pixels(out: &TickOutput) -> Result<Vec<u8>, String> {
    let mut pixels = vec![0; 100 * 100 * 4];
    let report = desen_render_cpu::Renderer::new()
        .render(
            out.frame.as_ref().ok_or_else(|| "The real boolean Frame is absent".to_string())?,
            &mut pixels,
        )
        .map_err(|error| format!("{error:?}"))?;
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    Ok(pixels)
}
fn at(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    {
        let start = (y * 100 + x) * 4;
        [pixels[start], pixels[start + 1], pixels[start + 2], pixels[start + 3]]
    }
}
#[test]
fn vector_boolean_ordered_set_operations_reach_one_real_result_path() {
    for (operation, expected) in [
        ("union", [true, true, true]),
        ("subtract", [true, false, false]),
        ("intersect", [false, true, false]),
        ("exclude", [true, false, true]),
    ] {
        let (_, out) = boolean_scene(operation, "", OVERLAP).unwrap();
        assert_eq!(
            result_paths(&out).len(),
            1,
            "one native result instead of painted operands: {operation}; {:?}",
            out.diagnostics
        );
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
        let pixels = boolean_pixels(&out).unwrap();
        for (x, filled) in [10, 25, 40].into_iter().zip(expected) {
            assert_eq!(
                at(&pixels, x, 10),
                if filled { [255, 0, 0, 255] } else { [0; 4] },
                "{operation} x{x}"
            );
        }
    }
}
#[test]
fn vector_boolean_children_keep_layout_but_never_paint_or_receive_hits() {
    let children = "\n    thing first\n      geometry.size: 20\n      content.vector.path: \"M0 0H20V20H0Z\"\n      content.vector.fill: #0000FF\n      appearance.fill.color: #00FF00\n      interaction.focus.focusable: true\n      accessibility.role: button\n      accessibility.label: \"First operand\"\n      interaction.pointer.click: increment $child\n\n    thing ordinary\n      geometry.position.x: 40\n      geometry.size: 20\n      appearance.fill.color: #FF9900\n      content.text.value: \"hidden\"\n      interaction.focus.focusable: true\n      accessibility.role: button\n      accessibility.label: \"Ordinary operand\"\n      interaction.pointer.click: increment $child\n";
    let (mut engine, out) = boolean_scene("union", "", children).unwrap();
    let pixels = boolean_pixels(&out).unwrap();
    assert_eq!(
        at(&pixels, 45, 10),
        [0; 4],
        "non-vector child contributes no shape and is not independently painted"
    );
    assert_eq!(at(&pixels, 5, 10), [255, 0, 0, 255]);
    engine.send(press(10.0, 1, PointerPhase::Down, 5.0, 10.0));
    engine.send(press(11.0, 2, PointerPhase::Up, 5.0, 10.0));
    let _ = tick(&mut engine, 12.0);
    assert_eq!(engine.state("screens/app.dsn#app", "child"), Some(n(0.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "parent"), Some(n(1.0)));
    assert_eq!(
        engine.bounds(engine.find("screens/app.dsn#app/result/ordinary").unwrap()).unwrap().width,
        20.0,
        "layout participation stays native"
    );
}
#[test]
fn nested_boolean_uses_true_transformed_child_shapes_and_result_stroke() {
    let children = "\n    thing ring\n      geometry.position.x: 10\n      geometry.position.y: 10\n      geometry.size: 30\n      layout.flow: free\n      content.vector.boolean: subtract\n\n      thing outer\n        geometry.size: 30\n        content.vector.path: \"M0 0H30V30H0Z\"\n\n      thing inner\n        geometry.position.x: 10\n        geometry.position.y: 10\n        geometry.size: 10\n        content.vector.path: \"M0 0H10V10H0Z\"\n\n    thing scaled\n      geometry.position.x: 50\n      geometry.position.y: 10\n      geometry.size: 10\n      geometry.transform.origin: 0%\n      geometry.transform.scale: 2\n      content.vector.path: \"M0 0H10V10H0Z\"\n";
    let (_, out) = boolean_scene(
        "union",
        "    content.vector.stroke.color: #0000FF\n    content.vector.stroke.width: 2\n",
        children,
    )
    .unwrap();
    assert_eq!(result_paths(&out).len(), 1, "nested shape is geometry, not an independently painted child");
    let pixels = boolean_pixels(&out).unwrap();
    assert_eq!(at(&pixels, 15, 15), [255, 0, 0, 255]);
    assert_eq!(at(&pixels, 25, 25), [0; 4]);
    assert_eq!(at(&pixels, 65, 15), [255, 0, 0, 255], "real child scale reaches the result");
    assert_eq!(at(&pixels, 20, 25), [0, 0, 255, 255], "the subtracted hole owns a real result stroke");
}
#[test]
fn boolean_subtract_follows_authored_child_order_even_when_z_order_changes() {
    let children = OVERLAP.replace("    thing first\n", "    thing first\n      geometry.position.z: 10\n");
    let (_, out) = boolean_scene("subtract", "", &children).unwrap();
    let pixels = boolean_pixels(&out).unwrap();
    assert_eq!(at(&pixels, 10, 10), [255, 0, 0, 255], "first authored shape remains the subtraction owner");
    assert_eq!(at(&pixels, 40, 10), [0; 4]);
    assert_eq!(result_paths(&out).len(), 1);
}
#[test]
fn boolean_result_uses_fixed_child_actual_viewport_placement_and_suppresses_overlay() {
    let children = "\n    thing fixed\n      geometry.position: fixed\n      geometry.position.x: 50\n      geometry.position.y: 10\n      geometry.size: 10\n      content.vector.path: \"M0 0H10V10H0Z\"\n      content.vector.fill: #0000FF\n      appearance.fill.color: #00FF00\n      interaction.focus.focusable: true\n      accessibility.role: button\n      accessibility.label: \"Fixed operand\"\n      interaction.pointer.click: increment $child\n";
    let (mut engine, out) = boolean_scene("union", "    geometry.position.x: 10\n", children).unwrap();
    let pixels = boolean_pixels(&out).unwrap();
    assert_eq!(
        at(&pixels, 55, 15),
        [255, 0, 0, 255],
        "fixed operand is converted from its real viewport space"
    );
    assert_eq!(at(&pixels, 65, 15), [0; 4]);
    assert_eq!(result_paths(&out).len(), 1, "no independent fixed overlay paint");
    engine.send(press(10.0, 1, PointerPhase::Down, 55.0, 15.0));
    engine.send(press(11.0, 2, PointerPhase::Up, 55.0, 15.0));
    let _ = tick(&mut engine, 12.0);
    assert_eq!(engine.state("screens/app.dsn#app", "child"), Some(n(0.0)));
}
#[test]
fn frozen_boolean_keeps_actual_child_geometry_and_projects_parent_fill_once() {
    let (mut engine,first)=boolean_scene("subtract","    motion.transition.exit.to: { content.vector.fill: #0000FF }\n    motion.transition.exit.duration: 100ms\n    motion.transition.exit.easing: linear\n",OVERLAP).unwrap();
    assert_eq!(result_paths(&first).len(), 1, "one actual boolean result before retained exit");
    let original = result_paths(&first).pop().expect("actual native boolean before exit");
    engine.send(key(10.0, 1, "x", false));
    let _ = tick(&mut engine, 12.0);
    let middle = tick(&mut engine, 62.0);
    let current = result_paths(&middle).pop().expect("retained boolean result survives exit");
    assert_eq!(current.commands, original.commands);
    assert_eq!(current.fill, Some(FramePaint::Solid(Rgba8::new(128, 0, 128, 255))));
    assert_eq!(
        at(&boolean_pixels(&middle).unwrap(), 40, 10),
        [0; 4],
        "captured children are still suppressed"
    );
    let end = tick(&mut engine, 112.0);
    assert!(result_paths(&end).is_empty());
}
