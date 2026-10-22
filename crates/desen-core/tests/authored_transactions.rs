//! Transactions preserve authored map order, beyond language value equality.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::rc::Rc;

use desen_core::editor::{run_command, run_commands};
use desen_core::eval::package_map::{package_value, written_value};
use desen_core::syntax::{document::Content, folder::read_folder, format_package, parse_expr};
use desen_core::value::Value;

fn document_field(result: &Value) -> &Value {
    let Value::Record(record) = result else { panic!("command outcome") };
    assert_eq!(record.get("refusal"), Some(&Value::None));
    record.get("document").unwrap()
}

#[test]
fn atomic_command_keeps_a_map_order_change_and_matches_the_single_command() {
    let folder = read_folder(
        vec![
            (
                "package.dsn".into(),
                Content::Text(Rc::from(
                    "desen 1\n\npackage acme/order\n  version: \"0.0.0\"\n  engine: \"1.0\"\n",
                )),
            ),
            (
                "pages/work.dsn".into(),
                Content::Text(Rc::from("page work\n\nthing card\n  identity.metadata: { a: 1, b: 2 }\n")),
            ),
        ],
        &[],
    );
    assert!(folder.diagnostics.is_empty());
    let document = package_value(&folder);
    let command =
        parse_expr("{ op: set, target: \"pages/work.dsn#card@identity.metadata\", value: { b: 2, a: 1 } }")
            .unwrap();
    let (single, _) = run_command(&document, &command, None, None).unwrap();
    let (batch, _) = run_commands(&document, &Value::list(vec![command]), None, None).unwrap();
    let expected = document_field(&single);
    assert!(!expected.same(&document));
    let actual = document_field(&batch);
    assert!(actual.same(expected), "the accepted transaction must keep authored record order");
    let files = format_package(&written_value(actual).unwrap().package);
    let source = &files.iter().find(|(name, _)| name == "pages/work.dsn").unwrap().1;
    assert!(source.contains("identity.metadata: { b: 2, a: 1 }"), "{source}");
}
