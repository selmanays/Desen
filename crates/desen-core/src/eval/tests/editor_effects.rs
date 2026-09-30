//! An ordinary authored consumer builds lexical and event actions.

use super::*;
use crate::eval::package_map::written_value;
use crate::runtime::{LaunchOptions, NoHost, Runtime};

#[test]
fn a_typed_consumer_builds_a_let_and_emit_then_the_authored_package_runs_them() {
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/effect-consumer\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: consumer\n".to_vec()),
        ("pages/consumer.dsn".into(), include_bytes!("fixtures/editor-effects.dsn").to_vec()),
    ];
    let (package, diagnostics) = crate::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    let mut runtime = Runtime::new(&package.unwrap()).unwrap();
    let mut host = NoHost;
    runtime.launch(&mut host, LaunchOptions::headless(7, 0.0));
    assert!(runtime.take_diagnostics().is_empty());
    let root = runtime.find("screens/consumer.dsn#consumer").unwrap();
    assert_eq!(runtime.state(&mut host, root, "refusal"), Some(Value::None));
    let written = written_value(&runtime.state(&mut host, root, "edited").unwrap()).unwrap();
    let value = &written.package.pages["home"].trees[0].things[0].property("lifecycle.mount").unwrap().value;
    let expected = crate::syntax::parse_value(
        "lifecycle.mount",
        "[let $snapshot = 5, emit submit { count: $snapshot }]",
    )
    .unwrap();
    assert_eq!(*value, crate::syntax::normal::normalize_value(&expected));
    let mut produced = Runtime::new(&written.package).unwrap();
    produced.launch(&mut host, LaunchOptions::headless(9, 0.0));
    assert!(produced.take_diagnostics().is_empty());
    let root = produced.find("screens/home.dsn#home").unwrap();
    assert_eq!(produced.state(&mut host, root, "count"), Some(Value::Number(5.0)));
}
