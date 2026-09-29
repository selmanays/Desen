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
fn missing_design_values_stay_absent() {
    let package = package("s", &[("screens/s.dsn", "thing s\n")]);
    let mut h = Harness::launch(&package);
    let s = h.find("screens/s.dsn#s");
    for path in [
        "appearance.border.color",
        "content.text.font",
        "content.text.size",
        "geometry.size.width",
        "layout.flow",
        "geometry.position.x",
        "input.readonly",
        "identity.tags",
    ] {
        assert_eq!(h.leaf(s, path), Value::None, "{path} must not be invented");
    }
}

#[test]
fn failed_winning_values_stay_absent_without_falling_through() {
    let package = package(
        "s",
        &[
            (
                "screens/s.dsn",
                "thing s\n\n  thing a\n    structure.instance: base\n    content.text.size: 1 / 0\n",
            ),
            ("templates/base.dsn", "thing base\n  structure.template: true\n  content.text.size: 20\n"),
        ],
    );
    let mut h = Harness::launch(&package);
    let a = h.find("screens/s.dsn#s/a");
    assert_eq!(h.leaf(a, "content.text.size"), Value::None);
    assert!(h.diagnostics().iter().any(|d| d.starts_with("R7004")));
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
    assert_eq!(h.leaf(s, "content.text.value"), Value::text(""));
    assert!(h.diagnostics().is_empty());
    h.fire(s, "interaction.pointer.double-click", Payload::none());
    assert!(h.rt.find("screens/s.dsn#s/other").is_none());
    assert_eq!(h.leaf(s, "content.text.value"), Value::None, "the failing line stays absent");
    let diagnostics = h.diagnostics();
    assert!(diagnostics.iter().any(|d| d.starts_with("R7011")), "{diagnostics:?}");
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
