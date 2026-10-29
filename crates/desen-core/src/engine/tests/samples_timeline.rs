//! Consumer foundation has the real constructors/scheduler; the missing
//! backend producers are the semantic RED boundary, not a missing API.
use super::*;

fn sampled_engine(source: &str, contract: &str, samples: &[(&str, &str)]) -> Engine {
    let manifest = "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
    let mut files = vec![("package.dsn", manifest), ("screens/app.dsn", source), ("contract.dsn", contract)];
    files.extend_from_slice(samples);
    let package = crate::compile::tests::package_of(&files);
    let running = running::Running::for_samples(&package, crate::runtime::SampleOptions::default()).unwrap();
    Engine::with_program(Box::new(running))
}
fn record(fields: &[(&str, Value)]) -> Value {
    Value::record(fields.iter().map(|(name, value)| (Rc::from(*name), value.clone())).collect())
}

#[test]
fn sampled_zero_delay_requests_created_by_data_handlers_wait_for_the_next_frame_snapshot() {
    let source = "thing app\n  geometry.size: 200\n  state.local: { $h: handle<none>?, $count = 0 }\n  lifecycle.create: set $h = invoke ping()\n  network.response($h): if event.status == success then [increment $count, if $count < 3 then set $h = invoke ping()]\n";
    let mut engine = sampled_engine(
        source,
        "action ping(): none\n",
        &[("samples/ping.dsn", "sample ping\n  delay: 0ms\n")],
    );
    engine.send(launch(2.0, 400.0, 300.0));
    tick(&mut engine, 3.0);
    assert_eq!(
        engine.state("screens/app.dsn#app", "count"),
        Some(Value::Number(0.0)),
        "new timed work was not in this frame's snapshot"
    );
    for (time, count) in [(4.0, 1.0), (5.0, 2.0), (6.0, 3.0)] {
        let out = tick(&mut engine, time);
        assert_eq!(engine.state("screens/app.dsn#app", "count"), Some(Value::Number(count)));
        assert!(
            !out.requests
                .iter()
                .any(|request| matches!(request, Request::Http(_) | Request::HttpCancel { .. }))
        );
        assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
    }
}

#[test]
fn sampled_deadline_precedes_a_later_input_and_observes_real_clock_epochs() {
    let source = "thing app\n  geometry.size: 200\n  state.local: { $h: handle<text>?, $log: list<{ kind: text, clock: time, at: time }> = [] }\n  interaction.focus.focusable: true\n  interaction.focus.autofocus: true\n  state.derived: { $clock = now(16ms) }\n  lifecycle.create: set $h = invoke echo(label: \"first\")\n  network.response($h): if event.status == success then add { kind: \"data\", clock: $clock, at: now() } to $log\n  interaction.keyboard.key(\"m\"): add { kind: \"input\", clock: $clock, at: now() } to $log\n  content.text.value: \"{$clock}\"\n";
    let mut engine = sampled_engine(
        source,
        "action echo(label: text): text\n",
        &[("samples/echo.dsn", "sample echo\n  result: $arguments.label\n  delay: 10ms\n")],
    );
    engine.send(launch(2.0, 400.0, 300.0));
    tick(&mut engine, 3.0);
    let app = engine.find("screens/app.dsn#app").expect("mounted sample owner");
    assert_eq!(engine.focused(), Some(app), "the actual keyboard input needs a focused target");
    engine.send(key(20.0, 701, "m", false));
    let out = tick(&mut engine, 21.0);
    let expected = Value::list(vec![
        record(&[("kind", Value::text("data")), ("clock", Value::Time(0.0)), ("at", Value::Time(12.0))]),
        record(&[("kind", Value::text("input")), ("clock", Value::Time(16.0)), ("at", Value::Time(20.0))]),
    ]);
    assert_eq!(engine.state("screens/app.dsn#app", "log"), Some(expected));
    assert!(out.diagnostics.is_empty(), "{:?}", out.diagnostics);
}
