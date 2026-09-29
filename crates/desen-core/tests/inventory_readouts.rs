//! A build refuses unproduced readouts without confusing them with record fields.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::rc::Rc;

#[path = "support/environment.rs"]
mod test_host;

use desen_core::check::check_package;
use desen_core::compile::{CompileError, Program};
use desen_core::eval::package_map::package_value;
use desen_core::runtime::{LaunchOptions, NoHost, Runtime};
use desen_core::schema::{self, Class};
use desen_core::syntax::document::{Content, Package};
use desen_core::value::Value;

const MANIFEST: &str =
    "desen 1\n\npackage test/readouts\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";

const UNPRODUCED: &[&str] = &[
    "geometry.size.intrinsic",
    "content.text.selection.range",
    "content.text.focused-run",
    "content.image.status",
    "content.image.natural-size",
    "content.video.status",
    "content.video.duration",
    "content.video.natural-size",
    "content.audio.status",
    "content.audio.duration",
    "content.embedded.status",
    "interaction.pointer.button",
    "interaction.pointer.approaching",
    "manipulation.selected",
    "manipulation.dragging",
    "manipulation.drag-over",
    "scroll.momentum",
    "input.validation.valid",
    "input.validation.touched",
    "state.history.can-undo",
    "state.history.can-redo",
    "data.schema.language",
    "navigation.current",
    "accessibility.focus",
    "structure.package.diagnostics",
];

fn files(body: &str) -> Vec<(String, Content)> {
    vec![
        ("package.dsn".into(), Content::Text(Rc::from(MANIFEST))),
        (
            "pages/home.dsn".into(),
            Content::Text(Rc::from(format!("page home\n\nthing home\n  structure.screen: true\n{body}"))),
        ),
    ]
}

fn package(body: &str) -> Package {
    let folder = desen_core::syntax::read_folder(files(body), &[]);
    assert!(folder.diagnostics.is_empty(), "{:?}", folder.diagnostics);
    let package = folder.package;
    let diagnostics = check_package(&package);
    assert!(diagnostics.is_empty(), "{diagnostics:?}");
    package
}

fn refused(package: &Package) -> Vec<desen_core::diag::Diagnostic> {
    let diagnostics = match Program::new(package) {
        Err(CompileError::Unimplemented(diagnostics)) => diagnostics,
        _ => panic!("an unproduced readout must refuse the package before launch"),
    };
    assert_eq!(diagnostics, Program::unimplemented(package));
    assert!(diagnostics.iter().all(|diagnostic| diagnostic.code == "R7403"));
    diagnostics
}

#[test]
fn every_readout_has_a_producer_or_a_located_compile_refusal() {
    let entries: Vec<_> = schema::entries().iter().filter(|entry| entry.class == Class::Readout).collect();
    assert_eq!(entries.len(), 79);
    for entry in entries {
        let arguments = match entry.path {
            "geometry.space.convert" => "(point(1, 2), local, viewport)",
            "geometry.space.bounds"
            | "geometry.space.content"
            | "interaction.pointer.position"
            | "interaction.pointer.delta"
            | "input.caret.bounds" => "(viewport)",
            _ => "",
        };
        let package =
            package(&format!("  state.derived: {{ $observed = self.{}{arguments} }}\n", entry.path));
        if UNPRODUCED.contains(&entry.path) {
            let diagnostics = refused(&package);
            assert_eq!(diagnostics.len(), 1, "{}: {diagnostics:?}", entry.path);
            let diagnostic = &diagnostics[0];
            assert_eq!(diagnostic.file, "pages/home.dsn");
            assert_eq!(diagnostic.identity.as_deref(), Some("pages/home.dsn#home@state.derived"));
            assert!(diagnostic.location.is_some(), "{} has no source position", entry.path);
            assert!(diagnostic.message.contains(entry.path), "{diagnostic:?}");
        } else {
            assert!(Program::unimplemented(&package).is_empty(), "{} has an actual producer", entry.path);
            assert!(Program::new(&package).is_ok(), "{} has an actual producer", entry.path);
        }
    }
}

