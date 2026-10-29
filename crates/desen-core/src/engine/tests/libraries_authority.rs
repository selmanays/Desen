//! Exact vendored bytes and direct namespace pin constraints.
use crate::syntax::document::Content;
use crate::value::{Record, Value};
use std::rc::Rc;

fn field(value: &Value, key: &str) -> Value {
    let Value::Record(record) = value else { panic!("native record") };
    record.get(key).unwrap().clone()
}
fn changed(value: &Value, key: &str, replacement: Value) -> Value {
    let Value::Record(record) = value else { panic!("native record") };
    let mut record = (**record).clone();
    record.insert(Rc::from(key), replacement);
    Value::record(record)
}
fn document(identity: &str, label: &str) -> Value {
    let manifest = format!(
        "desen 1\n\npackage test/{identity}\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n  uses\n    ui: \"acme/ui@0.1.0\"\n"
    );
    let label = format!("thing label\n  structure.template: true\n  content.text.value: \"{label}\"\n");
    let files = [
        ("package.dsn", manifest.as_str()),
        (
            "pages/home.dsn",
            "page home\n\nthing home\n  structure.screen: true\n\n  thing item\n    structure.instance: ui::label\n",
        ),
        ("packages/ui/package.dsn", "desen 1\n\npackage acme/ui\n  version: \"0.1.0\"\n  engine: \"1.0\"\n"),
        ("packages/ui/templates/label.dsn", label.as_str()),
    ];
    let folder = crate::syntax::read_folder(
        files.into_iter().map(|(p, t)| (p.to_string(), Content::Text(Rc::from(t)))).collect(),
        &[],
    );
    assert!(folder.diagnostics.is_empty(), "{:?}", folder.diagnostics);
    crate::eval::package_map::package_value(&folder)
}
fn poisoned(document: &Value, identity: &str) -> Value {
    let poison = document_for_poison(identity);
    let dependencies = field(document, "dependencies");
    let vendor = field(&dependencies, "ui");
    let poison_vendor = field(&field(&poison, "dependencies"), "ui");
    let vendor = changed(&vendor, "document", field(&poison_vendor, "document"));
    changed(document, "dependencies", changed(&dependencies, "ui", vendor))
}
fn document_for_poison(identity: &str) -> Value {
    document(identity, "poisoned derived document")
}
fn label(document: &Value) -> Value {
    let scope = Value::record(
        [
            (Rc::from("environment"), Value::record(Record::new())),
            (Rc::from("modes"), Value::record(Record::new())),
            (Rc::from("arguments"), Value::record(Record::new())),
            (Rc::from("states"), Value::record(Record::new())),
            (Rc::from("data"), Value::record(Record::new())),
            (Rc::from("statuses"), Value::record(Record::new())),
            (Rc::from("forced"), Value::record(Record::new())),
            (Rc::from("now"), Value::Time(1000.0)),
            (Rc::from("seed"), Value::Number(7.0)),
        ]
        .into_iter()
        .collect::<Record>(),
    );
    let (roots, _) = crate::runtime::expand(document, "pages/home.dsn#home", &scope).unwrap();
    let Value::List(roots) = roots else { panic!("native roots") };
    let mut pending = roots.to_vec();
    while let Some(node) = pending.pop() {
        if field(&node, "id") == Value::text("pages/home.dsn#home/item") {
            return field(&field(&node, "properties"), "content.text.value");
        }
        let Value::List(children) = field(&node, "children") else { panic!("native children") };
        pending.extend(children.iter().cloned());
    }
    panic!("the native dependency instance exists")
}
#[test]
fn a_cold_canvas_compile_uses_vendor_files_not_derived_document() {
    let document = document("authority-cold", "trusted bytes");
    assert_eq!(label(&poisoned(&document, "authority-cold")), Value::text("trusted bytes"));
}
#[test]
fn a_poisoned_derived_document_cannot_seed_the_warm_canvas_cache() {
    let document = document("authority-warm", "trusted bytes");
    let _ = label(&poisoned(&document, "authority-warm"));
    assert_eq!(label(&document), Value::text("trusted bytes"));
}
#[test]
fn two_direct_aliases_cannot_pin_different_versions_of_one_package() {
    let files = [
        (
            "package.dsn",
            "desen 1\n\npackage test/pins\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n  uses\n    first: \"acme/ui@0.1.0\"\n    second: \"acme/ui@0.2.0\"\n",
        ),
        ("pages/home.dsn", "page home\n\nthing home\n  structure.screen: true\n"),
        (
            "packages/first/package.dsn",
            "desen 1\n\npackage acme/ui\n  version: \"0.1.0\"\n  engine: \"1.0\"\n",
        ),
        (
            "packages/second/package.dsn",
            "desen 1\n\npackage acme/ui\n  version: \"0.2.0\"\n  engine: \"1.0\"\n",
        ),
    ];
    let diagnostics = crate::check::check_files(
        &files.into_iter().map(|(p, t)| (p.to_string(), t.as_bytes().to_vec())).collect::<Vec<_>>(),
    )
    .1;
    assert!(diagnostics.iter().any(|d| d.code == "D6107"), "{diagnostics:#?}");
}
#[test]
fn native_file_check_rejects_ninth_vendor_level_before_recursive_reading() {
    let mut files=vec![("package.dsn".to_string(),b"desen 1\n\npackage test/depth\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n  uses\n    next: \"acme/tree@0.1.0\"\n".to_vec()),("pages/home.dsn".to_string(),b"page home\n\nthing home\n  structure.screen: true\n".to_vec())];
    let mut path = String::new();
    for depth in 1..=9 {
        path.push_str("packages/next/");
        let uses = if depth < 9 { "  uses\n    next: \"acme/tree@0.1.0\"\n" } else { "" };
        files.push((
            format!("{path}package.dsn"),
            format!("desen 1\n\npackage acme/tree\n  version: \"0.1.0\"\n  engine: \"1.0\"\n{uses}")
                .into_bytes(),
        ));
    }
    let diagnostics = crate::check::check_files(&files).1;
    assert!(diagnostics.iter().any(|d| d.code == "D6108"), "{diagnostics:#?}");
}
