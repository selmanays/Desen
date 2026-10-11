//! Leaves no line, spread or engine can give a value read their schema
//! default without a node of their own (03 §11.2), and read exactly as
//! before: the same values, the same invalidation, the same diagnostics.

use super::*;
use crate::leaf;
use crate::schema::Leaf;

fn default_of(leaf: Leaf) -> Value {
    crate::syntax::parse_expr(leaf.entry().map_or("none", |e| e.default)).unwrap_or(Value::None)
}

#[test]
fn only_leaves_a_thing_can_assign_get_a_node() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $fill = #FF0000 }\n  appearance.fill.color: $fill\n  \
             layout.distribution.padding: 8\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    assert!(!h.rt.leaves_current(s), "nothing was read yet");
    let before = h.rt.g.len();
    for leaf in Leaf::all() {
        let value = h.rt.leaf(&mut *h.host, s, leaf);
        match leaf.path() {
            "appearance.fill.color" => {
                assert_eq!(value, Value::Color(crate::value::Color { r: 255, g: 0, b: 0, a: 255 }))
            }
            "structure.screen" => assert_eq!(value, Value::Boolean(true)),
            path if path.starts_with("layout.distribution.padding.") => assert_eq!(value, Value::Number(8.0)),
            _ => assert_eq!(value, default_of(leaf), "{}", leaf.path()),
        }
    }
    let binds = Leaf::all().filter(|l| l.is_bind()).count();
    // A node per assigned leaf (the fill, four paddings and screen role) and per bind
    // leaf, the three lines, a cell per unassigned bind leaf's engine value,
    // and the presence cell.
    assert_eq!(h.rt.g.len() - before, (6 + binds) + 3 + binds + 1);
    assert!(h.rt.leaves_current(s));
    assert!(h.diagnostics().is_empty());
    // Each of those leaves has its own slot of the definition's table.
    let t = h.rt.w.thing(s).unwrap();
    let slots = h.rt.w.program.def(t.def).unwrap().leaves.len();
    assert_eq!(slots, 6 + binds);
    assert_eq!(t.leaves.values().count(), slots + 1, "every slot and the presence cell");
    let again = h.rt.leaf(&mut *h.host, s, leaf!("layout.distribution.padding.end"));
    assert_eq!((again, h.rt.w.thing(s).unwrap().leaves.values().count()), (Value::Number(8.0), slots + 1));
}

/// A value that read a leaf without a node of another thing, through a
/// thing held in state, recomputes when that thing unmounts: the read now
/// fails (R7011), as it did through the leaf's node.
#[test]
fn a_default_read_goes_stale_when_its_thing_unmounts() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $shown = true, $target: thing? }\n  \
             content.text.value: $target != none ? \"{$target.existence.opacity}\" : \"none\"\n  \
             interaction.pointer.click: set $target = @other\n  \
             interaction.pointer.double-click: set $shown = false\n\n  \
             thing other\n    existence.mounted: $shown\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("none"));
    h.click(s);
    assert_eq!(h.leaf(s, "content.text.value"), Value::text("1"));
    assert!(h.diagnostics().is_empty());
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert!(h.rt.find("screens/s.dsn#s/other").is_none());
    assert_eq!(h.leaf(s, "content.text.value"), Value::text(""), "the failing line gives the default");
    let diagnostics = h.diagnostics();
    assert!(diagnostics.iter().any(|d| d.starts_with("R7011")), "{diagnostics:?}");
}

#[test]
fn screen_root_sizes_reject_any_and_dynamic_spread_fill_at_runtime() {
    for source in ["  geometry.size: $size\n", "  structure.spread: $spread\n"] {
        let body = format!(
            "thing s\n  state.local: {{ $size: any = fill, $spread: map<any> = {{ geometry.size: fill }} }}\n  \
             interaction.pointer.click: [set $size = 240, set $spread = {{ geometry.size: 240 }}]\n{source}\n  \
             thing child\n    geometry.size: $size\n\n  \
             thing panel\n    structure.instance: panel\n"
        );
        let package = package(
            "s",
            &[
                ("screens/s.dsn", &body),
                ("templates/panel.dsn", "thing panel\n  structure.template: true\n  geometry.size: fill\n"),
            ],
        );
        let mut h = Harness::launch(&package);
        let s = h.find("screens/s.dsn#s");
        let child = h.find("screens/s.dsn#s/child");
        let panel = h.find("screens/s.dsn#s/panel");
        for key in ["geometry.size.width", "geometry.size.height"] {
            assert_eq!(h.leaf(s, key), Value::symbol("fit"), "{source} {key}");
            assert_eq!(h.leaf(child, key), Value::symbol("fill"));
            assert_eq!(h.leaf(panel, key), Value::symbol("fill"));
        }
        let code = if source.contains("structure.spread") { "R7015" } else { "R7006" };
        let diagnostics = h.diagnostics();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(diagnostics.iter().all(|d| d.starts_with(code)), "{diagnostics:?}");
        h.click(s);
        for key in ["geometry.size.width", "geometry.size.height"] {
            assert_eq!(h.leaf(s, key), Value::Number(240.0));
            assert_eq!(h.leaf(child, key), Value::Number(240.0));
        }
        assert!(h.diagnostics().is_empty());
    }
}

