//! Presented values are ordinary derived VM nodes with the source graph's
//! generations, dependencies, invalidation and mount lifetime.
use std::collections::BTreeMap;
pub(super) mod animation;
pub(super) mod clock;
pub(crate) mod exit;
pub(super) mod frame;
pub(super) mod transition;
use super::scope::Cx;
use super::world::{G, NodeKind, World};
use super::{ResolvedReads, props};
use crate::base::bytes::Count;
use crate::eval::{EvalError, EvalResult};
use crate::leaf;
use crate::reactive::NodeId;
use crate::schema::Leaf;
use crate::value::{ThingRef, Value};
use std::rc::Rc;

struct Presented {
    node: NodeId,
    track: Option<NodeId>,
    plan: crate::motion::plan::Plan,
    gate: Option<NodeId>,
    gate_mark: u64,
    gate_active: bool,
    snapshot: Option<animation::Snapshot>,
}
#[derive(Default)]
pub(crate) struct Presentations {
    nodes: BTreeMap<u64, BTreeMap<Leaf, Presented>>,
    pub(super) clocks: clock::Clocks,
    pub(super) transitions: transition::Transitions,
    animations: animation::Animations,
    pub(super) frames: frame::Frames,
    pub(super) mount_watch: std::rc::Weak<()>,
}
impl Presentations {
    pub(crate) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        use std::mem::size_of;
        Count::Most.map(self.nodes.len(), size_of::<u64>(), size_of::<BTreeMap<Leaf, Presented>>())
            + self
                .nodes
                .values()
                .map(|nodes| Count::Most.map(nodes.len(), size_of::<Leaf>(), size_of::<Presented>()))
                .sum::<usize>()
            + exit::subscription_heap(self, seen)
            + self.frames.heap_bytes()
            + self.animations.heap_bytes()
            + self.transitions.heap_bytes(seen)
            + self.clocks.heap_bytes()
            + self
                .nodes
                .values()
                .flat_map(|nodes| nodes.values())
                .map(|record| {
                    record.plan.heap_bytes()
                        + record.snapshot.as_ref().map_or(0, |snapshot| snapshot.heap_bytes(seen))
                })
                .sum::<usize>()
    }
    pub(crate) fn node(&self, mount: u64, leaf: Leaf) -> Option<NodeId> {
        self.nodes.get(&mount)?.get(&leaf).map(|record| record.node)
    }
}
// This is a source-shape proof, never an evaluated-value heuristic. Dynamic
// maps/spreads retain the ordinary reactive path. Literal uncovered leaves
// allocate no presentation or clock merely because a sibling leaf animates.
fn source_value<'a>(w: &'a World, thing: ThingRef, source: &crate::compile::Source) -> Option<&'a Value> {
    let crate::compile::Source::Line(layer, index) = *source else {
        return None;
    };
    let t = w.thing(thing)?;
    let owner = if layer == crate::compile::LayerKind::Own { t.def } else { t.template.unwrap_or(t.def) };
    Some(&w.program.def(owner)?.layer.props.get(index)?.value)
}
fn map_may_cover(value: &Value, leaf: Leaf) -> bool {
    let Value::Record(map) = value else {
        return !value.is_plain();
    };
    map.iter()
        .any(|(key, _)| crate::schema::covered_leaves(key).is_none_or(|covered| covered.contains(&leaf)))
}
fn animation_may_cover(w: &World, thing: ThingRef, leaf: Leaf) -> bool {
    let Some(def) = w.thing(thing).and_then(|t| w.program.def(t.def)) else {
        return false;
    };
    for field in [leaf!("motion.animation.from"), leaf!("motion.animation.to"), leaf!("motion.keyframes")] {
        for source in def.leaves.of(field) {
            let Some(value) = source_value(w, thing, source) else {
                return true;
            };
            if !value.is_plain() {
                return true;
            }
            if field == leaf!("motion.keyframes") {
                let Value::List(frames) = value else {
                    return true;
                };
                if frames.iter().any(|frame| match frame {
                    Value::Record(frame) => frame.get("values").is_none_or(|map| map_may_cover(map, leaf)),
                    _ => true,
                }) {
                    return true;
                }
            } else if map_may_cover(value, leaf) {
                return true;
            }
        }
    }
    false
}
fn transition_may_cover(w: &World, thing: ThingRef, leaf: Leaf) -> bool {
    let Some(def) = w.thing(thing).and_then(|t| w.program.def(t.def)) else {
        return false;
    };
    for source in def.leaves.of(leaf!("motion.transition.exit.to")) {
        if source_value(w, thing, source).is_none_or(|value| {
            !value.is_plain()
                || matches!(value,Value::Symbol(name)if &**name=="reverse")
                || map_may_cover(value, leaf)
        }) {
            return true;
        }
    }
    for source in def.leaves.of(leaf!("motion.transition.enter.from")) {
        if source_value(w, thing, source).is_none_or(|value| !value.is_plain() || map_may_cover(value, leaf))
        {
            return true;
        }
    }
    if def.leaves.of(leaf!("motion.transition.duration")).is_empty() {
        return false;
    }
    let properties = def.leaves.of(leaf!("motion.transition.properties"));
    if properties.is_empty() {
        return !crate::motion::progress::frame_leaf(leaf) && !def.leaves.of(leaf).is_empty();
    }
    for source in properties {
        let Some(value) = source_value(w, thing, source) else {
            return true;
        };
        if !value.is_plain() {
            return true;
        }
        match value {
            Value::Symbol(value) if &**value == "all" => {
                if !crate::motion::progress::frame_leaf(leaf) && !def.leaves.of(leaf).is_empty() {
                    return true;
                }
            }
            Value::List(paths) => {
                if paths.iter().any(|value| match value {
                    Value::Path(path) => {
                        crate::schema::covered_leaves(path).is_none_or(|covered| covered.contains(&leaf))
                    }
                    _ => true,
                }) {
                    return true;
                }
            }
            _ => return true,
        }
    }
    false
}
fn possible(w: &World, thing: ThingRef, leaf: Leaf) -> bool {
    w.canvas.is_none()
        && crate::motion::progress::eligible(leaf)
        && (animation_may_cover(w, thing, leaf) || transition_may_cover(w, thing, leaf))
}

