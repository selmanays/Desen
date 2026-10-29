//! Running dependencies use the native compiler's alias-path scoping.

use super::*;
use crate::base::archive::{Archive, Entry};

fn manifest(identity: &str, version: &str, entry: Option<&str>, uses: &str) -> String {
    let entry = entry.map(|name| format!("  entry: {name}\n")).unwrap_or_default();
    format!("desen 1\n\npackage {identity}\n  version: \"{version}\"\n  engine: \"1.0\"\n{entry}{uses}")
}

fn load_sources(files: &[(&str, &str)]) -> (Engine, desen_frame::LoadResult) {
    let entries = files
        .iter()
        .map(|(path, text)| Entry { path: path.to_string(), bytes: text.as_bytes().to_vec() })
        .collect();
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("a load result")
    };
    (engine, result)
}

#[test]
fn vendored_library_handlers_and_local_overrides_run_in_distinct_instances() {
    let app = manifest("test/app", "0.0.0", Some("app"), "  uses\n    ui: \"acme/ui@0.1.0\"\n");
    let library = manifest("acme/ui", "0.1.0", None, "");
    let (mut engine, result) = load_sources(&[
        ("package.dsn", &app),
        (
            "pages/app.dsn",
            "page app\n\nthing app\n  layout.flow: vertical\n  structure.screen: true\n\n  thing first\n    start: 4\n    structure.instance: ui::counter\n\n  thing second\n    start: 8\n    structure.instance: ui::counter\n",
        ),
        ("packages/ui/package.dsn", &library),
        (
            "packages/ui/templates/counter.dsn",
            "thing counter\n  structure.template: true\n  structure.parameters: { $start: number = 0 }\n  state.local: { $count: number = $start }\n  content.text.value: \"{$count}\"\n  lifecycle.mount: set $count = $count + 1\n",
        ),
    ]);
    assert!(result.ok, "{:#?}", result.diagnostics);
    engine.send(launch(2.0, 400.0, 300.0));
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    assert_eq!(engine.state("screens/app.dsn#app/first", "count"), Some(Value::Number(5.0)));
    assert_eq!(engine.state("screens/app.dsn#app/second", "count"), Some(Value::Number(9.0)));
}

#[test]
fn a_missing_dependency_reports_its_missing_vendor_folder() {
    let app = manifest("test/app", "0.0.0", Some("app"), "  uses\n    ui: \"acme/ui@0.1.0\"\n");
    let (_, result) = load_sources(&[
        ("package.dsn", &app),
        ("pages/app.dsn", "page app\n\nthing app\n  structure.screen: true\n"),
    ]);
    assert!(!result.ok);
    assert!(result.diagnostics.iter().any(|d| d.code == "D6111"), "{:#?}", result.diagnostics);
}

#[test]
fn a_dependency_manifest_must_match_its_exact_pin() {
    let app = manifest("test/app", "0.0.0", Some("app"), "  uses\n    ui: \"acme/ui@0.1.0\"\n");
    let wrong = manifest("acme/ui", "0.2.0", None, "");
    let (_, result) = load_sources(&[
        ("package.dsn", &app),
        ("pages/app.dsn", "page app\n\nthing app\n  structure.screen: true\n"),
        ("packages/ui/package.dsn", &wrong),
    ]);
    assert!(!result.ok);
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.code == "D6111" && d.message.starts_with("packages/ui/package.dsn:")),
        "{:#?}",
        result.diagnostics
    );
}

#[test]
fn a_uses_dependency_cannot_smuggle_a_screen() {
    let app = manifest("test/app", "0.0.0", Some("app"), "  uses\n    ui: \"acme/ui@0.1.0\"\n");
    let library = manifest("acme/ui", "0.1.0", None, "");
    let (_, result) = load_sources(&[
        ("package.dsn", &app),
        ("pages/app.dsn", "page app\n\nthing app\n  structure.screen: true\n"),
        ("packages/ui/package.dsn", &library),
        ("packages/ui/pages/private.dsn", "page private\n\nthing private\n  structure.screen: true\n"),
    ]);
    assert!(!result.ok);
    assert!(result.diagnostics.iter().any(|d| d.code == "D6108"), "{:#?}", result.diagnostics);
}

#[test]
fn embedded_sources_are_checked_against_their_version_before_launch() {
    let app = manifest("test/app", "0.0.0", Some("app"), "");
    let wrong = manifest("acme/widget", "0.2.0", Some("inner"), "");
    let (_, result) = load_sources(&[
        ("package.dsn", &app),
        (
            "pages/app.dsn",
            "page app\n\nthing app\n  structure.screen: true\n\n  thing preview\n    structure.package.source: \"acme/widget@0.1.0\"\n",
        ),
        ("embedded/acme/widget@0.1.0/package.dsn", &wrong),
        (
            "embedded/acme/widget@0.1.0/pages/inner.dsn",
            "page inner\n\nthing inner\n  structure.screen: true\n",
        ),
    ]);
    assert!(!result.ok, "a mismatched embedded publication was accepted");
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.code == "D6111" && d.message.starts_with("embedded/acme/widget@0.1.0/package.dsn:")),
        "{:#?}",
        result.diagnostics
    );
}

#[test]
fn an_unreferenced_embedded_folder_is_rejected() {
    let app = manifest("test/app", "0.0.0", Some("app"), "");
    let library = manifest("acme/widget", "0.1.0", None, "");
    let (_, result) = load_sources(&[
        ("package.dsn", &app),
        ("pages/app.dsn", "page app\n\nthing app\n  structure.screen: true\n"),
        ("embedded/acme/widget@0.1.0/package.dsn", &library),
    ]);
    assert!(!result.ok, "an unreferenced embedded folder was accepted");
    assert!(result.diagnostics.iter().any(|d| d.code == "D6001"), "{:#?}", result.diagnostics);
}

#[test]
fn dependency_runtime_diagnostics_keep_the_vendor_path() {
    let app = manifest("test/app", "0.0.0", Some("app"), "  uses\n    ui: \"acme/ui@0.1.0\"\n");
    let library = manifest("acme/ui", "0.1.0", None, "");
    let (_, result) = load_sources(&[
        ("package.dsn", &app),
        ("pages/app.dsn", "page app\n\nthing app\n  structure.screen: true\n"),
        ("packages/ui/package.dsn", &library),
        (
            "packages/ui/templates/label.dsn",
            "thing label\n  structure.template: true\n  content.text.value: upper(\"a\")\n",
        ),
    ]);
    assert!(!result.ok);
    assert!(
        result
            .diagnostics
            .iter()
            .any(|d| d.code == "R7403" && d.message.starts_with("packages/ui/templates/label.dsn:")),
        "{:#?}",
        result.diagnostics
    );
}
