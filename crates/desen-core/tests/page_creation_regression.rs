//! A page stays empty until the designer adds independent things.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::rc::Rc;

use desen_core::editor::run_command;
use desen_core::eval::package_map::package_value;
use desen_core::syntax::document::Content;
use desen_core::value::Value;

fn record(fields: &[(&str, Value)]) -> Value {
    Value::record(fields.iter().map(|(key, value)| (Rc::from(*key), value.clone())).collect())
}

fn field(value: &Value, key: &str) -> Value {
    let Value::Record(fields) = value else { panic!("expected record, found {value:?}") };
    fields.get(key).unwrap_or_else(|| panic!("missing {key} in {value:?}")).clone()
}

fn things(document: &Value) -> Vec<Value> {
    let Value::List(things) = field(&field(&field(document, "pages"), "work"), "things") else {
        panic!("page things must be a list")
    };
    things.to_vec()
}

fn apply(document: &Value, command: Value) -> Value {
    let (result, _) = run_command(document, &command, None, Some(&Value::text("pages/work.dsn")))
        .unwrap_or_else(|error| panic!("{command:?}: {error:?}"));
    assert_eq!(field(&result, "refusal"), Value::None);
    assert_eq!(field(&result, "diagnostics"), Value::list(vec![]));
    assert_eq!(field(&result, "page"), Value::text("pages/work.dsn"));
    result
}

#[test]
fn creating_adding_and_deleting_things_preserves_an_empty_page() {
    let folder = desen_core::syntax::read_folder(
        vec![(
            "package.dsn".to_string(),
            Content::Text(Rc::from(
                "desen 1\n\npackage test/pages\n  version: \"0.0.0\"\n  engine: \"1.0\"\n",
            )),
        )],
        &[],
    );
    assert!(folder.diagnostics.is_empty());
    let original = package_value(&folder);
    let created = apply(
        &original,
        record(&[
            ("op", Value::symbol("create")),
            ("kind", Value::symbol("page")),
            ("name", Value::text("work")),
        ]),
    );
    assert_eq!(field(&created, "selection"), Value::None);
    let mut document = field(&created, "document");
    assert!(things(&document).is_empty());
    assert_eq!(field(&document, "manifest"), field(&original, "manifest"));

    let add = record(&[
        ("op", Value::symbol("add")),
        ("placement", record(&[("at", Value::symbol("area")), ("target", Value::text("pages/work.dsn"))])),
    ]);
    for (count, name) in [(1, "thing-1"), (2, "thing-2")] {
        let added = apply(&document, add.clone());
        assert_eq!(field(&added, "selection"), Value::text(&format!("pages/work.dsn#{name}")));
        document = field(&added, "document");
        assert_eq!(things(&document).len(), count);
        for root in things(&document) {
            assert_eq!(field(&root, "children"), Value::list(vec![]));
            assert_eq!(field(&root, "properties"), record(&[]));
        }
    }
    for (remaining, name) in [(1, "thing-1"), (0, "thing-2")] {
        let deleted = apply(
            &document,
            record(&[
                ("op", Value::symbol("delete")),
                ("target", Value::text(&format!("pages/work.dsn#{name}"))),
            ]),
        );
        document = field(&deleted, "document");
        assert_eq!(things(&document).len(), remaining);
        assert_eq!(field(&deleted, "selection"), Value::None);
    }
    assert_eq!(
        field(&field(&document, "pages"), "work"),
        field(&field(&field(&created, "document"), "pages"), "work")
    );
    assert_eq!(field(&document, "manifest"), field(&original, "manifest"));
}
