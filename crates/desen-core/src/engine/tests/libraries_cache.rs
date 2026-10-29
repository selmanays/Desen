//! Identical immutable code shares storage; runtime worlds remain private.
use crate::runtime::{Event, LaunchOptions, NoHost, Payload, Runtime, TaskKind};
use crate::syntax::document::Package;
use crate::value::Value;

fn source(initial: usize) -> Package {
    let files = [
        ("package.dsn".to_string(), b"desen 1\n\npackage test/code\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n".to_vec()),
        ("pages/app.dsn".to_string(), format!("page app\n\nthing app\n  state.local: {{ $count: number = {initial} }}\n  structure.screen: true\n  interaction.pointer.click: set $count = $count + 1\n").into_bytes()),
    ];
    crate::syntax::parse_package(&files).0.unwrap()
}

#[test]
fn identical_runtime_code_is_shared_with_independent_state() {
    let package = source(0);
    crate::compile::take_runtime_code_work();
    let mut first = Runtime::new(&package).unwrap();
    let mut second = Runtime::new(&package.clone()).unwrap();
    let work = crate::compile::take_runtime_code_work();
    assert_eq!(
        work,
        (1, first.program().defs.len()),
        "the actual native lowerer should run once for shared immutable code"
    );
    assert!(
        std::ptr::eq(first.program(), second.program()),
        "identical immutable native code was duplicated"
    );
    let mut host = NoHost;
    first.launch(&mut host, LaunchOptions::headless(7, 1.0));
    second.launch(&mut host, LaunchOptions::headless(7, 1.0));
    let a = first.find("screens/app.dsn#app").unwrap();
    let b = second.find("screens/app.dsn#app").unwrap();
    first.dispatch_event(
        &mut host,
        TaskKind::Input { activation: true },
        2.0,
        a,
        &Event::ontology("interaction.pointer.click").unwrap(),
        &Payload::none(),
    );
    assert_eq!(first.state(&mut host, a, "count"), Some(Value::Number(1.0)));
    assert_eq!(second.state(&mut host, b, "count"), Some(Value::Number(0.0)));
}

#[test]
fn changed_source_never_reuses_older_compiled_code() {
    let original = source(4);
    let first = Runtime::new(&original).unwrap();
    let repeated = Runtime::new(&original.clone()).unwrap();
    assert!(
        std::ptr::eq(first.program(), repeated.program()),
        "identical immutable native code was duplicated"
    );
    let changed = Runtime::new(&source(8)).unwrap();
    assert!(
        !std::ptr::eq(first.program(), changed.program()),
        "different authored defaults reused stale code"
    );
}
