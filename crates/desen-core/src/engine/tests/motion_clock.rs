//! Existing Engine entry points: actual frame timestamps, task edges and output.
use super::package::MANIFEST;
use super::*;
fn boot_clock(app: &str, first: f64) -> (Engine, TickOutput) {
    let package = crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", app)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, first);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    (engine, out)
}
fn clock_design(root: &str, extra: &str) -> String {
    format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n{root}\n  thing dot\n    geometry.size.width: 40\n    geometry.size.height: 40\n    appearance.fill.color: #123456\n    motion.animation.from: {{ appearance.fill.color: #000000 }}\n    motion.animation.to: {{ appearance.fill.color: #FFFFFF }}\n    motion.animation.duration: 100ms\n    motion.animation.easing: linear\n{extra}\n"
    )
}
fn colors(out: &TickOutput) -> Vec<Rgba8> {
    assert!(out.frame.is_some(), "an observable changed frame");
    rect_fills(&frame_parts(out))
}
fn gray(value: u8) -> Rgba8 {
    Rgba8 { r: value, g: value, b: value, a: 255 }
}
#[test]
fn clock_animation_starts_at_the_first_painted_frame_and_stops_requesting_frames_at_its_end() {
    let (mut engine, first) = boot_clock(&clock_design("", ""), 100.0);
    assert_eq!(colors(&first), [gray(0)]);
    assert!(first.schedule.vsync);
    assert_eq!(colors(&tick(&mut engine, 150.0)), [gray(128)]);
    let end = tick(&mut engine, 200.0);
    assert_eq!(colors(&end), [gray(255)]);
    assert!(!end.schedule.vsync);
    let quiet = tick(&mut engine, 250.0);
    assert!(quiet.frame.is_none());
    assert!(!quiet.schedule.vsync);
}
#[test]
fn clock_delay_keeps_source_then_wakes_at_its_authored_boundary() {
    let (mut engine, first) = boot_clock(&clock_design("", "    motion.animation.delay: 100ms"), 2.0);
    assert_eq!(colors(&first), [rgba(0x123456)]);
    assert!(!first.schedule.vsync);
    assert_eq!(first.schedule.due, Some(102.0));
    let early = tick(&mut engine, 52.0);
    assert!(early.frame.is_none());
    assert!(!early.schedule.vsync);
    assert_eq!(early.schedule.due, Some(102.0));
    assert_eq!(colors(&tick(&mut engine, 102.0)), [gray(0)]);
    assert_eq!(colors(&tick(&mut engine, 152.0)), [gray(128)]);
}
#[test]
fn fractional_repeat_and_alternate_hold_the_actual_partial_endpoint() {
    let (mut engine, _) = boot_clock(
        &clock_design("", "    motion.animation.repeat: 1.5\n    motion.animation.alternate: true"),
        2.0,
    );
    assert_eq!(colors(&tick(&mut engine, 102.0)), [gray(255)]);
    let end = tick(&mut engine, 152.0);
    assert_eq!(colors(&end), [gray(128)]);
    assert!(!end.schedule.vsync);
    let quiet = tick(&mut engine, 202.0);
    assert!(quiet.frame.is_none());
    assert!(!quiet.schedule.vsync);
}
#[test]
fn zero_repeat_stays_idle_until_the_same_animation_is_enabled() {
    let source = clock_design(
        "  state.local: { $repeat = 0 }\n  interaction.pointer.click: set $repeat = 1\n",
        "    motion.animation.repeat: $repeat",
    );
    let (mut engine, first) = boot_clock(&source, 2.0);
    assert_eq!(colors(&first), [rgba(0x123456)]);
    assert!(!first.schedule.vsync);
    assert_eq!(first.schedule.due, None);
    let quiet = tick(&mut engine, 52.0);
    assert!(quiet.frame.is_none());
    assert!(!quiet.schedule.vsync);
    click(&mut engine, 60.0, 1, 10.0, 10.0);
    let active = tick(&mut engine, 102.0);
    assert_eq!(colors(&active), [gray(0)]);
    assert!(active.schedule.vsync);
}
#[test]
fn play_false_then_true_in_separate_tasks_before_one_frame_restarts_at_that_frame() {
    let source = clock_design(
        "  state.local: { $play = true }\n  interaction.pointer.click: toggle $play\n",
        "    motion.animation.play: $play",
    );
    let (mut engine, _) = boot_clock(&source, 2.0);
    assert_eq!(colors(&tick(&mut engine, 52.0)), [gray(128)]);
    click(&mut engine, 60.0, 1, 10.0, 10.0);
    click(&mut engine, 61.0, 3, 10.0, 10.0);
    let restart = tick(&mut engine, 102.0);
    assert_eq!(colors(&restart), [gray(0)]);
    assert!(restart.schedule.vsync);
    assert_eq!(engine.state("screens/app.dsn#app", "play"), Some(Value::Boolean(true)));
    assert_eq!(colors(&tick(&mut engine, 152.0)), [gray(128)]);
}
#[test]
fn duration_changes_during_a_run_preserve_elapsed_time() {
    let source = clock_design(
        "  state.local: { $duration = 100ms }\n  interaction.pointer.click: set $duration = 200ms\n",
        "",
    )
    .replace("motion.animation.duration: 100ms", "motion.animation.duration: $duration");
    let (mut engine, _) = boot_clock(&source, 2.0);
    assert_eq!(colors(&tick(&mut engine, 52.0)), [gray(128)]);
    click(&mut engine, 60.0, 1, 10.0, 10.0);
    assert_eq!(
        colors(&tick(&mut engine, 152.0)),
        [gray(191)],
        "150 ms elapsed over the changed 200 ms duration"
    );
}
#[test]
fn effective_visibility_false_then_true_between_frames_restarts_clock_motion() {
    let source = clock_design(
        "  state.local: { $shown = true }\n  interaction.pointer.click: toggle $shown\n",
        "    existence.visible: $shown",
    );
    let (mut engine, _) = boot_clock(&source, 2.0);
    assert_eq!(colors(&tick(&mut engine, 52.0)), [gray(128)]);
    click(&mut engine, 60.0, 1, 10.0, 10.0);
    click(&mut engine, 61.0, 3, 100.0, 100.0);
    assert_eq!(colors(&tick(&mut engine, 102.0)), [gray(0)]);
}
#[test]
fn an_infinite_animation_with_equal_relevant_stops_produces_no_idle_frames_or_vsync() {
    let source = clock_design("", "    motion.animation.repeat: infinite").replace(
        "motion.animation.to: { appearance.fill.color: #FFFFFF }",
        "motion.animation.to: { appearance.fill.color: #000000 }",
    );
    let (mut engine, first) = boot_clock(&source, 2.0);
    assert_eq!(colors(&first), [gray(0)]);
    assert!(!first.schedule.vsync);
    let quiet = tick(&mut engine, 52.0);
    assert!(quiet.frame.is_none());
    assert!(!quiet.schedule.vsync);
    assert_eq!(quiet.schedule.due, None);
}
