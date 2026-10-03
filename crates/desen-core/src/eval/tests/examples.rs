//! `examples(document, root)` (spec 05 §15.9, 03 §6): the names of a root's
//! examples, as the canvas draws them (08 §9.5 item 1).

use super::*;

const MANIFEST: &str =
    "desen 1\n\npackage acme/test\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n";

/// A template whose `structure.example` line is `line`, or has none.
fn tab(line: Option<&str>) -> String {
    let example = line.map_or(String::new(), |line| format!("  structure.example: {line}\n"));
    format!("thing tab\n  structure.template: true\n  structure.parameters: {{ $label: text }}\n{example}")
}

fn field(value: &Value, name: &str) -> Value {
    match value {
        Value::Record(record) => record.get(name).cloned().unwrap_or_else(|| panic!("no field `{name}`")),
        other => panic!("not a record: {other:?}"),
    }
}

/// The document of `home` and the template `tab(line)`.
fn document(line: Option<&str>) -> Value {
    let files = record(&[
        ("package.dsn", text(MANIFEST)),
        ("pages/home.dsn", text("page home\n\nthing home\n  structure.screen: true\n")),
        ("templates/tab.dsn", text(&tab(line))),
    ]);
    let mut env = FakeEnv::new();
    env.vars.insert("files".to_string(), files);
    let parsed = run_in(&mut env, "parse-package($files)").unwrap();
    field(&parsed, "document")
}

fn examples(document: &Value, root: &str) -> EvalResult<Value> {
    let mut env = FakeEnv::new();
    env.vars.insert("document".to_string(), document.clone());
    let folder = if root == "tab" { "templates" } else { "pages" };
    run_in(&mut env, &format!("examples($document, \"{folder}/{root}.dsn#{root}\")"))
}

#[test]
fn examples_names_a_roots_examples() {
    let named = document(Some(
        "[{ name: inactive, arguments: { label: \"Add\" } }, { name: active, arguments: { label: \"Select\" } }, \
         { name: hovered, arguments: { label: \"Add\" } }]",
    ));
    // In the order written.
    assert_eq!(examples(&named, "tab"), Ok(list(vec![sym("inactive"), sym("active"), sym("hovered")])));
    // One unnamed example: a record, no line, an empty list.
    for line in [Some("{ label: \"Save\" }"), None, Some("[]")] {
        assert_eq!(examples(&document(line), "tab"), Ok(list(vec![Value::None])), "{line:?}");
    }
    // A screen without a line has one too.
    assert_eq!(examples(&named, "home"), Ok(list(vec![Value::None])));
    // A line with a check error is left out whole (08 §11.1 item 1).
    let errored =
        document(Some("[{ name: a, arguments: { label: 1 } }, { name: b, arguments: { label: \"B\" } }]"));
    assert_eq!(examples(&errored, "tab"), Ok(list(vec![Value::None])));
    let twice = document(Some(
        "[{ name: a, arguments: { label: \"A\" } }, { name: a, arguments: { label: \"A\" } }]",
    ));
    assert_eq!(examples(&twice, "tab"), Ok(list(vec![Value::None])));
    // A warning keeps the line.
    let warned = document(Some(
        "[{ name: a, arguments: { label: \"A\" }, states: { \"tab/nope@state.local:$x\": 1 } }]",
    ));
    assert_eq!(examples(&warned, "tab"), Ok(list(vec![sym("a")])));
    // A source identity that names no root.
    assert_eq!(examples(&named, "nope").map_err(|e| e.code), Err("R7005"));
    // It costs the canonical bytes it compiles, as `expand` does (05 §14.8
    // item 1).
    let line = "[{ name: cost, arguments: { label: \"C\" } }]";
    let mut env = FakeEnv::new().var("document", document(Some(line)));
    run_in(&mut env, "examples($document, \"templates/tab.dsn#tab\")").unwrap();
    let bytes = (MANIFEST.len()
        + "page home\n\nthing home\n  structure.screen: true\n".len()
        + tab(Some(line)).len()) as u64;
    assert!(env.steps >= bytes / 16 - 2, "{} steps for {bytes} bytes", env.steps);
}