/// `leaves_current` and `leaves_unchanged_since` see a thing's first leaf
/// read since it mounted, whether the leaf has a node or not; a later
/// first read of a default changes nothing.
#[test]
fn a_first_read_after_a_mark_is_a_change() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $n = 1 }\n  interaction.pointer.click: increment $n\n\n  thing a\n    geometry.size.width: $n\n\n  thing b\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let [a, b] = ["a", "b"].map(|n| h.find(&format!("screens/s.dsn#s/{n}")));
    let mark = h.rt.mark();
    assert!(!h.rt.leaves_unchanged_since(b, mark) && !h.rt.leaves_current(b));
    assert_eq!(
        h.rt.leaf(&mut *h.host, b, leaf!("geometry.size.width")),
        default_of(leaf!("geometry.size.width"))
    );
    assert!(h.rt.leaves_current(b));
    assert!(!h.rt.leaves_unchanged_since(b, mark), "read for the first time after the mark");
    let mark = h.rt.mark();
    assert!(h.rt.leaves_unchanged_since(b, mark));
    assert_eq!(h.rt.leaf(&mut *h.host, b, leaf!("appearance.fill.color")), Value::None);
    assert!(
        h.rt.leaves_unchanged_since(b, mark),
        "a default never changes, so a first read of one is no change"
    );

    assert_eq!(h.rt.leaf(&mut *h.host, a, leaf!("geometry.size.width")), Value::Number(1.0));
    let mark = h.rt.mark();
    assert!(h.rt.leaves_current(a) && h.rt.leaves_unchanged_since(a, mark));
    let s = h.find("screens/s.dsn#s");
    h.click(s);
    assert!(!h.rt.leaves_current(a), "its width went stale");
    assert!(h.rt.leaves_current(b), "only defaults were read");
    assert_eq!(h.rt.leaf(&mut *h.host, a, leaf!("geometry.size.width")), Value::Number(2.0));
    assert!(h.rt.leaves_current(a) && !h.rt.leaves_unchanged_since(a, mark));
    assert!(h.rt.leaves_unchanged_since(b, mark));
}

/// The table of what derived nodes compute answers only for the node that
/// holds a place now: a removed node's place, reused by a new node with a
/// new generation, says nothing about the old one.
#[test]
fn node_kinds_follow_the_graphs_places() {
    use super::world::{NodeKind, NodeKinds};
    let mut g = G::new();
    let mut kinds = NodeKinds::default();
    let cell = g.cell(Value::None);
    let a = g.derived();
    kinds.insert(a, NodeKind::IdIndex);
    assert_eq!(kinds.get(&a), Some(&NodeKind::IdIndex));
    assert_eq!(kinds.get(&cell), None);
    g.remove(a);
    let b = g.derived();
    assert_eq!(b.index(), a.index(), "the place is reused");
    assert_eq!(kinds.get(&b), None);
    assert_eq!(kinds.remove(&b), None);
    let copy = super::world::CopyId(3);
    kinds.insert(b, NodeKind::Mounted { copy });
    assert_eq!(kinds.get(&a), None);
    assert_eq!(kinds.remove(&a), None, "an old id removes nothing");
    assert_eq!(kinds.remove(&b), Some(NodeKind::Mounted { copy }));
    assert_eq!(kinds.get(&b), None);
}

