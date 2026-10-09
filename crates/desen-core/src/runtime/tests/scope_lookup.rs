//! Reads keep the same scoped nodes without owning declaration metadata.

use super::*;
use crate::eval::EvalResult;
use crate::reactive::NodeId;
use crate::runtime::scope::{Scope, VarRef, take_decl_clones};
use crate::runtime::world::Site;

fn node(h: &mut Harness, site: Site, name: &str) -> Option<NodeId> {
    let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
    Scope { cx: &mut cx, g: &mut h.rt.g, site, event: None }.find_var(name)
}

fn read(h: &mut Harness, site: Site, name: &str) -> EvalResult<Value> {
    let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
    Scope { cx: &mut cx, g: &mut h.rt.g, site, event: None }.lookup(name)
}

fn owned_node(h: &mut Harness, site: Site, name: &str) -> Option<NodeId> {
    let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
    Scope { cx: &mut cx, g: &mut h.rt.g, site, event: None }.find_decl(name).map(|found| match found {
        VarRef::Alias(node) | VarRef::Param(node) | VarRef::Derived(node) => node,
        VarRef::BindCell { node, .. } | VarRef::BindArgument { node, .. } | VarRef::Local { node, .. } => {
            node
        }
    })
}

#[test]
fn scope_reads_borrow_declarations() {
    let document = package(
        "s",
        &[
            (
                "templates/widget.dsn",
                "thing widget\n  structure.template: true\n  interaction.focus.focusable: true\n  \
                 accessibility.label: \"Widget\"\n  structure.parameters: { $value: bind number?, $owned: bind { value: number }?, $enabled: boolean = true }\n  \
                 existence.mounted: $enabled\n  \
                 state.local: { $inner: list<list<number>>?, $mapped: map<list<number>>? }\n  \
                 state.derived: { $seen = $value }\n  content.text.value: \"{$value ?? 0}\"\n  \
                 interaction.pointer.click: [set $value = ($value ?? 0) + 1, stop]\n  \
                 interaction.pointer.double-click: [set $owned = { value: 7 }, stop]\n  \
                 interaction.pointer.context: [set $value = ($value ?? 0) + 2, stop]\n  \
                 interaction.pointer.press: [set $inner = [[1]], stop]\n",
            ),
            (
                "screens/s.dsn",
                "thing s\n  structure.parameters: { $gate: boolean = true }\n  existence.mounted: $gate\n  \
                 state.local: { $outer: { value: number }?, $inner = 40, $values: list<number> = [10, 20], $at = 0 }\n  \
                 state.derived: { $mirrored = $outer }\n  interaction.pointer.wheel: set $at = 1\n  \
                 interaction.pointer.move: set $at = 9\n  interaction.pointer.context: set $at = 0\n\n  \
                 thing bound\n    structure.instance: widget\n    value: $values[$at]\n    owned: $outer\n\n  \
                 thing free\n    structure.instance: widget\n\n  \
                 thing row\n    structure.each: [3, 4] as $row, $i key $row\n    existence.mounted: $row == 3\n\n    \
                 thing child\n      content.text.value: \"{$row}:{$i}\"\n",
            ),
        ],
    );
    let mut h = Harness::launch(&document);
    let root = h.find("screens/s.dsn#s");
    let bound = h.find("screens/s.dsn#s/bound");
    let free = h.find("screens/s.dsn#s/free");
    let row = h.find("screens/s.dsn#s/row[3]");
    let child = h.find("screens/s.dsn#s/row[3]/child");
    let own = Site::Thing(root, LayerKind::Own);
    let host = Site::Thing(bound, LayerKind::Own);
    let template = Site::Thing(bound, LayerKind::Template);
    let private = Site::Thing(free, LayerKind::Template);
    let nested = Site::Thing(child, LayerKind::Own);
    let root_copy = Site::Copy(h.rt.w.thing(root).unwrap().copy, LayerKind::Own);
    let bound_copy = Site::Copy(h.rt.w.thing(bound).unwrap().copy, LayerKind::Template);
    let row_copy = Site::Copy(h.rt.w.thing(row).unwrap().copy, LayerKind::Own);

    // The copy sites use the same path as pre-mount argument/guard evaluation.
    assert_eq!(node(&mut h, own, "gate"), node(&mut h, root_copy, "gate"));
    assert_eq!(read(&mut h, root_copy, "gate").unwrap(), Value::Boolean(true));
    assert_eq!(node(&mut h, root_copy, "outer"), None);
    assert_eq!(node(&mut h, template, "enabled"), node(&mut h, bound_copy, "enabled"));
    assert_eq!(node(&mut h, template, "value"), node(&mut h, bound_copy, "value"));
    assert_eq!(node(&mut h, nested, "row"), node(&mut h, row_copy, "row"));
    assert_eq!(read(&mut h, nested, "row").unwrap(), Value::Number(3.0));
    assert_eq!(read(&mut h, nested, "i").unwrap(), Value::Number(0.0));
    assert_eq!(h.leaf(child, "content.text.value"), Value::text("3:0"));

    // Host declarations and template declarations remain separate scopes.
    assert_eq!(node(&mut h, host, "outer"), node(&mut h, own, "outer"));
    assert_eq!(read(&mut h, host, "inner").unwrap(), Value::Number(40.0));
    assert_eq!(read(&mut h, template, "inner").unwrap(), Value::None);
    assert_ne!(node(&mut h, host, "inner"), node(&mut h, template, "inner"));
    assert_eq!(read(&mut h, template, "outer").unwrap_err().code, "D1006");
    assert_eq!(node(&mut h, host, "enabled"), None);
    assert_eq!(read(&mut h, private, "value").unwrap(), Value::None);
    assert_eq!(read(&mut h, private, "owned").unwrap(), Value::None);
    for (site, names) in [
        (own, &["gate", "outer", "values", "mirrored"][..]),
        (template, &["value", "owned", "enabled", "inner", "mapped", "seen"][..]),
        (private, &["value", "owned"][..]),
        (nested, &["row", "i"][..]),
    ] {
        for name in names {
            assert_eq!(node(&mut h, site, name), owned_node(&mut h, site, name));
        }
    }

    take_decl_clones();
    h.click(free);
    h.fire(free, "interaction.pointer.double-click", Payload::none());
    assert_eq!(read(&mut h, private, "value").unwrap(), Value::Number(1.0));
    let seven = Value::record([(Rc::from("value"), Value::Number(7.0))].into_iter().collect());
    assert_eq!(read(&mut h, private, "owned").unwrap(), seven);
    assert_eq!(read(&mut h, own, "outer").unwrap(), Value::None);
    let private_write_clones = take_decl_clones();

    take_decl_clones();
    h.click(bound);
    assert_eq!(
        read(&mut h, own, "values").unwrap(),
        Value::list(vec![Value::Number(11.0), Value::Number(20.0)])
    );
    h.fire(root, "interaction.pointer.wheel", Payload::none());
    assert_eq!(read(&mut h, template, "value").unwrap(), Value::Number(20.0));
    h.fire(bound, "interaction.pointer.context", Payload::none());
    assert_eq!(
        read(&mut h, own, "values").unwrap(),
        Value::list(vec![Value::Number(11.0), Value::Number(22.0)])
    );
    h.fire(bound, "interaction.pointer.double-click", Payload::none());
    assert_eq!(read(&mut h, own, "outer").unwrap(), seven);
    h.fire(bound, "interaction.pointer.press", Payload::none());
    assert_eq!(
        read(&mut h, template, "inner").unwrap(),
        Value::list(vec![Value::list(vec![Value::Number(1.0)])])
    );
    assert_eq!(read(&mut h, host, "inner").unwrap(), Value::Number(40.0));
    let bind_write_clones = take_decl_clones();
    assert!(h.diagnostics().is_empty());

    // A moved bind path reads none and rejects a write at the current index.
    h.fire(root, "interaction.pointer.move", Payload::none());
    assert_eq!(read(&mut h, template, "value").unwrap(), Value::None);
    h.click(bound);
    let diagnostics = h.diagnostics();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert!(diagnostics[0].starts_with("R7002"), "{diagnostics:?}");
    assert_eq!(read(&mut h, own, "at").unwrap(), Value::Number(9.0));
    assert_eq!(h.leaf(bound, "content.text.value"), Value::text("0"));
    assert_eq!(
        read(&mut h, own, "values").unwrap(),
        Value::list(vec![Value::Number(11.0), Value::Number(22.0)])
    );
    h.fire(root, "interaction.pointer.context", Payload::none());
    assert_eq!(read(&mut h, template, "value").unwrap(), Value::Number(11.0));
    assert_eq!(read(&mut h, template, "seen").unwrap(), Value::Number(11.0));
    assert_eq!(h.leaf(bound, "content.text.value"), Value::text("11"));
    assert!(h.diagnostics().is_empty());

    // Scalar clone calls are not allocation counts. These read types
    // have real Optional/List/Map Box wrappers even when their value is none.
    take_decl_clones();
    for _ in 0..64 {
        assert_eq!(read(&mut h, own, "outer").unwrap(), seven);
        assert_eq!(read(&mut h, template, "mapped").unwrap(), Value::None);
        assert_eq!(read(&mut h, private, "inner").unwrap(), Value::None);
        assert_eq!(read(&mut h, private, "owned").unwrap(), seven);
        assert_eq!(read(&mut h, template, "value").unwrap(), Value::Number(11.0));
    }
    let read_clones = take_decl_clones();
    assert!(private_write_clones.0 > 0, "writes still own their declared types");
    assert!(bind_write_clones.1 > 0, "bind writes still own their argument");
    assert_eq!(read_clones, (0, 0), "reads need only the resolved nodes");
}