#[test]
fn resolved_thing_reads_are_distinct_from_record_fields_and_path_values() {
    let dynamic = package(
        "  state.derived: { $receiver: any = self }\n  accessibility.label: \"{$receiver.content.image.status}\"\n",
    );
    assert!(Program::unimplemented(&dynamic).is_empty(), "any has no static receiver type");
    let mut runtime = Runtime::new(&dynamic).unwrap();
    let mut host = NoHost;
    runtime.launch(
        &mut host,
        LaunchOptions { seed: 7, time: 0.0, environment: test_host::environment(), storage: Vec::new() },
    );
    let root = runtime.root().unwrap();
    assert_eq!(runtime.leaf(&mut host, root, desen_core::leaf!("accessibility.label")), Value::None);
    let diagnostics = runtime.take_diagnostics();
    assert!(
        diagnostics.iter().any(|diagnostic| {
            diagnostic.code == "R7403" && diagnostic.message.contains("content.image.status")
        }),
        "a dynamic thing receiver must not read an unproduced capability silently: {diagnostics:?}"
    );

    let mixed = package(
        "  state.derived: { $record = { content: { image: { status: ready } } }, $receiver = self, $path = content.image.status, $field = $record.content.image.status, $actual = $receiver.content.image.status }\n",
    );
    let diagnostics = refused(&mixed);
    assert_eq!(diagnostics.len(), 1, "only the thing receiver reads an unsupported capability");
    assert!(diagnostics[0].message.contains("content.image.status"));

    let record_only = package(
        "  state.derived: { $record = { content: { image: { status: ready } } }, $path = content.image.status, $field = $record.content.image.status }\n",
    );
    assert!(Program::unimplemented(&record_only).is_empty());
    assert!(Program::new(&record_only).is_ok());
}

#[test]
fn resolved_readouts_in_handler_keys_are_refused_at_the_key() {
    let package = package(
        "  state.local: { $seen = false }\n  state.derived: { $record = { manipulation: { selected: true } } }\n  logic.when(self.manipulation.selected == true): set $seen = true\n  logic.when($record.manipulation.selected): set $seen = false\n",
    );
    let diagnostics = refused(&package);
    assert_eq!(diagnostics.len(), 1);
    assert_eq!(
        diagnostics[0].identity.as_deref(),
        Some("pages/home.dsn#home@logic.when(self.manipulation.selected == true)")
    );
    assert!(diagnostics[0].location.is_some());
}

fn record(fields: &[(&str, Value)]) -> Value {
    Value::record(fields.iter().map(|(name, value)| (Rc::from(*name), value.clone())).collect())
}

#[test]
fn unsupported_running_readouts_remain_editable_with_forced_canvas_examples() {
    let body = "  layout.flow: free\n  geometry.size.width: self.input.validation.valid == true ? 42 : 20\n  geometry.size.height: 30\n  structure.example: [\n    { name: valid, forced: { \"*\": { input.validation.valid: true } } },\n    { name: invalid, forced: { \"*\": { input.validation.valid: false } } },\n  ]\n";
    let package = package(body);
    assert_eq!(refused(&package).len(), 1);
    assert!(Program::for_canvas(&package, &[]).roots.contains_key("pages/home.dsn#home"));
    let folder = desen_core::syntax::read_folder(files(body), &[]);
    let document = package_value(&folder);
    for (example, width) in [("valid", 42.0), ("invalid", 20.0)] {
        let scope = record(&[
            ("environment", record(&[])),
            ("modes", record(&[])),
            ("arguments", record(&[])),
            ("states", record(&[])),
            ("data", record(&[])),
            ("statuses", record(&[])),
            ("forced", record(&[])),
            ("example", Value::symbol(example)),
            ("now", Value::Time(0.0)),
            ("seed", Value::Number(7.0)),
        ]);
        let (Value::List(nodes), _) =
            desen_core::runtime::expand(&document, "pages/home.dsn#home", &scope).unwrap()
        else {
            panic!("a canvas root list")
        };
        let Value::Record(root) = &nodes[0] else { panic!("a canvas node") };
        let Some(Value::Record(properties)) = root.get("properties") else { panic!("canvas properties") };
        assert_eq!(properties.get("geometry.size.width"), Some(&Value::Number(width)), "{example}");
    }
}
