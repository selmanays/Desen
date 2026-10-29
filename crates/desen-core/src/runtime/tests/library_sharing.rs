//! Native canvas already compiled dependencies on BASE. These counters
//! measure real Builder::file visits rather than a missing uses capability.

use crate::syntax::document::Content;
use crate::value::{Record, Value};
use std::rc::Rc;

fn manifest(identity: &str, entry: Option<&str>, uses: &str) -> String {
    let entry = entry.map(|name| format!("  entry: {name}\n")).unwrap_or_default();
    format!("desen 1\n\npackage {identity}\n  version: \"0.1.0\"\n  engine: \"1.0\"\n{entry}{uses}")
}

fn label(node: &Value) -> Option<&str> {
    let Value::Record(node) = node else { return None };
    let Value::Record(properties) = node.get("properties")? else { return None };
    match properties.get("content.text.value") {
        Some(Value::Text(text)) => Some(text),
        _ => None,
    }
}

fn labels(node: &Value, out: &mut Vec<String>) {
    if let Some(text) = label(node) {
        out.push(text.to_string());
    }
    if let Value::Record(record) = node
        && let Some(Value::List(children)) = record.get("children")
    {
        for child in children.iter() {
            labels(child, out);
        }
    }
}

#[test]
fn identical_vendor_code_lowers_once_inside_one_native_program() {
    let app = manifest(
        "test/a5-fragment-program",
        Some("app"),
        "  uses\n    left: \"acme/a5-code-left@0.1.0\"\n    right: \"acme/a5-code-right@0.1.0\"\n",
    );
    let left = manifest("acme/a5-code-left", None, "  uses\n    icons: \"acme/a5-code-icons@0.1.0\"\n");
    let right = manifest("acme/a5-code-right", None, "  uses\n    icons: \"acme/a5-code-icons@0.1.0\"\n");
    let common = manifest("acme/a5-code-icons", None, "");
    let root = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 160\n  geometry.size.height: 80\n  layout.flow: horizontal\n\n  thing left\n    structure.instance: left::panel\n    state.mode: { theme: light }\n\n  thing right\n    structure.instance: right::panel\n    state.mode: { theme: dark }\n";
    let panel = "thing panel\n  structure.template: true\n  content.text.value: \"panel\"\n\n  thing mark\n    structure.instance: icons::mark\n";
    let mark = "thing mark\n  structure.template: true\n  content.text.value: var(words.label)\n";
    let words =
        "variables words: text\n  mode theme: light | dark\n  label\n    light: \"one\"\n    dark: \"two\"\n";
    let files = [
        ("package.dsn", app.as_str()),
        ("pages/app.dsn", root),
        ("packages/left/package.dsn", left.as_str()),
        ("packages/left/templates/panel.dsn", panel),
        ("packages/right/package.dsn", right.as_str()),
        ("packages/right/templates/panel.dsn", panel),
        ("packages/left/packages/icons/package.dsn", common.as_str()),
        ("packages/left/packages/icons/templates/mark.dsn", mark),
        ("packages/left/packages/icons/variables/words.dsn", words),
        ("packages/right/packages/icons/package.dsn", common.as_str()),
        ("packages/right/packages/icons/templates/mark.dsn", mark),
        ("packages/right/packages/icons/variables/words.dsn", words),
    ];
    let folder = crate::syntax::read_folder(
        files
            .iter()
            .map(|(path, text)| (path.to_string(), Content::from_bytes(path, text.as_bytes().to_vec())))
            .collect(),
        &[],
    );
    assert!(!folder.diagnostics.iter().any(|diagnostic| diagnostic.is_error()), "{:#?}", folder.diagnostics);
    let document = crate::eval::package_map::package_value(&folder);
    // Scope is a native value; no second interpreter or fixed viewport.
    let scope = Value::record(
        [
            (Rc::from("environment"), Value::record(Record::new())),
            (Rc::from("modes"), Value::record(Record::new())),
            (Rc::from("arguments"), Value::record(Record::new())),
            (Rc::from("states"), Value::record(Record::new())),
            (Rc::from("data"), Value::record(Record::new())),
            (Rc::from("statuses"), Value::record(Record::new())),
            (Rc::from("forced"), Value::record(Record::new())),
            (Rc::from("now"), Value::Time(0.0)),
            (Rc::from("seed"), Value::Number(7.0)),
        ]
        .into_iter()
        .collect(),
    );
    crate::compile::take_file_code_work();
    let (nodes, _) = crate::runtime::expand(&document, "pages/app.dsn#app", &scope).unwrap();
    assert_eq!(
        crate::compile::take_file_code_work(),
        (4, 8),
        "root/left/right/common code files compile once; repeated common namespace bindings are not new compiled code"
    );
    let Value::List(nodes) = nodes else { panic!("native CanvasNode list") };
    let mut text = Vec::new();
    for node in nodes.iter() {
        labels(node, &mut text);
    }
    assert!(text.iter().any(|text| text == "one"), "the first source copy keeps its mode context: {text:?}");
    assert!(
        text.iter().any(|text| text == "two"),
        "the other source copy keeps its independent mode context: {text:?}"
    );
    // Later GREEN obligation: change actual bytes in only one vendored
    // copy, keeping the original live code available to the other copy.
    let changed = "thing mark\n  structure.template: true\n  content.text.value: \"changed\"\n";
    let changed_folder = crate::syntax::read_folder(
        files
            .iter()
            .map(|(path, text)| {
                let text =
                    if *path == "packages/right/packages/icons/templates/mark.dsn" { changed } else { text };
                (path.to_string(), Content::from_bytes(path, text.as_bytes().to_vec()))
            })
            .collect(),
        &[],
    );
    assert!(!changed_folder.diagnostics.iter().any(|diagnostic| diagnostic.is_error()));
    let changed_document = crate::eval::package_map::package_value(&changed_folder);
    crate::compile::take_file_code_work();
    let (changed_nodes, _) = crate::runtime::expand(&changed_document, "pages/app.dsn#app", &scope).unwrap();
    assert_eq!(
        crate::compile::take_file_code_work(),
        (3, 6),
        "unchanged left code stays shared; changed right aggregate and actual common bytes compile anew"
    );
    let Value::List(changed_nodes) = changed_nodes else { panic!("native CanvasNode list") };
    let mut changed_text = Vec::new();
    for node in changed_nodes.iter() {
        labels(node, &mut changed_text);
    }
    assert!(changed_text.iter().any(|text| text == "one"));
    assert!(changed_text.iter().any(|text| text == "changed"));
    assert!(!changed_text.iter().any(|text| text == "two"), "older code cannot replace changed vendor bytes");
}

