//! Existing observer API: refusal is an explicit nonpanic-support assertion.
use super::*;
use crate::runtime::tests::{Harness, package};
use crate::syntax::node::{Node, UnaryOp};
use crate::value::{FileRef, Record};
use std::collections::BTreeSet;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::rc::Rc;
fn runtime() -> Harness {
    Harness::launch(&package(
        "home",
        &[("screens/home.dsn", "thing home\n  state.local: { $kept = 7, $uid = uid() }\n")],
    ))
}
fn observed(runtime: &Runtime, value: &Value) -> OracleValue {
    let result = catch_unwind(AssertUnwindSafe(|| Observer::new(runtime).value(value)));
    assert!(result.is_ok(), "the actual immutable value must be observable without panic or evaluation");
    result.unwrap()
}
#[test]
fn file_observation_borrows_real_aliases_metadata_and_optional_content_without_release() {
    let h = runtime();
    let releases = Rc::new(RefCell::new(BTreeSet::new()));
    let file = FileRef::new("actual.bin", "application/octet-stream", vec![7]);
    let twin = FileRef::new("actual.bin", "application/octet-stream", vec![7]);
    let files = Value::list(vec![Value::File(file.clone()), Value::File(file), Value::File(twin)]);
    let before = h.rt.oracle_observation();
    let clock = h.rt.g.clock();
    let nodes = h.rt.g.len();
    let value = observed(&h.rt, &files);
    let OracleValue::List(value) = value else { panic!("real list observation") };
    assert_eq!(value[0], value[1], "same actual file remains an alias");
    assert_ne!(value[0], value[2], "equal metadata is not file identity");
    assert!(releases.borrow().is_empty(), "read-only observation cannot release a shell file");
    let missing = Value::File(FileRef::from_shell_metadata(
        "actual.bin",
        "application/octet-stream",
        0,
        None,
        21,
        releases.clone(),
    ));
    let empty = Value::File(FileRef::new("actual.bin", "application/octet-stream", Vec::new()));
    assert_ne!(
        observed(&h.rt, &missing),
        observed(&h.rt, &empty),
        "unavailable bytes must not become an empty file"
    );
    assert_ne!(
        observed(&h.rt, &empty),
        observed(&h.rt, &Value::File(FileRef::new("actual.bin", "application/octet-stream", vec![1])))
    );
    assert_eq!(h.rt.oracle_observation(), before);
    assert_eq!(h.rt.g.clock(), clock);
    assert_eq!(h.rt.g.len(), nodes);
    assert!(releases.borrow().is_empty());
}
#[test]
fn expression_observation_uses_the_real_borrowed_field_structure_and_nested_file_aliases() {
    let h = runtime();
    let releases = Rc::new(RefCell::new(BTreeSet::new()));
    let file = FileRef::from_shell_metadata(
        "actual.bin",
        "application/octet-stream",
        1,
        Some(vec![7]),
        41,
        releases.clone(),
    );
    let value = Value::expr(Node::Record {
        entries: vec![
            (Rc::from("first"), Value::File(file.clone())),
            (Rc::from("alias"), Value::File(file)),
            (
                Rc::from("operation"),
                Value::expr(Node::Unary { operator: UnaryOp::Not, operand: Value::Boolean(true) }),
            ),
        ],
    });
    let before = h.rt.oracle_observation();
    let clock = h.rt.g.clock();
    let nodes = h.rt.g.len();
    let first = observed(&h.rt, &value);
    assert_eq!(first, observed(&h.rt, &value), "stable structural observation");
    let altered = Value::expr(Node::Record {
        entries: vec![(
            Rc::from("operation"),
            Value::expr(Node::Unary { operator: UnaryOp::Not, operand: Value::Boolean(false) }),
        )],
    });
    assert_ne!(first, observed(&h.rt, &altered), "actual child structure must remain visible");
    let record = Value::record(
        [(Rc::from("op"), Value::text("record")), (Rc::from("entries"), Value::list(Vec::new()))]
            .into_iter()
            .collect::<Record>(),
    );
    assert_ne!(
        observed(&h.rt, &Value::expr(Node::Record { entries: Vec::new() })),
        observed(&h.rt, &record),
        "expr and a record shaped like its fields remain distinct"
    );
    assert!(releases.borrow().is_empty(), "borrowed expression visitor must not clone/drop capabilities");
    assert_eq!(h.rt.oracle_observation(), before);
    assert_eq!(h.rt.g.clock(), clock);
    assert_eq!(h.rt.g.len(), nodes);
}
