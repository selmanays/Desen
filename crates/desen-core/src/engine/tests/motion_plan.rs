//! Frame demand is a consequence of authored curves and actual stop values.
use super::package::MANIFEST;
use super::*;
fn boot_plan(extra: &str) -> (Engine, TickOutput) {
    let source = format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n\n  thing dot\n    geometry.size.width: 40\n    geometry.size.height: 40\n    appearance.fill.color: #123456\n    motion.animation.from: {{ appearance.fill.color: #000000 }}\n    motion.animation.to: {{ appearance.fill.color: #FFFFFF }}\n    motion.animation.duration: 100ms\n{extra}\n"
    );
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", &source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, 2.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    (engine, out)
}
fn plan_colors(out: &TickOutput) -> Vec<Rgba8> {
    assert!(out.frame.is_some(), "an observable changed frame");
    rect_fills(&frame_parts(out))
}
#[test]
fn step_end_clock_holds_without_vsync_and_wakes_at_the_exact_final_endpoint() {
    let (mut engine, first) = boot_plan("    motion.animation.easing: step-end");
    assert_eq!(plan_colors(&first), [rgba(0x000000)]);
    assert!(!first.schedule.vsync);
    assert_eq!(first.schedule.due, Some(102.0));
    let held = tick(&mut engine, 52.0);
    assert!(held.frame.is_none());
    assert!(!held.schedule.vsync);
    assert_eq!(held.schedule.due, Some(102.0));
    let end = tick(&mut engine, 102.0);
    assert_eq!(plan_colors(&end), [rgba(0xFFFFFF)]);
    assert!(!end.schedule.vsync);
    assert_eq!(end.schedule.due, None);
}
#[test]
fn step_start_clock_requests_only_its_initial_jump_then_remains_quiet() {
    let (mut engine, first) = boot_plan("    motion.animation.easing: step-start");
    assert_eq!(plan_colors(&first), [rgba(0x000000)]);
    assert!(first.schedule.vsync);
    let jumped = tick(&mut engine, 3.0);
    assert_eq!(plan_colors(&jumped), [rgba(0xFFFFFF)]);
    assert!(!jumped.schedule.vsync);
    assert_eq!(jumped.schedule.due, None);
    let held = tick(&mut engine, 52.0);
    assert!(held.frame.is_none());
    assert!(!held.schedule.vsync);
    assert_eq!(held.schedule.due, None);
}
#[test]
fn alternating_step_end_wakes_at_the_turn_then_requests_the_reverse_jump() {
    let (mut engine, first) = boot_plan(
        "    motion.animation.easing: step-end\n    motion.animation.repeat: 2\n    motion.animation.alternate: true",
    );
    assert_eq!(plan_colors(&first), [rgba(0x000000)]);
    assert!(!first.schedule.vsync);
    assert_eq!(first.schedule.due, Some(102.0));
    let turn = tick(&mut engine, 102.0);
    assert_eq!(plan_colors(&turn), [rgba(0xFFFFFF)]);
    assert!(turn.schedule.vsync);
    let reverse = tick(&mut engine, 103.0);
    assert_eq!(plan_colors(&reverse), [rgba(0x000000)]);
    assert!(!reverse.schedule.vsync);
    assert_eq!(reverse.schedule.due, None);
}
#[test]
fn repeated_step_end_with_no_interior_change_schedules_only_its_real_final_change() {
    let (mut engine, first) =
        boot_plan("    motion.animation.easing: step-end\n    motion.animation.repeat: 3");
    assert_eq!(plan_colors(&first), [rgba(0x000000)]);
    assert!(!first.schedule.vsync);
    assert_eq!(first.schedule.due, Some(302.0));
    let held = tick(&mut engine, 102.0);
    assert!(held.frame.is_none());
    assert!(!held.schedule.vsync);
    assert_eq!(held.schedule.due, Some(302.0));
    assert_eq!(plan_colors(&tick(&mut engine, 302.0)), [rgba(0xFFFFFF)]);
}
#[test]
fn later_duplicate_stop_wins_while_approaching_the_stop_and_at_the_stop() {
    let (mut engine, first) = boot_plan(
        "    motion.timeline: progress\n    motion.timeline.progress.value: 0.25\n    motion.animation.easing: linear\n    motion.keyframes: [{ at: 0.5, values: { appearance.fill.color: #FF0000 } }, { at: 0.5, values: { appearance.fill.color: #0000FF } }]",
    );
    assert_eq!(plan_colors(&first), [Rgba8 { r: 0, g: 0, b: 128, a: 255 }]);
    assert!(!first.schedule.vsync);
    let quiet = tick(&mut engine, 52.0);
    assert!(quiet.frame.is_none());
    let (_, at) = boot_plan(
        "    motion.timeline: progress\n    motion.timeline.progress.value: 0.5\n    motion.animation.easing: linear\n    motion.keyframes: [{ at: 0.5, values: { appearance.fill.color: #FF0000 } }, { at: 0.5, values: { appearance.fill.color: #0000FF } }]",
    );
    assert_eq!(plan_colors(&at), [rgba(0x0000FF)]);
}
