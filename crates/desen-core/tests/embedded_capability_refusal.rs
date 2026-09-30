//! An unavailable sub-engine is an engine refusal, never a silently empty design.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use desen_core::base::archive::{Archive, Entry};
use desen_core::compile::{CompileError, Program};
use desen_core::engine::{Engine, Reply};
use desen_core::syntax::document::Package;
use desen_frame::{Load, LoadFailure, Message, MessageBody};

fn files(line: &str) -> Vec<(String, Vec<u8>)> {
    vec![
        (
            "package.dsn".into(),
            b"desen 1\n\npackage test/embedded-boundary\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: host\n".to_vec(),
        ),
        (
            "pages/work.dsn".into(),
            format!("page work\n\nthing host\n  structure.screen: true\n  state.local: {{ $count = 0, $document: desen::Package? }}\n{line}\n").into_bytes(),
        ),
    ]
}

fn checked(line: &str) -> Package {
    let (package, diagnostics) = desen_core::check::check_files(&files(line));
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{line}: {diagnostics:#?}");
    package.unwrap()
}

fn refused(line: &str, description: &str) {
    let package = checked(line);
    let found = Program::unimplemented(&package);
    assert!(found.iter().any(|d| d.code == "R7403" && d.message.contains(description)), "{line}: {found:#?}");
    for diagnostic in &found {
        assert_eq!(diagnostic.file, "pages/work.dsn");
        assert!(diagnostic.location.is_some(), "{diagnostic:?}");
        assert!(diagnostic.identity.as_deref().is_some_and(|id| id.starts_with("pages/work.dsn#host@")));
    }
    let Err(CompileError::Unimplemented(actual)) = Program::new(&package) else {
        panic!("{line}: an unavailable embedded capability must prevent compilation");
    };
    assert_eq!(actual, found);
}

#[test]
fn source_shorthand_and_configuration_are_explicit_engine_refusals() {
    for (key, value) in [
        ("structure.package", "$document"),
        ("structure.package.source", "$document"),
        ("structure.package.source", "\"test/example@1.0.0\""),
        ("structure.package.entry", "\"home\""),
        ("structure.package.parameters", "{}"),
        ("structure.package.environment", "{ viewport: { width: 640, height: 480 } }"),
        ("structure.package.modes", "{}"),
        ("structure.package.data", "{}"),
        ("structure.package.statuses", "{}"),
        ("structure.package.system", "deny"),
    ] {
        refused(&format!("  {key}: {value}"), "structure.package");
    }
    // The readout already has no implementation; preserve that separate boundary.
    refused("  state.derived: { $diagnostics = self.structure.package.diagnostics }", "readout");
}

#[test]
fn embedded_notifications_are_refused_in_each_event_subscription_form() {
    for event in ["invoked", "requested"] {
        for prefix in ["", "events.capture.", "events.listen.host."] {
            let key = format!("{prefix}structure.package.{event}");
            refused(&format!("  {key}: set $count = $count + 1"), &key);
        }
    }
}

fn load(line: &str) -> desen_frame::LoadResult {
    let entries = files(line).into_iter().map(|(path, bytes)| Entry { path, bytes }).collect();
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let Reply::Load(result) = Engine::new()
        .send(Message { t: 0.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load must answer synchronously");
    };
    result
}

#[test]
fn load_reports_engine_failure_but_document_data_remains_loadable() {
    let result = load("  structure.package.source: $document");
    assert!(!result.ok, "an empty preview is not a working embedded package: {result:?}");
    assert_eq!(result.reason, Some(LoadFailure::Engine));
    assert!(result.diagnostics.iter().any(|d| d.code == "R7401"));
    assert!(result.diagnostics.iter().any(|d| d.code == "R7403"));

    // These are ordinary source text and record keys, not used schema capabilities.
    let data = "  state.derived: { $files = { \"pages/preview.dsn\": \"page preview\\n\\nthing preview\\n  structure.package.source: none\\n\" }, $record = { \"structure.package\": \"package-preview\" } }";
    let package = checked(data);
    assert!(Program::unimplemented(&package).is_empty());
    assert!(Program::new(&package).is_ok());
    let result = load(data);
    assert!(result.ok, "{result:?}");
}
