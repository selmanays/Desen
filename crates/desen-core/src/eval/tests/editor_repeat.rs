//! An ordinary authored design builds repeat and text expressions.

use super::*;

#[test]
fn an_authored_consumer_builds_repeats_indexes_and_interpolated_text() {
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/repeat-consumer\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: consumer\n".to_vec()),
        ("pages/consumer.dsn".into(), include_bytes!("fixtures/editor-repeat.dsn").to_vec()),
    ];
    let (package, diagnostics) = crate::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    use crate::runtime::{LaunchOptions, NoHost, Runtime};
    let mut consumer = Runtime::new(&package.unwrap()).unwrap();
    let mut host = NoHost;
    consumer.launch(&mut host, LaunchOptions::headless(7, 0.0));
    assert!(consumer.take_diagnostics().is_empty());
    let root = consumer.find("screens/consumer.dsn#consumer").unwrap();
    assert_eq!(consumer.state(&mut host, root, "refusal"), Some(Value::None));
    let edited = consumer.state(&mut host, root, "edited").unwrap();
    let written = crate::eval::package_map::written_value(&edited).unwrap();
    let mut runtime = Runtime::new(&written.package).unwrap();
    runtime.launch(&mut host, LaunchOptions::headless(7, 0.0));
    for (identity, expected) in [
        ("screens/home.dsn#home/row[\"A\"]", "Value A"),
        ("screens/home.dsn#home/row[\"B\"]", "Value B"),
        ("screens/home.dsn#home/first", "A"),
    ] {
        let thing = runtime.find(identity).unwrap_or_else(|| panic!("{identity}"));
        assert_eq!(
            runtime.leaf(&mut host, thing, crate::schema::Leaf::of("content.text.value").unwrap()),
            Value::text(expected),
        );
    }
    assert!(runtime.take_diagnostics().is_empty());
}
