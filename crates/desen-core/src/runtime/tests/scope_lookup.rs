//! Reads keep the same scoped nodes without owning declaration metadata.

use super::*;
use crate::eval::EvalResult;
use crate::reactive::NodeId;
use crate::runtime::scope::{Scope, VarRef, take_decl_clones};
use crate::runtime::world::Site;

fn node(h: &mut Harness, site: Site, name: &str) -> Option<NodeId> {
    let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
    Scope { cx: &mut cx, g: &mut h.rt.g, site, event: None, tokens: Default::default() }.find_var(name)
}

fn read(h: &mut Harness, site: Site, name: &str) -> EvalResult<Value> {
    let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
    Scope { cx: &mut cx, g: &mut h.rt.g, site, event: None, tokens: Default::default() }.lookup(name)
}

fn owned_node(h: &mut Harness, site: Site, name: &str) -> Option<NodeId> {
    let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
    let found = Scope { cx: &mut cx, g: &mut h.rt.g, site, event: None, tokens: Default::default() }
        .find_decl(name)?;
    match found {
        VarRef::Derived(node) => Some(node),
        VarRef::ItemAlias { copy } => cx.item_node(&mut h.rt.g, copy),
        VarRef::IndexAlias { copy } => cx.index_node(&mut h.rt.g, copy),
        VarRef::BindCell { node, .. } | VarRef::Local { node, .. } => Some(node),
        VarRef::Param { copy, index } | VarRef::BindArgument { copy, index, .. } => {
            cx.parameter_node(&mut h.rt.g, copy, index)
        }
        VarRef::DeferredDerived { thing, layer, index } => {
            cx.derived_declaration(&mut h.rt.g, thing, layer, index)
        }
    }
}

