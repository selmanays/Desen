//! Authored timers through the engine's normal message and tick scheduler.

use super::*;

const ROOT: &str = "screens/app.dsn#app";

fn timer_program(source: &str) -> (Engine, bool) {
    let manifest = "desen 1\n\npackage test/timers\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
    let archive = crate::base::archive::Archive::from_entries(vec![
        crate::base::archive::Entry { path: "package.dsn".into(), bytes: manifest.as_bytes().to_vec() },
        crate::base::archive::Entry { path: "screens/app.dsn".into(), bytes: source.as_bytes().to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load result")
    };
    if result.ok {
        engine.send(launch(2.0, 300.0, 200.0));
        tick(&mut engine, 3.0);
    }
    (engine, result.ok)
}

#[test]
fn authored_after_enters_the_engine_and_runs_only_in_a_later_frame() {
    let (mut engine, loaded) = timer_program(
        r#"thing app
  geometry.size: 200
  state.local: { $count = 0 }
  interaction.keyboard.key("a"): after 0ms do increment $count
"#,
    );
    assert!(loaded, "the native runtime must accept after; BASE capability-entry boundary only");
    engine.send(key(10.0, 1, "a", false));
    tick(&mut engine, 11.0);
    assert_eq!(engine.state(ROOT, "count"), Some(n(0.0)));
    tick(&mut engine, 12.0);
    assert_eq!(engine.state(ROOT, "count"), Some(n(1.0)));
}

#[test]
fn authored_after_captures_let_and_event_but_reads_fresh_state() {
    let (mut engine, loaded) = timer_program(
        r#"thing app
  geometry.size: 200
  state.local: { $fresh = 1, $captured = "", $seen = 0 }
  interaction.keyboard.key("a"): [let $local = 7, after 20ms do [set $seen = $fresh + $local, set $captured = event.key]]
  interaction.keyboard.key("b"): set $fresh = 10
"#,
    );
    assert!(loaded, "after entry must be supported before capture behavior is proved");
    engine.send(key(10.0, 1, "a", false));
    tick(&mut engine, 11.0);
    engine.send(key(20.0, 2, "b", false));
    tick(&mut engine, 21.0);
    tick(&mut engine, 30.0);
    assert_eq!(engine.state(ROOT, "seen"), Some(n(17.0)));
    assert_eq!(engine.state(ROOT, "captured"), Some(text("a")));
}

#[test]
fn authored_every_coalesces_missed_due_times_and_cancel_never_reaches_the_shell() {
    let (mut engine, loaded) = timer_program(
        r#"thing app
  geometry.size: 200
  state.local: { $timer: handle<none>?, $count = 0, $seen: time? }
  interaction.keyboard.key("a"): set $timer = every 20ms do [increment $count, set $seen = now()]
  interaction.keyboard.key("c"): cancel $timer
"#,
    );
    assert!(loaded, "every entry must be supported before repeating behavior is proved");
    engine.send(key(10.0, 1, "a", false));
    tick(&mut engine, 11.0);
    tick(&mut engine, 109.0);
    assert_eq!(engine.state(ROOT, "count"), Some(n(1.0)));
    assert_eq!(engine.state(ROOT, "seen"), Some(Value::Time(90.0)));
    engine.send(key(110.0, 2, "c", false));
    let out = tick(&mut engine, 111.0);
    assert!(
        !out.requests
            .iter()
            .any(|request| matches!(request, Request::RequestCancel { .. } | Request::HttpCancel { .. }))
    );
    tick(&mut engine, 200.0);
    assert_eq!(engine.state(ROOT, "count"), Some(n(1.0)));
}

#[test]
fn authored_timer_creation_rolls_back_with_the_action_savepoint() {
    let (mut engine, loaded) = timer_program(
        r#"thing app
  geometry.size: 200
  state.local: { $count = 0, $bad = 0, $zero = 0 }
  interaction.keyboard.key("a"): [after 10ms do increment $count, set $bad = 1 / $zero]
"#,
    );
    assert!(loaded, "after entry must be supported before rollback behavior is proved");
    engine.send(key(10.0, 1, "a", false));
    let out = tick(&mut engine, 11.0);
    assert!(!out.diagnostics.is_empty());
    tick(&mut engine, 40.0);
    assert_eq!(engine.state(ROOT, "count"), Some(n(0.0)));
}

#[test]
fn authored_owner_unmount_cancels_the_timer_and_drops_its_body() {
    let (mut engine, loaded) = timer_program(
        r#"thing app
  geometry.size: 200
  state.local: { $shown = true, $timer: handle<none>?, $count = 0, $status = "" }
  interaction.keyboard.key("h"): set $shown = false
  network.response($timer): set $status = "{event.status}"

  thing owner
    existence.mounted: $shown
    lifecycle.create: set $timer = after 50ms do increment $count
"#,
    );
    assert!(loaded, "after entry must be supported before unmount behavior is proved");
    engine.send(key(10.0, 1, "h", false));
    tick(&mut engine, 11.0);
    tick(&mut engine, 60.0);
    assert_eq!(engine.state(ROOT, "count"), Some(n(0.0)));
    assert_eq!(engine.state(ROOT, "status"), Some(text("cancelled")));
}

#[test]
fn authored_debounce_uses_latest_capture_and_keeps_distinct_action_positions() {
    let (mut engine, loaded) = timer_program(
        r#"thing app
  geometry.size: 200
  state.local: { $last = "", $left = 0, $right = 0 }
  interaction.keyboard.key: debounce 20ms do set $last = event.key
  interaction.keyboard.key("z"): [debounce 20ms do increment $left, debounce 20ms do increment $right]
"#,
    );
    assert!(loaded, "debounce capability entry is the only BASE failure boundary");
    for (time, id, name) in [(10.0, 1, "a"), (20.0, 2, "b"), (25.0, 3, "z")] {
        engine.send(key(time, id, name, false));
        tick(&mut engine, time + 0.25);
    }
    tick(&mut engine, 40.0);
    assert_eq!(engine.state(ROOT, "last"), Some(text("")));
    tick(&mut engine, 45.0);
    assert_eq!(engine.state(ROOT, "last"), Some(text("z")));
    assert_eq!(engine.state(ROOT, "left"), Some(n(1.0)));
    assert_eq!(engine.state(ROOT, "right"), Some(n(1.0)));
}

#[test]
fn authored_throttle_runs_first_inline_and_trailing_with_the_latest_capture() {
    let (mut engine, loaded) = timer_program(
        r#"thing app
  geometry.size: 200
  state.local: { $count = 0, $last = "" }
  interaction.keyboard.key: throttle 20ms do [increment $count, set $last = event.key]
"#,
    );
    assert!(loaded, "throttle capability entry is the only BASE failure boundary");
    engine.send(key(10.0, 1, "a", false));
    tick(&mut engine, 11.0);
    assert_eq!(engine.state(ROOT, "count"), Some(n(1.0)));
    assert_eq!(engine.state(ROOT, "last"), Some(text("a")));
    for (time, id, name) in [(20.0, 2, "b"), (25.0, 3, "c")] {
        engine.send(key(time, id, name, false));
        tick(&mut engine, time + 0.25);
    }
    assert_eq!(engine.state(ROOT, "count"), Some(n(1.0)));
    tick(&mut engine, 30.0);
    assert_eq!(engine.state(ROOT, "count"), Some(n(2.0)));
    assert_eq!(engine.state(ROOT, "last"), Some(text("c")));
}

#[test]
fn authored_throttle_same_time_message_keeps_the_previous_trailing_callback() {
    let (mut engine, loaded) = timer_program(
        r#"thing app
  geometry.size: 200
  state.local: { $log = "" }
  interaction.keyboard.key: throttle 20ms do set $log = "{$log}{event.key}"
"#,
    );
    assert!(loaded, "throttle capability entry is the only BASE failure boundary");
    for (time, id, name) in [(10.0, 1, "a"), (20.0, 2, "b"), (30.0, 3, "c")] {
        engine.send(key(time, id, name, false));
        tick(&mut engine, time);
    }
    assert_eq!(engine.state(ROOT, "log"), Some(text("acb")));
    tick(&mut engine, 60.0);
    assert_eq!(engine.state(ROOT, "log"), Some(text("acb")));
}

#[test]
fn authored_timer_cancel_rolls_back_with_a_failed_handler() {
    let (mut engine, loaded) = timer_program(
        r#"thing app
  geometry.size: 200
  state.local: { $timer: handle<none>?, $count = 0, $bad = 0, $zero = 0 }
  interaction.keyboard.key("a"): set $timer = after 50ms do increment $count
  interaction.keyboard.key("c"): [cancel $timer, set $bad = 1 / $zero]
"#,
    );
    assert!(loaded, "after capability entry is the only BASE failure boundary");
    engine.send(key(10.0, 1, "a", false));
    tick(&mut engine, 11.0);
    engine.send(key(20.0, 2, "c", false));
    let out = tick(&mut engine, 21.0);
    assert!(!out.diagnostics.is_empty());
    tick(&mut engine, 60.0);
    assert_eq!(engine.state(ROOT, "count"), Some(n(1.0)));
}

#[test]
fn authored_keyed_timers_do_not_consume_public_handle_identities() {
    let (mut engine, loaded) = timer_program(
        r#"thing app
  geometry.size: 200
  state.local: { $first: handle<none>?, $second: handle<none>?, $count = 0 }
  interaction.keyboard.key("a"): [set $first = after 100ms do increment $count, debounce 10ms do increment $count, set $second = after 100ms do increment $count]
"#,
    );
    assert!(loaded, "timer capability entry is the only BASE failure boundary");
    engine.send(key(10.0, 1, "a", false));
    tick(&mut engine, 11.0);
    let Some(Value::Handle(first)) = engine.state(ROOT, "first") else { panic!("first handle") };
    let Some(Value::Handle(second)) = engine.state(ROOT, "second") else { panic!("second handle") };
    assert_eq!((first.id(), second.id()), (1, 2));
}

#[test]
fn authored_every_survives_a_failed_body_without_partial_writes() {
    let (mut engine, loaded) = timer_program(
        r#"thing app
  geometry.size: 200
  state.local: { $count = 0, $bad = 0, $divisor = 0 }
  interaction.keyboard.key("a"): every 20ms do [increment $count, set $bad = 1 / $divisor]
  interaction.keyboard.key("b"): set $divisor = 1
"#,
    );
    assert!(loaded, "every capability entry is the only BASE failure boundary");
    engine.send(key(10.0, 1, "a", false));
    tick(&mut engine, 11.0);
    let failed = tick(&mut engine, 30.0);
    assert!(!failed.diagnostics.is_empty());
    assert_eq!(engine.state(ROOT, "count"), Some(n(0.0)));
    engine.send(key(40.0, 2, "b", false));
    tick(&mut engine, 41.0);
    let recovered = tick(&mut engine, 50.0);
    assert!(recovered.diagnostics.is_empty());
    assert_eq!(engine.state(ROOT, "count"), Some(n(1.0)));
}