pub(super) fn physical_leaf(leaf: Leaf) -> bool {
    crate::motion::progress::frame_leaf(leaf) || leaf.path().starts_with("geometry.transform.")
}

pub(crate) fn physical_in_motion(w: &World, thing: ThingRef) -> bool {
    w.thing(thing).is_some_and(|thing| {
        w.presentations.nodes.get(&thing.mount_seq).is_some_and(|nodes| {
            nodes.iter().any(|(leaf, record)| physical_leaf(*leaf) && record.gate_active)
        }) || w.presentations.transitions.physical_in_motion(thing.mount_seq)
    })
}

pub(crate) fn transform_in_motion(w: &World, thing: ThingRef) -> bool {
    w.thing(thing).is_some_and(|thing| {
        w.presentations.nodes.get(&thing.mount_seq).is_some_and(|nodes| {
            nodes
                .iter()
                .any(|(leaf, record)| leaf.path().starts_with("geometry.transform.") && record.gate_active)
        }) || w.presentations.transitions.transform_in_motion(thing.mount_seq)
    })
}

pub(crate) fn has_node(w: &World, thing: ThingRef, leaf: Leaf) -> bool {
    w.thing(thing).is_some_and(|t| w.presentations.node(t.mount_seq, leaf).is_some())
}
pub(crate) fn read(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> EvalResult<Value> {
    let mount =
        cx.w.thing(thing).ok_or_else(|| EvalError::new("R7011", "The thing is not mounted."))?.mount_seq;
    let node = match cx.w.presentations.node(mount, leaf) {
        Some(node) => node,
        None => {
            let node = cx.derived(g, NodeKind::PresentedLeaf { thing, leaf });
            cx.w.presentations.nodes.entry(mount).or_default().insert(
                leaf,
                Presented {
                    node,
                    track: None,
                    plan: Default::default(),
                    gate: None,
                    gate_mark: 0,
                    gate_active: false,
                    snapshot: None,
                },
            );
            node
        }
    };
    animation::register(cx, g, thing, leaf)?;
    cx.read(g, node)
}
pub(crate) fn enabled(w: &World, thing: ThingRef, leaf: Leaf) -> bool {
    !crate::motion::progress::frame_leaf(leaf) && possible(w, thing, leaf)
}
struct Reader<'a, 'w> {
    cx: &'a mut Cx<'w>,
    g: &'a mut G,
    thing: ThingRef,
}
impl crate::motion::progress::Read for Reader<'_, '_> {
    fn read(&mut self, leaf: Leaf) -> EvalResult<Value> {
        if leaf == leaf!("existence.visible") {
            props::effective(self.cx, self.g, self.thing, leaf)
        } else {
            props::leaf(self.cx, self.g, self.thing, leaf)
        }
    }
    fn convert(&mut self, leaf: Leaf, value: Value) -> EvalResult<Value> {
        let value = props::motion_value(self.cx, self.thing, leaf, value)?;
        if crate::motion::progress::frame_leaf(leaf) {
            frame::convert(self.cx, self.g, self.thing, leaf, value)
        } else {
            Ok(value)
        }
    }
    fn clock_position(&mut self) -> EvalResult<Option<f64>> {
        clock::position(self.cx, self.g, self.thing)
    }
    fn report(&mut self, code: &'static str, message: String) {
        let origin = self.cx.w.thing_origin(self.thing);
        self.cx.w.report(code, message, origin);
    }
}
pub(crate) fn prepare(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> EvalResult<Value> {
    let resolved = if crate::motion::progress::frame_leaf(leaf) {
        frame::resolved(cx, g, thing, leaf)?
    } else {
        props::leaf(cx, g, thing, leaf)?
    };
    let prepared = {
        let mut reader = Reader { cx, g, thing };
        crate::motion::progress::prepare(&mut reader, leaf, resolved)?
    };
    let plan = crate::motion::plan::Plan::prepare(&prepared, leaf);
    if let Some(mount) = cx.w.thing(thing).map(|t| t.mount_seq)
        && let Some(record) = cx.w.presentations.nodes.get_mut(&mount).and_then(|nodes| nodes.get_mut(&leaf))
    {
        record.plan = plan;
    }
    Ok(prepared)
}
pub(super) fn prepared(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> EvalResult<Value> {
    let mount =
        cx.w.thing(thing).ok_or_else(|| EvalError::new("R7011", "The thing is not mounted."))?.mount_seq;
    let track =
        cx.w.presentations
            .nodes
            .get(&mount)
            .and_then(|nodes| nodes.get(&leaf))
            .and_then(|record| record.track);
    let track = match track {
        Some(track) => track,
        None => {
            let track = cx.derived(g, NodeKind::MotionStops { thing, leaf });
            if let Some(record) =
                cx.w.presentations.nodes.get_mut(&mount).and_then(|nodes| nodes.get_mut(&leaf))
            {
                record.track = Some(track);
            }
            track
        }
    };
    cx.read(g, track)
}
pub(crate) fn compute(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> EvalResult<Value> {
    let resolved = if crate::motion::progress::frame_leaf(leaf) {
        frame::resolved(cx, g, thing, leaf)?
    } else {
        props::leaf(cx, g, thing, leaf)?
    };
    let base = transition::read(cx, g, thing, leaf, resolved.clone())?;
    if crate::motion::progress::frame_leaf(leaf) && frame::suppressed(cx, g, thing)? {
        if let Some(mount) = cx.w.thing(thing).map(|t| t.mount_seq)
            && let Some(record) =
                cx.w.presentations.nodes.get_mut(&mount).and_then(|nodes| nodes.get_mut(&leaf))
        {
            record.snapshot = None;
        }
        return Ok(base);
    }
    if !animation::potential(cx.w, thing) {
        return Ok(base);
    }
    let prepared = match prepared(cx, g, thing, leaf) {
        Ok(prepared) => prepared,
        Err(error) => {
            let origin = cx.w.thing_origin(thing);
            cx.w.report(error.code, error.message, origin);
            return Ok(base);
        }
    };
    let result = {
        let mut reader = Reader { cx, g, thing };
        crate::motion::progress::sample(&mut reader, leaf, &prepared)
    };
    match result {
        Ok(value) => {
            animation::capture(cx, g, thing, leaf, &prepared, value.is_some())?;
            Ok(value.unwrap_or(base))
        }
        Err(error) => {
            let origin = cx.w.thing_origin(thing);
            cx.w.report(error.code, error.message, origin);
            Ok(base)
        }
    }
}
pub(crate) fn forget(cx: &mut Cx<'_>, g: &mut G, mount: u64) {
    frame::forget(cx, g, mount);
    transition::forget(cx, g, mount);
    clock::forget(cx, g, mount);
    if let Some(nodes) = cx.w.presentations.nodes.remove(&mount) {
        for (_, record) in nodes {
            if let Some(gate) = record.gate {
                cx.remove_node(g, gate);
            }
            if let Some(track) = record.track {
                cx.remove_node(g, track);
            }
            cx.remove_node(g, record.node);
        }
    }
}
pub(crate) fn resolve(
    w: &World,
    g: &mut G,
    owner: Rc<()>,
    thing: ThingRef,
    leaves: &[Leaf],
) -> Option<ResolvedReads> {
    let t = w.thing(thing)?;
    let def = w.program.def(t.def)?;
    let copy = w.copy(t.copy)?;
    let fixed = w.fixed_leaves.get(t.def.0 as usize);
    let mut nodes = Vec::with_capacity(leaves.len());
    for &leaf in leaves {
        #[cfg(test)]
        super::READ_SLOT_CHECKS.with(|checks| checks.set(checks.get() + 1));
        // A fixed source can acquire real image bytes without its authored
        // value changing. Retain those ordinary availability dependencies.
        nodes.extend_from_slice(w.images.read_nodes(t.mount_seq, leaf));
        if leaf == leaf!("content.text.selection.enabled") {
            nodes.extend(
                [super::window_range::PATH, super::window_range::SIGNAL]
                    .iter()
                    .filter_map(|path| t.readouts.get(path))
                    .copied(),
            );
        }
        if leaf == leaf!("manipulation.selectable")
            && let Some(&node) = t.readouts.get("manipulation.selected")
        {
            nodes.push(node);
        }
        // Retain the same input scene_presented_leaf_read actually consumed.
        // Frame layout reads authored leaves even after paint creates a
        // resolved-frame presentation node for the same property.
        if enabled(w, thing, leaf)
            && let Some(node) = w.presentations.node(t.mount_seq, leaf)
        {
            nodes.push(node);
            continue;
        }
        let Some(slot) = def.leaves.slot(leaf) else {
            continue;
        };
        if fixed.and_then(|leaves| leaves.get(slot)).and_then(Option::as_ref).is_some_and(Option::is_some) {
            continue;
        }
        nodes.push(t.leaves.get(slot)?);
    }
    nodes.sort_unstable();
    nodes.dedup();
    let presence = t.leaves.presence().or(copy.mounted);
    for &id in nodes.iter().chain(&presence) {
        g.set_owner(id, thing.index);
    }
    Some(ResolvedReads { owner, thing, presence, nodes })
}

/// Final presentation comparisons surround all motion sources together, so
/// a transition hidden under an animation cannot dirty an unchanged output.
pub(crate) fn frame(cx: &mut Cx<'_>, g: &mut G, now: f64) -> bool {
    clock::set_frame_time(cx, now);
    let mounts: std::collections::BTreeSet<_> =
        cx.w.presentations
            .clocks
            .mounts()
            .chain(cx.w.presentations.transitions.mounts())
            .chain(cx.w.presentations.frames.mounts())
            .collect();
    let mut nodes = Vec::new();
    for mount in mounts {
        if let Some(presented) = cx.w.presentations.nodes.get(&mount) {
            nodes.extend(presented.values().map(|record| record.node));
        }
    }
    let old: Vec<_> = nodes.iter().map(|node| cx.read(g, *node).ok()).collect();
    frame::release(cx, g);
    transition::frame(cx, g, now);
    clock::frame(cx, g, now);
    let mut changed = false;
    for (node, old) in nodes.into_iter().zip(old) {
        changed |= cx.read(g, node).ok() != old;
    }
    changed
}
pub(crate) fn schedule(w: &World) -> (bool, Option<f64>) {
    let presentations = &w.presentations;
    let (clock, clock_due) = clock::schedule(presentations);
    let (transition, transition_due) = transition::schedule(&presentations.transitions);
    (
        clock || transition || frame::schedule(w),
        [clock_due, transition_due].into_iter().flatten().min_by(f64::total_cmp),
    )
}

impl Presentations {
    #[cfg(test)]
    pub(in crate::runtime) fn oracle_snapshot<'a>(
        &'a self,
        o: &super::oracle::Observer<'a>,
    ) -> super::oracle::OracleValue {
        use super::oracle::{boolean, optional, record, sequence, text, uint};
        record([
            (
                "frozen",
                sequence(self.nodes.iter().flat_map(|(&mount, nodes)| {
                    nodes.iter().filter(|(_, e)| e.gate_active || e.snapshot.is_some()).map(
                        move |(leaf, e)| {
                            record([
                                ("mount", uint(mount)),
                                ("leaf", text(leaf.path())),
                                ("gate_active", boolean(e.gate_active)),
                                ("snapshot", optional(e.snapshot.as_ref(), |s| s.oracle_snapshot(o))),
                            ])
                        },
                    )
                })),
            ),
            ("clocks", self.clocks.oracle_snapshot(o)),
            ("transitions", self.transitions.oracle_snapshot(o)),
            ("frames", self.frames.oracle_snapshot(o)),
            ("animation_reports", o.reported_things(self.animations.oracle_reports())),
        ])
    }
}