#[test]
fn warm_fields_track_selected_keys_without_repeating_consumers() {
    let document = package(
        "s",
        &[(
            "screens/s.dsn",
            r#"thing s
  state.local: { $data: map<any> = { a: { x: 1 }, b: { x: 2 }, unused: 0 }, $key = "a" }
  state.derived: { $direct = $data.a.x, $dynamic = $data[$key].x, $both = [$data.a.x, $data.b.x], $whole = [$data.a.x, keys($data)], $missing = $data.absent }
  interaction.pointer.click: set $data.unused = $data.unused + 1
  interaction.pointer.double-click: set $data.b.x = $data.b.x + 1
  interaction.pointer.press: set $data.a.x = $data.a.x + 1
  interaction.pointer.context: set $key = "b"
  interaction.pointer.move: set $data = { a: { x: 2 }, b: { x: 3 }, unused: 20, absent: none }
  interaction.pointer.wheel: set $data = { a: { x: 2 }, b: { x: 3 }, unused: 21 }
"#,
        )],
    );
    let mut h = Harness::launch(&document);
    let root = h.find("screens/s.dsn#s");
    let site = Site::Thing(root, LayerKind::Own);
    let names = ["direct", "dynamic", "both", "whole", "missing"];
    let nodes = names.map(|name| node(&mut h, site, name).unwrap());
    let check = |h: &mut Harness, a, b, dynamic| {
        assert_eq!(h.state(root, "direct"), Value::Number(a));
        assert_eq!(h.state(root, "dynamic"), Value::Number(dynamic));
        assert_eq!(h.state(root, "both"), Value::list(vec![Value::Number(a), Value::Number(b)]));
        let whole = h.state(root, "whole");
        let Value::List(items) = whole else { panic!("not a list") };
        assert_eq!(items[0], Value::Number(a));
        assert_eq!(h.state(root, "missing"), Value::None);
    };
    super::super::props::take_computations();
    check(&mut h, 1.0, 2.0, 1.0);
    h.click(root);
    check(&mut h, 1.0, 2.0, 1.0);
    let first = super::super::props::take_computations();
    assert!(nodes.iter().all(|node| first[node] == 2), "cold reads remain whole: {first:?}");
    for _ in 0..16 {
        h.click(root);
        check(&mut h, 1.0, 2.0, 1.0);
    }
    let unrelated = super::super::props::take_computations();
    h.fire(root, "interaction.pointer.double-click", Payload::none());
    check(&mut h, 1.0, 3.0, 1.0);
    h.fire(root, "interaction.pointer.context", Payload::none());
    check(&mut h, 1.0, 3.0, 3.0);
    h.fire(root, "interaction.pointer.press", Payload::none());
    check(&mut h, 2.0, 3.0, 3.0);
    h.fire(root, "interaction.pointer.move", Payload::none());
    check(&mut h, 2.0, 3.0, 3.0);
    let present = h.state(root, "whole");
    h.fire(root, "interaction.pointer.wheel", Payload::none());
    check(&mut h, 2.0, 3.0, 3.0);
    assert_ne!(h.state(root, "whole"), present, "whole reads observe key presence");
    assert!(h.diagnostics().is_empty());

    let grow = vec!["set $text = \"{$text}{$text}\""; 20].join(", ");
    let many = format!("[{}]", vec!["$text"; 100].join(", "));
    let document = package(
        "s",
        &[
            (
                "templates/item.dsn",
                "thing item\n  structure.template: true\n  structure.parameters: { $label: text }\n  content.text.value: $label\n",
            ),
            (
                "screens/s.dsn",
                &format!(
                    r#"thing s
  state.local: {{ $items: list<any> = [{{ id: 1, label: "A", unused: 0, show: true }}, {{ id: 2, label: "B", unused: 0, show: true }}], $big = false, $text = "x" }}
  interaction.pointer.click: increment $items[0].unused
  interaction.pointer.double-click: set $items[0].label = "Edited"
  interaction.pointer.context: set $items = reverse($items)
  interaction.pointer.press: set $items = slice($items, 0, 1)
  interaction.pointer.wheel: set $items = [{{ id: 1, label: "Fresh", unused: 0, show: true }}, {{ id: 2, label: "B", unused: 0, show: true }}]
  interaction.pointer.move: [{grow}, set $big = true]
  interaction.pointer.release: set $big = false

  thing group
    existence.mounted: not $big

    thing row
      label: $row.label
      structure.instance: item
      structure.each: $items as $row, $i key $row.id
      existence.mounted: $row.show
      state.local: {{ $changes = 0 }}
      state.derived: {{ $selected = $row.label, $both = [$row.id, $row.label], $position = $i, $whole = $row }}
      logic.when($row.label, changes): increment $changes

  thing large
    existence.mounted: $big
    state.local: {{ $values: list<text> = {many} }}
"#
                ),
            ),
        ],
    );
    let mut aliased = Harness::launch(&document);
    let root = aliased.find("screens/s.dsn#s");
    let group = aliased.find("screens/s.dsn#s/group");
    let row = aliased.find("screens/s.dsn#s/group/row[1]");
    let other = aliased.find("screens/s.dsn#s/group/row[2]");
    let site = Site::Thing(row, LayerKind::Own);
    let mut alias_nodes = ["selected", "both", "position", "whole"]
        .map(|name| node(&mut aliased, site, name).unwrap())
        .to_vec();
    alias_nodes.push(node(&mut aliased, Site::Thing(row, LayerKind::Template), "label").unwrap());
    let check_alias = |h: &mut Harness, row, label: &str, position, unused, changes| {
        assert_eq!(h.state(row, "selected"), Value::text(label));
        assert_eq!(h.state(row, "both"), Value::list(vec![Value::Number(1.0), Value::text(label)]));
        assert_eq!(h.state(row, "position"), Value::Number(position));
        assert_eq!(h.state(row, "changes"), Value::Number(changes));
        assert_eq!(h.leaf(row, "content.text.value"), Value::text(label));
        assert_eq!(
            h.state(row, "whole"),
            record(&[
                ("id", Value::Number(1.0)),
                ("label", Value::text(label)),
                ("unused", Value::Number(unused)),
                ("show", Value::Boolean(true)),
            ])
        );
    };
    check_alias(&mut aliased, row, "A", 0.0, 0.0, 0.0);
    aliased.click(root);
    check_alias(&mut aliased, row, "A", 0.0, 1.0, 0.0);
    super::super::props::take_computations();
    for i in 0..16 {
        aliased.click(root);
        check_alias(&mut aliased, row, "A", 0.0, f64::from(i + 2), 0.0);
    }
    let alias_unrelated = super::super::props::take_computations();
    aliased.fire(root, "interaction.pointer.double-click", Payload::none());
    check_alias(&mut aliased, row, "Edited", 0.0, 17.0, 1.0);
    aliased.fire(root, "interaction.pointer.context", Payload::none());
    assert_eq!(aliased.rt.children(group), [other, row]);
    check_alias(&mut aliased, row, "Edited", 1.0, 17.0, 1.0);
    aliased.fire(root, "interaction.pointer.press", Payload::none());
    assert_eq!(aliased.rt.children(group), [other]);
    assert!(!aliased.rt.is_mounted(row));
    aliased.fire(root, "interaction.pointer.wheel", Payload::none());
    let fresh = aliased.find("screens/s.dsn#s/group/row[1]");
    assert_ne!(fresh, row);
    assert_eq!(aliased.rt.children(group), [fresh, other]);
    check_alias(&mut aliased, fresh, "Fresh", 0.0, 0.0, 0.0);
    assert!(aliased.diagnostics().is_empty());
    aliased.fire(root, "interaction.pointer.move", Payload::none());
    assert!(aliased.diagnostics().iter().any(|d| d.starts_with("R7206")));
    assert_eq!(aliased.rt.children(group), [fresh, other], "maintenance rollback restores keyed copies");
    check_alias(&mut aliased, fresh, "Fresh", 0.0, 0.0, 0.0);
    aliased.fire(root, "interaction.pointer.release", Payload::none());
    aliased.click(root);
    check_alias(&mut aliased, fresh, "Fresh", 0.0, 1.0, 0.0);
    aliased.fire(root, "interaction.pointer.double-click", Payload::none());
    check_alias(&mut aliased, fresh, "Edited", 0.0, 1.0, 1.0);
    assert!(aliased.diagnostics().is_empty());
    assert_eq!(
        alias_nodes.iter().map(|node| alias_unrelated.get(node).copied().unwrap_or(0)).collect::<Vec<_>>(),
        [0, 0, 0, 16, 0],
        "unread item fields must not rerun warm alias consumers"
    );
    assert_eq!(unrelated.get(&nodes[3]), Some(&16), "whole reads still recompute");
    assert_eq!(
        nodes.map(|node| unrelated.get(&node).copied().unwrap_or(0)),
        [0, 0, 0, 16, 0],
        "unread map changes must not rerun warm field consumers"
    );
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

#[test]
fn finding_a_name_does_not_visit_every_declaration() {
    let visited = |extra: usize| {
        let states: String = (0..extra).map(|i| format!("$d{i} = {i}, ")).collect();
        let source = format!(
            "thing s\n  state.derived: {{ {states}$last = 7 }}\n\n  thing inner\n    content.text.value: \"{{$last}}\"\n"
        );
        let document = package("s", &[("screens/s.dsn", source.as_str())]);
        let mut h = Harness::launch(&document);
        let inner = h.find("screens/s.dsn#s/inner");
        crate::compile::Layer::take_declarations_visited();
        assert!(node(&mut h, Site::Thing(inner, LayerKind::Own), "last").is_some());
        crate::compile::Layer::take_declarations_visited()
    };
    assert_eq!(visited(0), visited(200), "a lookup compared the name with every declaration");
}