#[test]
fn scene_literal_sources_share_resolution_without_reactive_nodes() {
    let package = package(
        "s",
        &[
            (
                "screens/s.dsn",
                "thing s\n  state.local: { $color = #FF0000, $shown = true }\n  \
                 interaction.pointer.click: [set $color = #0000FF, set $shown = false]\n\n  \
                 thing first\n    structure.instance: tile\n    appearance.fill.color: none\n\n  \
                 thing second\n    structure.instance: tile\n\n  \
                 thing changing\n    existence.mounted: $shown\n    appearance.fill.color: $color\n",
            ),
            (
                "templates/tile.dsn",
                "thing tile\n  structure.template: true\n  appearance.fill.color: #00FF00\n  \
                 layout.distribution.padding: 8\n  existence.opacity: 0.5\n",
            ),
        ],
    );
    let mut h = Harness::launch(&package);
    let root = h.find("screens/s.dsn#s");
    let first = h.find("screens/s.dsn#s/first");
    let second = h.find("screens/s.dsn#s/second");
    let changing = h.find("screens/s.dsn#s/changing");
    let before = h.rt.g.len();
    let paths = ["appearance.fill.color", "layout.distribution.padding.start", "existence.opacity"];
    for thing in [first, second] {
        for path in paths {
            let leaf = Leaf::of(path).unwrap();
            let scene = h.rt.scene_leaf(&mut *h.host, thing, leaf);
            assert_eq!(
                scene,
                match path {
                    "appearance.fill.color" => crate::syntax::parse_expr("#00FF00").unwrap(),
                    "existence.opacity" => Value::Number(0.5),
                    _ => Value::Number(8.0),
                }
            );
        }
    }
    assert_eq!(h.rt.g.len(), before, "literal snapshots add no reactive nodes");
    let mark = h.rt.mark();
    let leaves = paths.map(|path| Leaf::of(path).unwrap());
    assert!(h.rt.read_leaves_unchanged_since(first, &leaves, mark));
    let fixed_reads = h.rt.resolve_read_leaves(first, &leaves).unwrap();
    let empty_reads = h.rt.resolve_read_leaves(first, &[]).unwrap();
    assert!(h.rt.resolved_reads_unchanged_since(&fixed_reads, first, mark));
    assert!(h.rt.resolved_reads_unchanged_since(&empty_reads, first, mark));
    assert!(!h.rt.resolved_reads_unchanged_since(&fixed_reads, second, mark));
    let other = Harness::launch(&package);
    let other_first = other.find("screens/s.dsn#s/first");
    assert_eq!(other_first, first, "separate runtime arenas can have identical handles");
    assert!(!other.rt.resolved_reads_unchanged_since(&fixed_reads, other_first, other.rt.mark()));
    for thing in [first, second] {
        for path in paths {
            let scene = h.rt.scene_leaf(&mut *h.host, thing, Leaf::of(path).unwrap());
            assert_eq!(scene, h.leaf(thing, path), "ordinary expression readers agree");
        }
    }
    assert!(
        !h.rt.resolved_reads_unchanged_since(&empty_reads, first, mark),
        "a newly read presence cell invalidates even an empty set"
    );
    assert_eq!(
        h.rt.resolved_reads_unchanged_since(&fixed_reads, first, mark),
        h.rt.read_leaves_unchanged_since(first, &leaves, mark),
    );
    let color = Leaf::of("appearance.fill.color").unwrap();
    assert_eq!(h.rt.scene_leaf(&mut *h.host, changing, color), h.state(root, "color"));
    let marked = h.rt.mark();
    let changing_reads = h.rt.resolve_read_leaves(changing, &[color]).unwrap();
    let mounted_reads = h.rt.resolve_read_leaves(changing, &[]).unwrap();
    h.click(root);
    assert!(!h.rt.read_leaves_unchanged_since(changing, &[color], marked));
    assert_eq!(h.rt.scene_leaf(&mut *h.host, changing, color), Value::None);
    assert!(!h.rt.resolved_reads_unchanged_since(&changing_reads, changing, marked));
    assert!(!h.rt.resolved_reads_unchanged_since(&mounted_reads, changing, marked));
    assert_eq!(h.rt.scene_leaf(&mut *h.host, first, color), crate::syntax::parse_expr("#00FF00").unwrap());
    assert!(h.diagnostics().is_empty());
    assert_scene_cache_keeps_dynamic_failures_and_engine_written_binds_live();
}

