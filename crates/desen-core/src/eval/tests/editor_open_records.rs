//! An ordinary design reaches open records through the same public bridge.

use super::*;

#[test]
fn an_authored_consumer_builds_literal_map_keys_and_untyped_records() {
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/open-record-consumer\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: consumer\n".to_vec()),
        ("pages/consumer.dsn".into(), include_bytes!("fixtures/editor-open-records.dsn").to_vec()),
    ];
    let (package, diagnostics) = crate::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    use crate::runtime::{LaunchOptions, NoHost, Runtime};
    let mut host = NoHost;
    let mut consumer = Runtime::new(&package.unwrap()).unwrap();
    consumer.launch(&mut host, LaunchOptions::headless(7, 0.0));
    assert!(consumer.take_diagnostics().is_empty());
    let root = consumer.find("screens/consumer.dsn#consumer").unwrap();
    assert_eq!(consumer.state(&mut host, root, "refusal"), Some(Value::None));
    let edited = consumer.state(&mut host, root, "edited").unwrap();
    let written = crate::eval::package_map::written_value(&edited).unwrap();
    let source = crate::syntax::format_package(&written.package);
    assert!(source.iter().any(|(_, source)| source.contains("bag: { \"user/profile\": \"Ada\" }")));
    let mut runtime = Runtime::new(&written.package).unwrap();
    runtime.launch(&mut host, LaunchOptions::headless(7, 0.0));
    let root = runtime.find("screens/home.dsn#home").unwrap();
    assert_eq!(runtime.state(&mut host, root, "summary"), Some(record(&[("caption", text("Open record"))])));
    assert!(runtime.take_diagnostics().is_empty());
}
