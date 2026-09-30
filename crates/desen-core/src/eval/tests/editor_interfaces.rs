//! An ordinary design builds interface declarations through the typed bridge.

use super::*;

#[test]
fn an_authored_consumer_builds_parameters_events_and_persistence() {
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/interface-consumer\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: consumer\n".to_vec()),
        ("pages/consumer.dsn".into(), include_bytes!("fixtures/editor-interfaces.dsn").to_vec()),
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
    let template = written.package.templates["card"].root().unwrap();
    assert_eq!(
        template.property("structure.parameters").unwrap().value,
        crate::syntax::parse_value(
            "structure.parameters",
            "{ $param1: text = \"Hello\", $param2: bind boolean = false }"
        )
        .unwrap()
    );
    assert_eq!(
        template.property("events.custom").unwrap().value,
        crate::syntax::parse_value("events.custom", "[event-1]").unwrap()
    );
    let screen = written.package.pages["home"].trees[0].root().unwrap();
    assert_eq!(
        screen.property("state.persistence").unwrap().value,
        crate::syntax::parse_value("state.persistence", "{ $count key \"count\" }").unwrap()
    );
    let mut runtime = Runtime::new(&written.package).unwrap();
    runtime.launch(&mut host, LaunchOptions::headless(7, 0.0));
    let instance = runtime.find("screens/home.dsn#home/instance").unwrap();
    assert_eq!(
        runtime.leaf(&mut host, instance, crate::schema::Leaf::of("content.text.value").unwrap()),
        Value::text("Hello")
    );
    assert!(runtime.take_diagnostics().is_empty());
}
