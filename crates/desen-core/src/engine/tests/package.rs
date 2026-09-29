//! A loaded package reads the archive it was loaded from (09 §7.1,
//! schema/04 `data.package.files`) and parses itself (05 §15.9).

use super::*;
use crate::base::archive::{Archive, Entry};

pub(super) const MANIFEST: &str =
    "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";

/// Canonical, so the files its document writes are its own.
const APP: &str = "page app

thing app
  layout.flow: vertical
  state.derived: { $parsed = parse-package(self.data.package.files), $same = format-package($parsed.document).files == self.data.package.files, $names = join(keys(self.data.package.files), \", \") }
  structure.screen: true

  thing names
    content.text.value: $names

  thing counts
    content.text.value: \"{count($parsed.diagnostics)} diagnostics, {count($parsed.unparsed)} unparsed\"

  thing same
    content.text.value: $same ? \"same\" : \"different\"
";

/// An engine that loaded and launched the archive of `files`.
pub(super) fn loaded(files: &[(&str, &[u8])]) -> Engine {
    let entries = files
        .iter()
        .map(|(path, bytes)| Entry {
            path: path.to_string(),
            bytes: if path.ends_with(".dsn") {
                crate::test_design::source(path, std::str::from_utf8(bytes).unwrap()).into_bytes()
            } else {
                bytes.to_vec()
            },
        })
        .collect();
    let archive = Archive::from_entries(entries).unwrap().to_bytes();
    let mut engine = Engine::new();
    let load = Load { archive, hash: None, bindings: None };
    let Reply::Load(result) = engine.send(Message { t: 1.0, body: MessageBody::Load(load) }) else {
        panic!("a load result")
    };
    assert!(result.ok, "{:#?}", result.diagnostics);
    assert!(
        result.diagnostics.is_empty(),
        "the design checks without a diagnostic: {:#?}",
        result.diagnostics
    );
    engine.send(launch(2.0, 400.0, 300.0));
    let out = tick(&mut engine, 3.0);
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    engine
}

pub(super) fn shown(engine: &mut Engine, path: &str) -> Value {
    let thing = engine.find(&format!("screens/app.dsn#app/{path}")).unwrap();
    let geometry = engine.pipeline.geometry();
    engine.program.leaf(&geometry, thing, crate::leaf!("content.text.value"))
}

#[test]
fn a_loaded_package_reads_and_parses_its_own_archive() {
    let (file, _) = crate::syntax::parse_file("pages/app.dsn", APP.as_bytes());
    assert_eq!(crate::syntax::format_file(&file.unwrap()).as_deref(), Some(APP), "the screen is canonical");
    let mut engine = loaded(&[
        ("assets/vectors/dot.svg", b"<svg viewBox=\"0 0 1 1\"/>"),
        ("package.dsn", MANIFEST.as_bytes()),
        ("pages/app.dsn", APP.as_bytes()),
    ]);
    assert_eq!(
        shown(&mut engine, "names"),
        Value::text("assets/vectors/dot.svg, package.dsn, pages/app.dsn")
    );
    assert_eq!(shown(&mut engine, "counts"), Value::text("0 diagnostics, 0 unparsed"));
    assert_eq!(shown(&mut engine, "same"), Value::text("same"));
}

/// `Engine::state` reads a state of a listed thing as its own lines see
/// it, `$` dropped: its own local one, as a handler left it, and a derived
/// one over its ancestor's local one; none for a name its lines do not
/// see or an identity nothing is listed at.
#[test]
fn a_state_is_read_by_the_things_runtime_identity() {
    let app = "thing app\n  state.local: { $count: number = 2 }\n  lifecycle.mount: set $count = 5\n\n  thing child\n    state.derived: { $twice = $count * 2 }\n    content.text.value: \"{$twice}\"\n";
    let mut engine = loaded(&[("package.dsn", MANIFEST.as_bytes()), ("screens/app.dsn", app.as_bytes())]);
    assert_eq!(engine.state("screens/app.dsn#app", "count"), Some(Value::Number(5.0)));
    assert_eq!(engine.state("screens/app.dsn#app/child", "count"), Some(Value::Number(5.0)));
    assert_eq!(engine.state("screens/app.dsn#app/child", "twice"), Some(Value::Number(10.0)));
    assert_eq!(engine.state("screens/app.dsn#app", "twice"), None);
    assert_eq!(engine.state("screens/app.dsn#app/none", "count"), None);
}
