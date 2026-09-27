//! Lvalue steps shared by reads and writes (spec 05 §9, 06 §2.4).

use super::*;
use crate::eval::select::{
    Step, children, descendants, field_position, list_position, node_at, read, update,
};

fn doc() -> Value {
    ok(
        "{ children: [{ id: \"p\", properties: {}, children: [{ id: \"a\", properties: { x: 1 }, children: none }] }] }",
    )
}

fn tree(field: &str, value: Value) -> Step {
    Step::Tree { field: field.into(), value }
}

fn field(name: &str) -> Step {
    Step::Field(name.into())
}

fn set(root: &Value, steps: &[Step], value: Value) -> EvalResult<Value> {
    update(root, steps, &mut |_| Ok(value.clone()))
}

#[test]
fn positions_follow_the_read_rules() {
    assert_eq!(list_position(3, &num(2.0)), Some(2));
    assert_eq!(list_position(3, &num(3.0)), None);
    assert_eq!(list_position(3, &num(-1.0)), None);
    assert_eq!(list_position(3, &num(1.5)), None);
    assert_eq!(list_position(3, &text("1")), None);
    let items = [record(&[("id", num(1.0))]), num(5.0), record(&[("id", num(2.0))])];
    assert_eq!(field_position(&items, "id", &num(2.0)), Some(2));
    assert_eq!(field_position(&items, "id", &num(3.0)), None);
    let root = doc();
    assert_eq!(
        descendants(&root).iter().map(|(path, _)| path.clone()).collect::<Vec<_>>(),
        vec![vec![0], vec![0, 0]]
    );
    assert_eq!(children(&node_at(&root, &[0, 0]).cloned().unwrap_or(Value::None)), Some(&[][..]));
    assert_eq!(read(&root, &tree("id", text("a"))), node_at(&root, &[0, 0]).cloned().unwrap_or(Value::None));
}

#[test]
fn writes_resolve_every_step() {
    let root = doc();
    let path = [tree("id", text("a")), field("properties"), Step::Index(text("geometry.size"))];
    let written = set(&root, &path, num(100.0)).unwrap();
    assert_eq!(read(&read(&read(&written, &path[0]), &path[1]), &path[2]), num(100.0));
    // Only the written branch changes.
    assert_eq!(read(&read(&written, &tree("id", text("p"))), &field("id")), text("p"));

    let path = [field("children"), Step::Select { field: "id".into(), value: text("p") }, field("id")];
    let renamed = set(&root, &path, text("q")).unwrap();
    assert_ne!(read(&renamed, &tree("id", text("q"))), Value::None);
    assert_eq!(read(&renamed, &tree("id", text("p"))), Value::None);

    let add = update(&root, &[tree("id", text("p")), field("children")], &mut |current| match current {
        Some(Value::List(items)) => {
            let mut items = items.to_vec();
            items.push(record(&[("id", text("b"))]));
            Ok(Value::list(items))
        }
        _ => Err(EvalError::new("R7006", "not a list")),
    })
    .unwrap();
    assert_eq!(read(&add, &tree("id", text("b"))), record(&[("id", text("b"))]));

    let missing = [tree("id", text("nope")), field("properties")];
    assert_eq!(set(&root, &missing, num(1.0)).unwrap_err().code, "R7002");
    let missing = [field("children"), Step::Index(num(3.0))];
    assert_eq!(set(&root, &missing, num(1.0)).unwrap_err().code, "R7002");
    let missing = [field("nothing"), field("deeper")];
    assert_eq!(set(&root, &missing, num(1.0)).unwrap_err().code, "R7002");
    // The last step may create a map key; `f` then sees nothing.
    let created = update(&root, &[field("fresh")], &mut |current| {
        assert!(current.is_none());
        Ok(num(1.0))
    })
    .unwrap();
    assert_eq!(read(&created, &field("fresh")), num(1.0));
}

#[test]
fn lvalues_resolve_their_selectors_left_to_right() {
    use crate::eval::select::{Lvalue, lvalue};
    use crate::syntax::node::Node;
    let action = crate::syntax::parse_value(
        "events.on.assign",
        "set $document[tree id: $selection].properties[\"{$entry.path}\"] = event.value",
    )
    .unwrap();
    let Some(Node::Set { target, .. }) = action.as_node() else { panic!("not a set") };
    let mut env = FakeEnv::new()
        .var("selection", text("a"))
        .var("entry", record(&[("path", Value::path("appearance.fill.color"))]));
    let resolved = lvalue(target, &mut Locals::new(), &mut env).unwrap();
    assert_eq!(
        resolved,
        Lvalue {
            name: "document".into(),
            steps: vec![
                tree("id", text("a")),
                field("properties"),
                Step::Index(text("appearance.fill.color"))
            ],
        }
    );
    let written = set(&doc(), &resolved.steps, num(1.0)).unwrap();
    let props = read(&read(&written, &tree("id", text("a"))), &field("properties"));
    assert_eq!(props, record(&[("x", num(1.0)), ("appearance.fill.color", num(1.0))]));
    let not_lvalue = parse("f($x).y");
    assert_eq!(lvalue(&not_lvalue, &mut Locals::new(), &mut env).unwrap_err().code, "D0112");
}

#[test]
fn writes_keep_values_within_the_nesting_limit() {
    let mut deep = Value::list(Vec::new());
    for _ in 0..253 {
        deep = Value::list(vec![deep]);
    }
    assert_eq!(crate::eval::limits::nesting(&deep), 254);
    // Two records above the target and 254 levels in the value fit.
    let root = record(&[("a", record(&[("b", num(1.0))]))]);
    assert!(set(&root, &[field("a"), field("b")], deep.clone()).is_ok());
    let root = record(&[("a", record(&[("b", record(&[("c", num(1.0))]))]))]);
    assert_eq!(set(&root, &[field("a"), field("b"), field("c")], deep).unwrap_err().code, "R7008");
}