fn assert_scene_cache_keeps_dynamic_failures_and_engine_written_binds_live() {
    let package = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $width: any = \"bad\", $color = #FF0000 }\n  \
             interaction.pointer.click: [set $width = 12, set $color = #0000FF]\n\n  \
             thing fixed\n    structure.each: [1, 2] as $item\n    \
             identity.metadata: { stable: [1, 2] }\n    appearance.fill.color: #00FF00\n\n  \
             thing changing\n    geometry.size.width: $width\n    appearance.fill.color: $color\n\n  \
             thing spread\n    structure.spread: { existence.opacity: 0.75 }\n",
        )],
    );
    let mut h = Harness::launch(&package);
    let root = h.find("screens/s.dsn#s");
    let first = h.find("screens/s.dsn#s/fixed[1]");
    let second = h.find("screens/s.dsn#s/fixed[2]");
    let changing = h.find("screens/s.dsn#s/changing");
    let spread = h.find("screens/s.dsn#s/spread");
    // Sparse source sets, composites, all bind leaves and a spread's full
    // coverage must use the same slot and source order as the definition.
    for def in &h.rt.w.program.defs {
        for leaf in Leaf::all() {
            let expected = def.leaves.leaves().iter().position(|&assigned| assigned == leaf);
            assert_eq!(def.leaves.slot(leaf), expected, "{}: {}", def.name, leaf.path());
        }
    }
    let metadata = leaf!("identity.metadata");
    let color = leaf!("appearance.fill.color");
    let width = leaf!("geometry.size.width");
    assert!(
        h.rt.resolve_read_leaves(changing, &[color, width]).is_none(),
        "unread dynamic slots retain the ordinary fallback"
    );
    let before = h.rt.g.len();
    for thing in [first, second] {
        assert_eq!(
            h.rt.scene_leaf(&mut *h.host, thing, metadata),
            record(&[("stable", Value::list(vec![Value::Number(1.0), Value::Number(2.0)]))]),
        );
        assert_eq!(
            h.rt.scene_leaf(&mut *h.host, thing, color),
            crate::syntax::parse_expr("#00FF00").unwrap(),
        );
    }
    assert_eq!(h.rt.g.len(), before, "fixed snapshots need no reactive nodes for either copy");
    let fixed_mark = h.rt.mark();
    assert_eq!(h.rt.scene_leaf(&mut *h.host, changing, color), h.state(root, "color"));
    assert_eq!(h.rt.scene_leaf(&mut *h.host, changing, width), default_of(width));
    let diagnostics = h.diagnostics();
    assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
    assert!(diagnostics[0].starts_with("R7006 "), "{diagnostics:?}");
    assert_eq!(h.rt.scene_leaf(&mut *h.host, spread, leaf!("existence.opacity")), Value::Number(0.75),);
    let marked = h.rt.mark();
    let reads = h.rt.resolve_read_leaves(changing, &[color, width]).unwrap();
    assert!(h.rt.resolved_reads_unchanged_since(&reads, changing, marked));
    h.click(root);
    assert!(!h.rt.resolved_reads_unchanged_since(&reads, changing, marked));
    assert!(!h.rt.read_leaves_unchanged_since(changing, &[color, width], marked));
    assert_eq!(h.rt.scene_leaf(&mut *h.host, changing, width), Value::Number(12.0));
    assert_eq!(h.rt.scene_leaf(&mut *h.host, changing, color), h.state(root, "color"));
    assert!(h.rt.read_leaves_unchanged_since(first, &[metadata, color], fixed_mark));

    let input = leaf!("input.value");
    let original = h.rt.scene_leaf(&mut *h.host, first, input);
    assert_eq!(h.rt.scene_leaf(&mut *h.host, second, input), original);
    let bind_mark = h.rt.mark();
    let bind_reads = h.rt.resolve_read_leaves(first, &[input]).unwrap();
    assert_eq!(h.rt.builtin_write(&mut *h.host, first, input, Value::text("typed")), Ok(true),);
    assert!(!h.rt.read_leaves_unchanged_since(first, &[input], bind_mark));
    assert!(!h.rt.resolved_reads_unchanged_since(&bind_reads, first, bind_mark));
    assert_eq!(h.rt.scene_leaf(&mut *h.host, first, input), Value::text("typed"));
    assert_eq!(h.rt.scene_leaf(&mut *h.host, second, input), original);
    assert!(h.diagnostics().is_empty());
    let mark = h.rt.mark();
    let reads = h.rt.resolve_read_leaves(changing, &[color, width]).unwrap();
    let empty = h.rt.resolve_read_leaves(changing, &[]).unwrap();
    let nodes = h.rt.w.thing(changing).unwrap().leaves.values().copied().collect::<Vec<_>>();
    for node in nodes {
        h.rt.g.remove(node);
    }
    h.rt.w.thing_mut(changing).unwrap().leaves.clear();
    assert!(
        !h.rt.resolved_reads_unchanged_since(&reads, changing, mark),
        "removed generations invalidate cached handles"
    );
    assert!(
        !h.rt.resolved_reads_unchanged_since(&empty, changing, mark),
        "removing the presence cell invalidates even an empty set"
    );
    h.rt.scene_leaf(&mut *h.host, changing, color);
    h.rt.scene_leaf(&mut *h.host, changing, width);
    assert!(
        !h.rt.resolved_reads_unchanged_since(&reads, changing, h.rt.mark()),
        "hydrated nodes cannot revive removed handles"
    );
    assert!(
        !h.rt.resolved_reads_unchanged_since(&empty, changing, h.rt.mark()),
        "a new presence generation cannot revive an empty set"
    );
}

