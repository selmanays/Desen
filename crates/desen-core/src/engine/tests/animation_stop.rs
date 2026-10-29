//! Observable M5 handoff and successful inner-commit observation.
use super::package::MANIFEST;
use super::*;
fn stop_engine(root: &str, extra: &str) -> (Engine, TickOutput) {
    let defaults = [
        ("motion.animation.from", "    motion.animation.from: { appearance.fill.color: #000000 }\n"),
        ("motion.animation.to", "    motion.animation.to: { appearance.fill.color: #FFFFFF }\n"),
        ("motion.animation.duration", "    motion.animation.duration: 100ms\n"),
        ("motion.animation.easing", "    motion.animation.easing: linear\n"),
        ("motion.animation.play", "    motion.animation.play: $play\n"),
        ("motion.transition.duration", "    motion.transition.duration: 100ms\n"),
        ("motion.transition.easing", "    motion.transition.easing: linear\n"),
    ]
    .into_iter()
    .filter(|(key, _)| {
        !extra.lines().any(|line| line.trim_start().split_once(':').is_some_and(|(path, _)| path == *key))
    })
    .map(|(_, line)| line)
    .collect::<String>();
    let source = format!(
        "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: {{ $play = true }}\n  interaction.pointer.click: set $play = false\n{root}\n  thing dot\n    geometry.size.width: 40\n    geometry.size.height: 40\n    appearance.fill.color: #000000\n{defaults}{extra}\n"
    );
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", &source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    let out = tick(&mut engine, 2.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    (engine, out)
}
fn stop_colors(out: &TickOutput) -> Vec<Rgba8> {
    assert!(out.frame.is_some(), "an observable changed frame");
    rect_fills(&frame_parts(out))
}
fn stop_gray(value: u8) -> Rgba8 {
    Rgba8 { r: value, g: value, b: value, a: 255 }
}
#[test]
fn stopping_clock_animation_transitions_from_its_actual_trajectory_at_the_changed_frame() {
    let (mut engine, _) = stop_engine("", "");
    assert_eq!(stop_colors(&tick(&mut engine, 52.0)), [stop_gray(128)]);
    click(&mut engine, 60.0, 1, 10.0, 10.0);
    let stop = tick(&mut engine, 102.0);
    assert_eq!(
        stop_colors(&stop),
        [stop_gray(255)],
        "freeze includes the old first-frame origin and its elapsed time"
    );
    assert!(stop.schedule.vsync);
    assert_eq!(stop_colors(&tick(&mut engine, 152.0)), [stop_gray(128)]);
    let end = tick(&mut engine, 202.0);
    assert_eq!(stop_colors(&end), [stop_gray(0)]);
    assert!(!end.schedule.vsync);
}
#[test]
fn removing_progress_stops_transitions_from_the_actual_previous_progress_value() {
    let (mut engine, first) = stop_engine(
        "",
        "    motion.timeline: progress\n    motion.timeline.progress.value: 0.5\n    motion.animation.from: $play ? { appearance.fill.color: #FFFFFF } : {}\n    motion.animation.to: $play ? { appearance.fill.color: #FFFFFF } : {}",
    );
    assert_eq!(stop_colors(&first), [stop_gray(255)]);
    click(&mut engine, 60.0, 1, 10.0, 10.0);
    let stop = tick(&mut engine, 102.0);
    assert!(stop.frame.is_none());
    assert!(stop.schedule.vsync);
    assert_eq!(stop_colors(&tick(&mut engine, 152.0)), [stop_gray(128)]);
}
#[test]
fn an_authored_none_endpoint_is_a_real_animation_value_when_it_hands_off() {
    let (mut engine, first) = stop_engine(
        "",
        "    motion.timeline: progress\n    motion.timeline.progress.value: 1\n    motion.animation.from: $play ? { appearance.fill.color: none } : {}\n    motion.animation.to: $play ? { appearance.fill.color: none } : {}",
    );
    assert!(rect_fills(&frame_parts(&first)).is_empty());
    click(&mut engine, 60.0, 1, 10.0, 10.0);
    let stop = tick(&mut engine, 102.0);
    assert!(stop.frame.is_none());
    assert!(stop.schedule.vsync);
    assert_eq!(stop_colors(&tick(&mut engine, 152.0)), [Rgba8 { r: 0, g: 0, b: 0, a: 128 }]);
}
#[test]
fn an_uncovered_animation_stop_jumps_to_source_without_requesting_transition_frames() {
    let (mut engine, first) = stop_engine(
        "",
        "    motion.animation.from: { appearance.fill.color: #FFFFFF }\n    motion.transition.duration: 0ms",
    );
    assert_eq!(stop_colors(&first), [stop_gray(255)]);
    click(&mut engine, 60.0, 1, 10.0, 10.0);
    let stop = tick(&mut engine, 102.0);
    assert_eq!(stop_colors(&stop), [stop_gray(0)]);
    assert!(!stop.schedule.vsync);
    assert_eq!(stop.schedule.due, None);
}
#[test]
fn watcher_commits_that_stop_then_restart_play_in_one_task_restart_the_real_clock() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $play = true, $restart = false }\n  interaction.pointer.click: set $restart = true\n  logic.when($restart): set $play = false\n  logic.when(not $play): set $play = true\n\n  thing dot\n    geometry.size.width: 40\n    geometry.size.height: 40\n    appearance.fill.color: #000000\n    motion.animation.from: { appearance.fill.color: #000000 }\n    motion.animation.to: { appearance.fill.color: #FFFFFF }\n    motion.animation.duration: 100ms\n    motion.animation.easing: linear\n    motion.animation.play: $play\n";
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    assert_eq!(stop_colors(&tick(&mut engine, 52.0)), [stop_gray(128)]);
    click(&mut engine, 60.0, 1, 10.0, 10.0);
    let restarted = tick(&mut engine, 102.0);
    assert_eq!(engine.state("screens/app.dsn#app", "play"), Some(Value::Boolean(true)));
    assert_eq!(stop_colors(&restarted), [stop_gray(0)]);
    assert_eq!(stop_colors(&tick(&mut engine, 152.0)), [stop_gray(128)]);
}
#[test]
fn intermediate_watcher_commits_restarting_the_same_final_target_restart_delay() {
    let source = "thing app\n  geometry.size.width: 400\n  geometry.size.height: 300\n  state.local: { $count = 0, $color = #000000 }\n  interaction.pointer.click: increment $count\n  logic.when($count == 1): set $color = #FFFFFF\n  logic.when($count == 2): set $color = #FF0000\n  logic.when($color == #FF0000): set $color = #FFFFFF\n\n  thing dot\n    geometry.size.width: 40\n    geometry.size.height: 40\n    appearance.fill.color: $color\n    motion.transition.duration: 100ms\n    motion.transition.delay: 100ms\n    motion.transition.easing: linear\n";
    let package =
        crate::compile::tests::package_of(&[("package.dsn", MANIFEST), ("screens/app.dsn", source)]);
    let mut engine = Engine::with_program(Box::new(running::Running::new(&package).unwrap()));
    engine.send(launch(1.0, 400.0, 300.0));
    tick(&mut engine, 2.0);
    click(&mut engine, 10.0, 1, 10.0, 10.0);
    let first = tick(&mut engine, 12.0);
    assert!(first.frame.is_none());
    assert_eq!(first.schedule.due, Some(112.0));
    click(&mut engine, 60.0, 3, 10.0, 10.0);
    let same_target = tick(&mut engine, 62.0);
    assert_eq!(engine.state("screens/app.dsn#app", "color"), Some(hex(0xFFFFFF)));
    assert!(same_target.frame.is_none());
    assert_eq!(same_target.schedule.due, Some(162.0));
    let old_due = tick(&mut engine, 112.0);
    assert!(old_due.frame.is_none());
    assert_eq!(old_due.schedule.due, Some(162.0));
}
