//! Constant calls use their actual environment needs, including UTC time calls.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "support/environment.rs"]
mod test_host;

use desen_core::compile::{CompileError, Program};
use desen_core::runtime::{LaunchOptions, NoHost, Runtime};
use desen_core::syntax::document::Package;
use desen_core::value::Value;

const UTC: &str = "make-time({ year: 2026, month: 1, day: 1 }, utc)";

fn package(parameters: &str, example: &str) -> (Package, Vec<desen_core::diag::Diagnostic>) {
    let files = vec![
        ("package.dsn".into(), b"desen 1\n\npackage test/constant-environment\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n".to_vec()),
        ("pages/home.dsn".into(), b"page home\n\nthing home\n  structure.screen: true\n\n  thing copy\n    structure.instance: card\n".to_vec()),
        ("templates/card.dsn".into(), format!("thing card\n  structure.template: true\n  structure.parameters: {parameters}\n{example}").into_bytes()),
    ];
    let (package, diagnostics) = desen_core::check::check_files(&files);
    (package.unwrap(), diagnostics)
}

#[test]
fn utc_defaults_and_nested_optional_results_are_constant() {
    for expression in [UTC.to_string(), format!("first([{UTC}])")] {
        let (_, diagnostics) = package(&format!("{{ $moment: time = {expression} }}"), "");
        assert!(!diagnostics.iter().any(|d| d.is_error()), "{expression}: {diagnostics:#?}");
    }
    let (_, diagnostics) = package(&format!("{{ $parts: desen::TimeParts = time-parts({UTC}, utc) }}"), "");
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");

    for expression in [
        "make-time({ year: 2026, month: 1, day: 1 })",
        "make-time({ year: 2026, month: 1, day: 1 }, local)",
        "now()",
    ] {
        let (_, diagnostics) = package(&format!("{{ $moment: time = {expression} }}"), "");
        assert!(diagnostics.iter().any(|d| d.code == "D3010"), "{expression}: {diagnostics:#?}");
    }
    for expression in ["uid()", "format-number(1)", "format-shortcut(\"cmd+s\")"] {
        let (_, diagnostics) = package(&format!("{{ $label: text = {expression} }}"), "");
        assert!(diagnostics.iter().any(|d| d.code == "D3010"), "{expression}: {diagnostics:#?}");
    }
}

#[test]
fn environment_independent_failures_are_constant_call_errors() {
    for (ty, expression) in [
        ("time", "make-time({ year: 2026, month: 1.5, day: 1 }, utc)"),
        ("time", "make-time({ year: 300000, month: 1, day: 1 }, utc)"),
        ("text", "format-shortcut(\"mod+cmd+s\")"),
    ] {
        let (_, diagnostics) = package(&format!("{{ $value: {ty} = {expression} }}"), "");
        assert!(diagnostics.iter().any(|d| d.code == "D2605"), "{diagnostics:#?}");
        assert!(!diagnostics.iter().any(|d| d.code == "D3010"), "{diagnostics:#?}");
    }
}

#[test]
fn utc_calls_are_constants_in_example_containers() {
    let (_, diagnostics) = package(
        "{ $moment: time? }",
        &format!("  structure.example: [{{ name: calendar, arguments: {{ moment: {UTC} }} }}]\n"),
    );
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    let (_, diagnostics) = package(
        "{ $moment: time? }",
        "  structure.example: [{ name: calendar, arguments: { moment: make-time({ year: 2026, month: 1, day: 1 }, local) } }]\n",
    );
    assert!(diagnostics.iter().any(|d| d.code == "D2110"), "{diagnostics:#?}");
    // Examples are preview data; the load boundary applies to a runtime default.
    let (local_package, _) =
        package("{ $moment: time = make-time({ year: 2026, month: 1, day: 1 }, local) }", "");
    let Err(CompileError::Unimplemented(diagnostics)) = Program::new(&local_package) else {
        panic!("The local-zone compiler boundary must remain unchanged.");
    };
    assert!(diagnostics.iter().any(|d| d.code == "R7403"), "{diagnostics:#?}");
}

#[test]
fn compiled_utc_parameter_defaults_do_not_depend_on_the_host_timezone() {
    let (package, diagnostics) = package(
        &format!("{{ $moment: time = first([{UTC}]), $parts: desen::TimeParts = time-parts({UTC}, utc) }}"),
        "",
    );
    assert!(!diagnostics.iter().any(|d| d.is_error()), "{diagnostics:#?}");
    assert!(Program::new(&package).is_ok());
    for zone in ["UTC", "America/New_York"] {
        let mut runtime = Runtime::new(&package).unwrap();
        let mut host = NoHost;
        let mut environment = test_host::environment();
        environment.time_zone = zone.into();
        runtime.launch(&mut host, LaunchOptions { seed: 7, time: 0.0, environment, storage: Vec::new() });
        let copy = runtime.find("screens/home.dsn#home/copy").unwrap();
        assert_eq!(runtime.state(&mut host, copy, "moment"), Some(Value::Time(1_767_225_600_000.0)));
        let Some(Value::Record(parts)) = runtime.state(&mut host, copy, "parts") else { panic!() };
        assert_eq!(parts.get("year"), Some(&Value::Number(2026.0)));
        assert_eq!(parts.get("month"), Some(&Value::Number(1.0)));
        assert_eq!(parts.get("day"), Some(&Value::Number(1.0)));
        assert!(runtime.take_diagnostics().is_empty());
    }
}
