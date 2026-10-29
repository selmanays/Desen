//! Change transitions through actual source commits and observable frames.
use super::package::MANIFEST;
use super::*;
fn boot_transition(root: &str, extra: &str) -> (Engine, TickOutput) {
    let easing = if extra.lines().any(|line| line.trim_start().starts_with("motion.transition.easing:")) {
        ""
    } else {
        "    motion.transition.easing: linear\n"
    };
    let source = format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: {{ $color = #000000 }}\n  interaction.pointer.click: set $color = #FFFFFF\n{root}\n  thing dot\n    geometry.size.width: 40\n    geometry.size.height: 40\n    appearance.fill.color: $color\n    motion.transition.duration: 100ms\n{easing}{extra}\n"
    );
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", &source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, 2.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    (engine, out)
}
fn transition_colors(out: &TickOutput) -> Vec<Rgba8> {
    assert!(out.frame.is_some(), "an observable changed frame");
    rect_fills(&frame_parts(out))
}
fn transition_gray(value: u8) -> Rgba8 {
    Rgba8 { r: value, g: value, b: value, a: 255 }
}
#[test]
fn a_committed_source_change_transitions_from_the_first_changed_frame_without_changing_self() {
    let (mut engine, first) = boot_transition("", "");
    assert_eq!(transition_colors(&first), [transition_gray(0)]);
    assert!(!first.schedule.vsync, "initial values do not transition");
    click(&mut engine, 10.0, 1, 10.0, 10.0);
    let start = tick(&mut engine, 102.0);
    assert!(start.frame.is_none(), "u0 keeps the already painted value");
    assert!(start.schedule.vsync);
    let dot = engine.find("screens/app.dsn#app/dot").unwrap();
    let geometry = engine.pipeline.geometry();
    assert_eq!(engine.program.leaf(&geometry, dot, crate::leaf!("appearance.fill.color")), hex(0xFFFFFF));
    assert_eq!(transition_colors(&tick(&mut engine, 152.0)), [transition_gray(128)]);
    let end = tick(&mut engine, 202.0);
    assert_eq!(transition_colors(&end), [transition_gray(255)]);
    assert!(!end.schedule.vsync);
}
#[test]
fn a_second_commit_retargets_from_the_old_run_at_the_actual_frame_time() {
    let (mut engine, _) = boot_transition("  interaction.keyboard.key(\"r\"): set $color = #FF0000\n", "");
    click(&mut engine, 10.0, 1, 10.0, 10.0);
    tick(&mut engine, 12.0);
    assert_eq!(transition_colors(&tick(&mut engine, 62.0)), [transition_gray(128)]);
    engine.send(key(70.0, 3, "r", false));
    let retarget = tick(&mut engine, 112.0);
    assert_eq!(
        transition_colors(&retarget),
        [transition_gray(255)],
        "the previous run reaches white at this frame, instead of restarting from an older painted gray"
    );
    assert_eq!(transition_colors(&tick(&mut engine, 162.0)), [Rgba8 { r: 255, g: 128, b: 128, a: 255 }]);
}
#[test]
fn a_new_target_during_delay_restarts_that_delay_from_its_actual_frame() {
    let (mut engine, _) = boot_transition(
        "  interaction.keyboard.key(\"r\"): set $color = #FF0000\n",
        "    motion.transition.delay: 100ms",
    );
    click(&mut engine, 10.0, 1, 10.0, 10.0);
    let waiting = tick(&mut engine, 12.0);
    assert!(waiting.frame.is_none());
    assert!(!waiting.schedule.vsync);
    assert_eq!(waiting.schedule.due, Some(112.0));
    engine.send(key(60.0, 3, "r", false));
    let retarget = tick(&mut engine, 62.0);
    assert!(retarget.frame.is_none());
    assert_eq!(retarget.schedule.due, Some(162.0));
    assert!(!retarget.schedule.vsync);
    let old_due = tick(&mut engine, 112.0);
    assert!(old_due.frame.is_none());
    assert_eq!(old_due.schedule.due, Some(162.0));
    let start = tick(&mut engine, 162.0);
    assert!(start.frame.is_none());
    assert!(start.schedule.vsync);
    assert_eq!(transition_colors(&tick(&mut engine, 212.0)), [Rgba8 { r: 128, g: 0, b: 0, a: 255 }]);
}
#[test]
fn explicitly_excluded_properties_jump_and_the_selected_property_still_transitions() {
    let (mut engine, _) = boot_transition(
        "",
        "    motion.transition.properties: [appearance.fill.color]\n    geometry.transform.translate.x: $color == #FFFFFF ? 20 : 0",
    );
    click(&mut engine, 10.0, 1, 10.0, 10.0);
    let start = tick(&mut engine, 12.0);
    assert_eq!(transition_colors(&start), [transition_gray(0)]);
    assert!(start.schedule.vsync);
    let dot = engine.find("screens/app.dsn#app/dot").unwrap();
    assert_eq!(bounds(&engine, dot).x, 20.0);
    assert_eq!(transition_colors(&tick(&mut engine, 62.0)), [transition_gray(128)]);
}
#[test]
fn step_end_change_transition_schedules_its_exact_endpoint_without_busy_frames() {
    let (mut engine, _) = boot_transition("", "    motion.transition.easing: step-end");
    click(&mut engine, 10.0, 1, 10.0, 10.0);
    let start = tick(&mut engine, 12.0);
    assert!(start.frame.is_none());
    assert!(!start.schedule.vsync);
    assert_eq!(start.schedule.due, Some(112.0));
    let held = tick(&mut engine, 62.0);
    assert!(held.frame.is_none());
    assert!(!held.schedule.vsync);
    assert_eq!(held.schedule.due, Some(112.0));
    let end = tick(&mut engine, 112.0);
    assert_eq!(transition_colors(&end), [transition_gray(255)]);
    assert!(!end.schedule.vsync);
    assert_eq!(end.schedule.due, None);
}
#[test]
fn spring_transition_keeps_running_past_duration_until_the_spec_settling_frame() {
    let (mut engine, _) = boot_transition("", "    motion.transition.easing: spring");
    click(&mut engine, 10.0, 1, 10.0, 10.0);
    tick(&mut engine, 12.0);
    let nominal = tick(&mut engine, 112.0);
    assert!(nominal.schedule.vsync, "critical damping has not met both M7 thresholds at one duration");
    assert!(transition_colors(&nominal)[0].r < 255);
    let settled = tick(&mut engine, 312.0);
    assert_eq!(transition_colors(&settled), [transition_gray(255)]);
    assert!(!settled.schedule.vsync);
    let quiet = tick(&mut engine, 412.0);
    assert!(quiet.frame.is_none());
    assert!(!quiet.schedule.vsync);
}

#[test]
fn initial_geometry_feedback_sets_the_baseline_before_later_commits_transition() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $flipped = false }\n  interaction.pointer.click: set $flipped = true\n\n  thing dot\n    geometry.size.width: 40\n    geometry.size.height: 40\n    appearance.fill.color: $flipped ? #000000 : (self.geometry.space.bounds(local).width > 0 ? #FFFFFF : #000000)\n    motion.transition.duration: 100ms\n    motion.transition.easing: linear\n";
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let first = tick(&mut engine, 2.0);
    assert!(first.diagnostics.is_empty(), "{:#?}", first.diagnostics);
    assert_eq!(
        transition_colors(&first),
        [transition_gray(255)],
        "initial readout feedback is an initial value"
    );
    assert!(!first.schedule.vsync);
    click(&mut engine, 10.0, 1, 10.0, 10.0);
    let start = tick(&mut engine, 12.0);
    assert!(start.frame.is_none());
    assert!(start.schedule.vsync);
    assert_eq!(transition_colors(&tick(&mut engine, 62.0)), [transition_gray(128)]);
}
