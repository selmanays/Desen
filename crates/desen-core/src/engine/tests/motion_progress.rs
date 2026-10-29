//! Observable progress motion through existing package, frame and source APIs.
use super::package::MANIFEST;
use super::*;

fn started_motion(app: &str) -> (Engine, TickOutput) {
    let package = crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", app)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, 2.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    (engine, out)
}
fn fills(out: &TickOutput) -> Vec<Rgba8> {
    assert!(out.frame.is_some(), "a real changed frame");
    rect_fills(&frame_parts(out))
}
fn color_design(extra: &str) -> String {
    format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n\n  thing dot\n    geometry.size.width: 40\n    geometry.size.height: 40\n    appearance.fill.color: #123456\n    motion.timeline: progress\n    motion.timeline.progress.value: 0.5\n    motion.animation.easing: linear\n{extra}\n"
    )
}

#[test]
fn progress_paints_interpolated_color_while_source_and_self_stay_resolved() {
    let app = color_design(
        "    state.derived: { $source = self.appearance.fill.color }\n    motion.animation.from: { appearance.fill.color: #000000 }\n    motion.animation.to: { appearance.fill.color: #FFFFFF }",
    );
    let (mut engine, out) = started_motion(&app);
    assert_eq!(fills(&out), [Rgba8 { r: 128, g: 128, b: 128, a: 255 }]);
    let dot = engine.find("screens/app.dsn#app/dot").unwrap();
    let geometry = engine.pipeline.geometry();
    assert_eq!(engine.program.leaf(&geometry, dot, crate::leaf!("appearance.fill.color")), hex(0x123456));
    assert_eq!(engine.state("screens/app.dsn#app/dot", "source"), Some(hex(0x123456)));
}

#[test]
fn progress_nonframe_padding_enters_layout_and_shorthand_expands_to_every_edge() {
    let app = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n\n  thing panel\n    geometry.size.width: 100\n    geometry.size.height: 100\n    layout.distribution.padding: 40\n    motion.timeline: progress\n    motion.timeline.progress.value: 0.5\n    motion.animation.easing: linear\n    motion.animation.from: { layout.distribution.padding: 0 }\n    motion.animation.to: { layout.distribution.padding: 20 }\n\n    thing child\n      geometry.size.width: 20\n      geometry.size.height: 20\n      appearance.fill.color: #FF0000\n";
    let (mut engine, _) = started_motion(app);
    let child = engine.find("screens/app.dsn#app/panel/child").unwrap();
    let b = bounds(&engine, child);
    assert_eq!((b.x, b.y, b.width, b.height), (10.0, 10.0, 20.0, 20.0));
    let panel = engine.find("screens/app.dsn#app/panel").unwrap();
    let geometry = engine.pipeline.geometry();
    assert_eq!(
        engine.program.leaf(&geometry, panel, crate::leaf!("layout.distribution.padding.start")),
        n(40.0)
    );
}

#[test]
fn progress_recomputes_retained_paint_from_real_state_without_clock_scheduling() {
    let app = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $progress = 0.25 }\n  interaction.pointer.click: set $progress = 0.75\n\n  thing dot\n    geometry.size.width: 40\n    geometry.size.height: 40\n    appearance.fill.color: #123456\n    motion.timeline: progress\n    motion.timeline.progress.value: $progress\n    motion.animation.easing: linear\n    motion.animation.from: { appearance.fill.color: #000000 }\n    motion.animation.to: { appearance.fill.color: #FFFFFF }\n";
    let (mut engine, first) = started_motion(app);
    assert_eq!(fills(&first), [Rgba8 { r: 64, g: 64, b: 64, a: 255 }]);
    click(&mut engine, 3.0, 1, 10.0, 10.0);
    let changed = tick(&mut engine, 4.0);
    assert_eq!(engine.state("screens/app.dsn#app", "progress"), Some(n(0.75)));
    assert_eq!(fills(&changed), [Rgba8 { r: 191, g: 191, b: 191, a: 255 }]);
    let quiet = tick(&mut engine, 5.0);
    assert!(quiet.frame.is_none(), "a fixed progress produces no extra frame");
}

#[test]
fn sparse_keyframes_use_only_stops_covering_the_leaf_and_the_starting_easing() {
    let app = color_design(
        "    motion.animation.from: { appearance.fill.color: #000000 }\n    motion.animation.to: { appearance.fill.color: #FFFFFF }\n    motion.keyframes: [{ at: 0.25, values: { appearance.fill.color: #FF0000 }, easing: step-end }, { at: 0.5, values: { geometry.transform.translate.x: 20 } }, { at: 0.75, values: { appearance.fill.color: #0000FF } }]",
    );
    let (_, out) = started_motion(&app);
    assert_eq!(
        fills(&out),
        [rgba(0xFF0000)],
        "the unrelated stop cannot split the color segment; its starting keyframe holds red"
    );
}

#[test]
fn progress_color_none_is_premultiplied_and_preserves_the_other_endpoint_rgb() {
    let app = color_design(
        "    motion.animation.from: { appearance.fill.color: none }\n    motion.animation.to: { appearance.fill.color: #FF0000 }",
    );
    let (_, out) = started_motion(&app);
    assert_eq!(fills(&out), [Rgba8 { r: 255, g: 0, b: 0, a: 128 }]);
}

#[test]
fn progress_uses_the_authored_curve_and_ignores_clock_only_timing() {
    for (curve, expected) in [("linear", 64), ("ease", 104), ("step-start", 255), ("step-end", 0)] {
        let app = format!(
            "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n\n  thing dot\n    geometry.size.width: 40\n    geometry.size.height: 40\n    appearance.fill.color: #123456\n    motion.timeline: progress\n    motion.timeline.progress.value: 0.25\n    motion.animation.easing: {curve}\n    motion.animation.from: {{ appearance.fill.color: #000000 }}\n    motion.animation.to: {{ appearance.fill.color: #FFFFFF }}\n    motion.animation.duration: 0ms\n    motion.animation.delay: 1s\n    motion.animation.repeat: 0\n    motion.animation.alternate: true\n    motion.animation.play: false\n"
        );
        let (_, out) = started_motion(&app);
        assert_eq!(fills(&out), [Rgba8 { r: expected, g: expected, b: expected, a: 255 }], "{curve}");
    }
}

#[test]
fn progress_missing_endpoint_falls_back_to_source_at_the_animation_boundary() {
    let app = color_design("    motion.animation.to: { appearance.fill.color: #FFFFFF }");
    let (_, out) = started_motion(&app);
    assert_eq!(fills(&out), [Rgba8 { r: 137, g: 154, b: 171, a: 255 }]);
}

#[test]
fn narrower_path_map_coverage_wins_over_a_later_group_shorthand() {
    let app = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n\n  thing panel\n    geometry.size.width: 100\n    geometry.size.height: 100\n    layout.distribution.padding: 40\n    motion.timeline: progress\n    motion.timeline.progress.value: 0.5\n    motion.animation.easing: linear\n    motion.animation.from: { layout.distribution.padding.start: 4, layout.distribution.padding: 0 }\n    motion.animation.to: { layout.distribution.padding: 20 }\n\n    thing child\n      geometry.size.width: 20\n      geometry.size.height: 20\n      appearance.fill.color: #FF0000\n";
    let (engine, _) = started_motion(app);
    let child = engine.find("screens/app.dsn#app/panel/child").unwrap();
    let b = bounds(&engine, child);
    assert_eq!((b.x, b.y), (12.0, 10.0));
}
