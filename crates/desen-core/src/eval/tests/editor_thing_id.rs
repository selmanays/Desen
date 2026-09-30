//! An authored consumer builds a dynamic receiver and observes its lookup.

use super::*;
use crate::eval::package_map::written_value;
use crate::runtime::{Event, LaunchOptions, NoHost, Payload, Runtime, TaskKind};

#[test]
fn a_typed_consumer_builds_a_dynamic_read_that_tracks_ids_and_absence() {
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/receiver-consumer\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: consumer\n".to_vec()),
        ("pages/consumer.dsn".into(), include_bytes!("fixtures/editor-thing-id.dsn").to_vec()),
    ];
    let (package, diagnostics) = crate::check::check_files(&files);
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    let mut consumer = Runtime::new(&package.unwrap()).unwrap();
    let mut host = NoHost;
    consumer.launch(&mut host, LaunchOptions::headless(7, 0.0));
    assert!(consumer.take_diagnostics().is_empty());
    let root = consumer.find("screens/consumer.dsn#consumer").unwrap();
    assert_eq!(consumer.state(&mut host, root, "refusal"), Some(Value::None));
    let written = written_value(&consumer.state(&mut host, root, "edited").unwrap()).unwrap();
    let actual =
        &written.package.pages["home"].trees[0].things[0].property("content.text.value").unwrap().value;
    assert_eq!(
        actual,
        &crate::syntax::parse_value("content.text.value", "@{$wanted}.identity.name").unwrap()
    );
    let mut runtime = Runtime::new(&written.package).unwrap();
    runtime.launch(&mut host, LaunchOptions::headless(9, 0.0));
    let root = runtime.find("screens/home.dsn#home").unwrap();
    assert_eq!(runtime.state(&mut host, root, "seen"), Some(text("first")));
    for (time, key, wanted, expected) in [
        (1.0, "interaction.pointer.click", text("target-b"), text("second")),
        (2.0, "interaction.pointer.press", text("missing"), Value::None),
        (3.0, "interaction.pointer.release", Value::None, Value::None),
    ] {
        let mut event = Event::ontology(key).unwrap();
        let Event::Ontology { filters, .. } = &mut event else { unreachable!() };
        filters.push(("button".into(), Value::symbol("primary")));
        runtime.dispatch_event(
            &mut host,
            TaskKind::Input { activation: true },
            time,
            root,
            &event,
            &Payload::record(record(&[("button", Value::symbol("primary"))])),
        );
        assert_eq!(runtime.state(&mut host, root, "wanted"), Some(wanted));
        assert_eq!(runtime.state(&mut host, root, "seen"), Some(expected));
    }
    assert!(runtime.take_diagnostics().is_empty());
}