/// Mount keeps only the slot fields it reads. A long keyed slot must not
/// copy its growing sibling list for every new thing (07 §8.3).
#[test]
fn mounting_keyed_copies_keeps_scalar_slot_snapshot_work_bounded() {
    let count = 32;
    let document = package(
        "s",
        &[(
            "screens/s.dsn",
            &format!(
                "thing s\n  state.local: {{ $log: list<text> = [] }}\n\n  \
                 thing row\n    structure.each: range({count})\n    \
                 state.local: {{ $a: text = uid(), $b: text = uid() }}\n    \
                 lifecycle.create: add \"row-create {{$item}}\" to $log\n    \
                 lifecycle.mount: add \"row-mount {{$item}}\" to $log\n\n    \
                 thing child\n      state.local: {{ $c: text = uid() }}\n      \
                 lifecycle.create: add \"child-create {{$item}}\" to $log\n      \
                 lifecycle.mount: add \"child-mount {{$item}}\" to $log\n"
            ),
        )],
    );
    mount::take_slot_snapshot_copies();
    let mut h = Harness::launch(&document);
    let copied_ids = mount::take_slot_snapshot_copies();
    let root = h.find("screens/s.dsn#s");
    let mut rng = crate::base::rng::SplitMix64::new(7);
    let mut expected = Vec::new();
    for index in 0..count {
        let row = h.find(&format!("screens/s.dsn#s/row[{index}]"));
        let child = h.find(&format!("screens/s.dsn#s/row[{index}]/child"));
        assert_eq!(h.state(row, "a"), Value::text(&rng.next_uid()));
        assert_eq!(h.state(row, "b"), Value::text(&rng.next_uid()));
        assert_eq!(h.state(child, "c"), Value::text(&rng.next_uid()));
        expected.extend([
            Value::text(&format!("row-create {index}")),
            Value::text(&format!("child-create {index}")),
            Value::text(&format!("child-mount {index}")),
            Value::text(&format!("row-mount {index}")),
        ]);
    }
    assert_eq!(h.state(root, "log"), Value::list(expected));
    assert!(h.diagnostics().is_empty());
    assert!(
        copied_ids <= h.rt.things().len() * 2,
        "slot snapshots copied {copied_ids} sibling IDs for {} mounted things",
        h.rt.things().len(),
    );
}