#[test]
fn library_expressions_resolve_local_and_relative_named_types_in_their_source() {
    let app =
        manifest("test/a5-source-types", Some("app"), "  uses\n    ui: \"acme/a5-types-outer@0.1.0\"\n");
    let outer = manifest("acme/a5-types-outer", None, "  uses\n    ui: \"acme/a5-types-inner@0.1.0\"\n");
    let inner = manifest("acme/a5-types-inner", None, "");
    let root = "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 160\n  geometry.size.height: 80\n\n  thing card\n    structure.instance: ui::card\n";
    let card = "thing card\n  structure.template: true\n  state.local: { $own: any = { label: \"source\" }, $relative: any = { value: 1 }, $fallback: Shape = { label: \"fallback\" } }\n  content.text.value: match $own { Shape: \"source-local\", _: \"captured-host\" }\n\n  thing relative\n    content.text.value: match $relative { ui::Shape: \"source-relative\", _: \"captured-global-alias\" }\n\n  thing cast\n    content.text.value: ($own ?? $fallback).label\n";
    let files = [
        ("package.dsn", app.as_str()),
        ("pages/app.dsn", root),
        ("types.dsn", "type Shape\n  host: number\n"),
        ("packages/ui/package.dsn", outer.as_str()),
        ("packages/ui/types.dsn", "type Shape\n  label: text\n"),
        ("packages/ui/templates/card.dsn", card),
        ("packages/ui/packages/ui/package.dsn", inner.as_str()),
        ("packages/ui/packages/ui/types.dsn", "type Shape\n  value: number\n"),
    ];
    let folder = crate::syntax::read_folder(
        files
            .iter()
            .map(|(path, text)| (path.to_string(), Content::from_bytes(path, text.as_bytes().to_vec())))
            .collect(),
        &[],
    );
    assert!(!folder.diagnostics.iter().any(|diagnostic| diagnostic.is_error()), "{:#?}", folder.diagnostics);
    let document = crate::eval::package_map::package_value(&folder);
    let scope = Value::record(
        [
            (Rc::from("environment"), Value::record(Record::new())),
            (Rc::from("modes"), Value::record(Record::new())),
            (Rc::from("arguments"), Value::record(Record::new())),
            (Rc::from("states"), Value::record(Record::new())),
            (Rc::from("data"), Value::record(Record::new())),
            (Rc::from("statuses"), Value::record(Record::new())),
            (Rc::from("forced"), Value::record(Record::new())),
            (Rc::from("now"), Value::Time(0.0)),
            (Rc::from("seed"), Value::Number(7.0)),
        ]
        .into_iter()
        .collect(),
    );
    let (nodes, _) = crate::runtime::expand(&document, "pages/app.dsn#app", &scope).unwrap();
    let Value::List(nodes) = nodes else { panic!("native CanvasNode list") };
    let mut text = Vec::new();
    for node in nodes.iter() {
        labels(node, &mut text);
    }
    assert!(
        text.iter().any(|text| text == "source-local"),
        "a raw local type pattern belongs to its source package, not the host: {text:?}"
    );
    assert!(
        text.iter().any(|text| text == "source-relative"),
        "a source's direct ui alias is distinct from the host's ui scope: {text:?}"
    );
    assert!(
        text.iter().any(|text| text == "source"),
        "the native coalesce cast uses the exact cached expression's source-relative static type: {text:?}"
    );
}