#[test]
fn successful_source_fields_keep_independent_leaf_dependencies() {
    let mut resources = Vec::new();
    for spread in [false, true] {
        let source = if spread {
            "structure.spread: { appearance.border.width: $fields.width, appearance.border.color: $fields.color }"
        } else {
            "appearance.border: $fields"
        };
        let body = format!(
            "thing s\n  state.local: {{ $fields: map<any> = {{ width: 8, color: #FF0000 }}, $shown = true }}\n  \
             interaction.pointer.click: increment $fields.width\n  \
             interaction.pointer.double-click: set $fields.width = none\n  \
             interaction.pointer.move: set $fields = {{ color: #FF0000 }}\n  \
             interaction.pointer.wheel: set $fields = {{ width: 11, color: #FF0000 }}\n  \
             interaction.pointer.press: set $shown = false\n  \
             interaction.pointer.context: set $shown = true\n\n  \
             thing panel\n    structure.instance: panel\n    existence.mounted: $shown\n    {source}\n"
        );
        let document = package(
            "s",
            &[
                ("screens/s.dsn", &body),
                (
                    "templates/panel.dsn",
                    "thing panel\n  structure.template: true\n  appearance.border.width: 17\n  appearance.border.color: #0000FF\n",
                ),
            ],
        );
        let mut h = Harness::launch(&document);
        let root = h.find("screens/s.dsn#s");
        let panel = h.find("screens/s.dsn#s/panel");
        let check = |h: &mut Harness, target, width| {
            assert_eq!(h.leaf(target, "appearance.border.width.top"), Value::Number(width));
            assert_eq!(
                h.leaf(target, "appearance.border.color"),
                crate::syntax::parse_expr("#FF0000").unwrap()
            );
            assert!(h.diagnostics().is_empty());
        };
        check(&mut h, panel, 8.0);
        h.click(root);
        check(&mut h, panel, 9.0);
        let t = h.rt.w.thing(panel).unwrap();
        let def = h.rt.w.program.def(t.def).unwrap();
        let leaves = [leaf!("appearance.border.width.top"), leaf!("appearance.border.color")]
            .map(|leaf| t.leaves.get(def.leaves.slot(leaf).unwrap()).unwrap());
        let source = if spread {
            *t.spreads.get(&LayerKind::Own).unwrap()
        } else {
            let index = def.layer.props.iter().position(|line| &*line.key == "appearance.border").unwrap();
            *t.lines.get(&(LayerKind::Own, index)).unwrap()
        };
        let expression = if spread {
            def.layer.spread.as_ref().unwrap().clone()
        } else {
            def.layer.props.iter().find(|line| &*line.key == "appearance.border").unwrap().value.clone()
        };
        super::super::props::take_computations();
        h.click(root);
        check(&mut h, panel, 10.0);
        let work = super::super::props::take_computations();
        resources.push((
            work.get(&source).copied().unwrap_or(0),
            leaves.map(|id| work.get(&id).copied().unwrap_or(0)).iter().sum::<usize>(),
        ));
        let cost = if spread { 5 } else { 1 };
        for budget in [cost, cost - 1] {
            let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
            cx.w.budgets.push(super::super::world::Budget::Evaluation(budget));
            let result = super::super::props::eval_at(
                &mut cx,
                &mut h.rt.g,
                super::super::world::Site::Thing(panel, LayerKind::Own),
                &expression,
            );
            assert!(matches!(cx.w.budgets.pop(), Some(super::super::world::Budget::Evaluation(0))));
            if budget == cost {
                assert!(matches!(result, Ok(Value::Record(_))));
            } else {
                assert_eq!(result.unwrap_err().code, "R7201");
            }
        }
        h.fire(root, "interaction.pointer.double-click", Payload::none());
        check(&mut h, panel, 17.0);
        h.fire(root, "interaction.pointer.move", Payload::none());
        check(&mut h, panel, 17.0);
        h.fire(root, "interaction.pointer.wheel", Payload::none());
        check(&mut h, panel, 11.0);
        h.fire(root, "interaction.pointer.press", Payload::none());
        assert!(h.rt.find("screens/s.dsn#s/panel").is_none());
        h.fire(root, "interaction.pointer.context", Payload::none());
        let remounted = h.find("screens/s.dsn#s/panel");
        assert_ne!(remounted, panel);
        check(&mut h, remounted, 11.0);
    }

    // A failed conversion returns the default, but each later source change
    // still reports the failure, rather than refining the default's read.
    let document = package(
        "s",
        &[(
            "screens/s.dsn",
            "thing s\n  state.local: { $fields: map<any> = { width: \"invalid\", color: #FF0000 } }\n  \
             interaction.pointer.click: set $fields.color = #0000FF\n  \
             interaction.pointer.double-click: set $fields.color = #00FF00\n  \
             appearance.border: $fields\n",
        )],
    );
    let mut h = Harness::launch(&document);
    let root = h.find("screens/s.dsn#s");
    for path in [None, Some("interaction.pointer.click"), Some("interaction.pointer.double-click")] {
        if let Some(path) = path {
            h.fire(root, path, Payload::none());
        }
        assert_eq!(
            h.leaf(root, "appearance.border.width.top"),
            default_of(leaf!("appearance.border.width.top"))
        );
        let diagnostics = h.diagnostics();
        assert_eq!(diagnostics.len(), 1, "{diagnostics:?}");
        assert!(diagnostics[0].starts_with("R7006"), "{diagnostics:?}");
    }
    assert_eq!(h.leaf(root, "appearance.border.color"), crate::syntax::parse_expr("#00FF00").unwrap());
    assert!(h.diagnostics().is_empty());

    assert_eq!(resources, [(1, 1), (1, 1)], "a changed source reevaluates only the changed leaf");
}
