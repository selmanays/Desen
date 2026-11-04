//! Sparse native live-region observations, taken after each committed task.
//! A region's reactive input reads the same property graph and A4 name owner
//! as the frame projection. It stores no second authored/source graph.
use super::scope::Cx;
use super::world::{G, NodeKind};
use crate::base::{
    bytes::Count,
    memory::{Allocation, Memory},
};
use crate::engine::semantics::names::{self, Source as _};
use crate::eval::{EvalError, EvalResult};
use crate::leaf;
use crate::reactive::NodeId;
use crate::schema::Leaf;
use crate::value::{ThingRef, Value};
use desen_frame::{Announcement, Politeness};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[cfg(test)]
thread_local! {
    static ACCOUNTED_REGIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Debug)]
struct Region {
    thing: ThingRef,
    node: Option<NodeId>,
    last: Option<Value>,
    // Current text is looked up in reading order when busy becomes false;
    // removed chunks are never announced.
    pending: BTreeSet<ThingRef>,
}
#[derive(Debug)]
pub(crate) struct Accessibility {
    regions: BTreeMap<u64, Region>,
    modals: BTreeMap<u64, ThingRef>,
    owners: BTreeMap<u64, ThingRef>,
    ownership: NodeId,
    registry: NodeId,
    modal: NodeId,
    revision: u64,
    dirty: BTreeSet<u64>,
    allocation: Allocation,
}
impl Accessibility {
    fn bytes(&self, count: Count) -> usize {
        use std::mem::size_of;
        let mut seen = crate::base::hash::WordSet::default();
        size_of::<Self>()
            + count.map(self.regions.len(), size_of::<u64>(), size_of::<Region>())
            + count.map(self.modals.len(), size_of::<u64>(), size_of::<ThingRef>())
            + count.map(self.owners.len(), size_of::<u64>(), size_of::<ThingRef>())
            + count.set(self.dirty.len(), size_of::<u64>())
            + self
                .regions
                .values()
                .map(|r| {
                    #[cfg(test)]
                    ACCOUNTED_REGIONS.with(|count| count.set(count.get() + 1));
                    count.set(r.pending.len(), size_of::<ThingRef>())
                        + r.last.as_ref().map_or(0, |value| value.bytes(&mut seen, count))
                })
                .sum::<usize>()
    }
    fn fit(&mut self) {
        self.allocation.resize_bounds(self.bytes(Count::Least), self.bytes(Count::Most));
    }
}
fn ensure(cx: &mut Cx<'_>, g: &mut G) {
    if cx.w.accessibility.is_some() {
        return;
    }
    let registry = g.cell(Value::Number(0.0));
    let modal = cx.derived(g, NodeKind::AccessibilityModal);
    let ownership = cx.derived(g, NodeKind::AccessibilityOwnership);
    let memory: Memory = cx.w.images.allocation_memory();
    cx.w.accessibility = Some(Box::new(Accessibility {
        regions: BTreeMap::new(),
        modals: BTreeMap::new(),
        owners: BTreeMap::new(),
        ownership,
        registry,
        modal,
        revision: 0,
        dirty: BTreeSet::new(),
        allocation: memory.own(0),
    }));
}
fn bump(cx: &mut Cx<'_>, g: &mut G) {
    let Some(owner) = cx.w.accessibility.as_mut() else { return };
    owner.revision = owner.revision.wrapping_add(1);
    g.write(owner.registry, Value::Number(owner.revision as f64));
    owner.fit();
}
fn potentially(cx: &mut Cx<'_>, thing: ThingRef, leaf: Leaf, accepts: impl Fn(Value) -> bool) -> bool {
    super::props::fixed_leaf(cx, thing, leaf).is_none_or(accepts)
}
pub(crate) fn prepare(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) {
    if cx.w.canvas.is_some() {
        return;
    }
    let Some(seq) = cx.w.thing(thing).map(|t| t.mount_seq) else { return };
    let role = potentially(
        cx,
        thing,
        leaf!("accessibility.role"),
        |v| matches!(v,Value::Symbol(role) if matches!(role.as_ref(),"alert"|"status"|"log")),
    );
    let live = potentially(
        cx,
        thing,
        leaf!("accessibility.live-region.politeness"),
        |v| matches!(v,Value::Symbol(p) if p.as_ref()!="off"),
    );
    let modal = super::navigation::is_overlay(cx.w, thing)
        || potentially(cx, thing, leaf!("accessibility.semantics.modal"), |v| v == Value::Boolean(true));
    let owns = potentially(
        cx,
        thing,
        leaf!("accessibility.relations.owns"),
        |v| matches!(v,Value::List(items)if !items.is_empty()),
    );
    if !role && !live && !modal && !owns {
        return;
    }
    ensure(cx, g);
    if modal && let Some(owner) = cx.w.accessibility.as_mut() {
        owner.modals.insert(seq, thing);
    }
    if owns && let Some(owner) = cx.w.accessibility.as_mut() {
        owner.owners.insert(seq, thing);
    }
    if role || live {
        let has =
            cx.w.accessibility.as_ref().and_then(|o| o.regions.get(&seq)).is_some_and(|r| r.node.is_some());
        if !has {
            let node = cx.derived(g, NodeKind::AccessibilityLive { thing });
            g.set_eager(node, true);
            let Some(owner) = cx.w.accessibility.as_mut() else { return };
            if let Some(region) = owner.regions.get_mut(&seq) {
                region.node = Some(node);
            } else {
                owner
                    .regions
                    .insert(seq, Region { thing, node: Some(node), last: None, pending: BTreeSet::new() });
            }
            owner.dirty.insert(seq);
        }
    }
    bump(cx, g);
}
pub(crate) fn strip(cx: &mut Cx<'_>, g: &mut G, seq: u64) {
    let Some(owner) = cx.w.accessibility.as_mut() else { return };
    let node = owner.regions.get_mut(&seq).and_then(|r| r.node.take());
    owner.modals.remove(&seq);
    owner.owners.remove(&seq);
    owner.dirty.remove(&seq);
    if let Some(node) = node {
        cx.remove_node(g, node);
    }
    // The last committed baseline stays until actual final retirement, so
    // normal transaction rollback/revive does not manufacture a mount.
    bump(cx, g);
}
pub(crate) fn finish(cx: &mut Cx<'_>, seq: u64) {
    if let Some(owner) = cx.w.accessibility.as_mut() {
        owner.regions.remove(&seq);
        owner.modals.remove(&seq);
        owner.owners.remove(&seq);
        owner.dirty.remove(&seq);
        owner.fit();
    }
}
pub(crate) fn changed(cx: &mut Cx<'_>, thing: ThingRef) -> bool {
    if let Some(seq) = cx.w.thing(thing).map(|t| t.mount_seq)
        && let Some(owner) = cx.w.accessibility.as_mut()
    {
        let before = owner.dirty.len();
        if owner.dirty.insert(seq) {
            // Other stale inputs can read the shared ledger before this
            // batch ends. Account the set now without walking every value.
            let after = owner.dirty.len();
            let entry = std::mem::size_of::<u64>();
            let (least, most) = owner.allocation.bounds();
            owner.allocation.resize_bounds(
                least + (Count::Least.set(after, entry) - Count::Least.set(before, entry)),
                most + (Count::Most.set(after, entry) - Count::Most.set(before, entry)),
            );
            return true;
        }
    }
    false
}
pub(crate) fn collected(cx: &mut Cx<'_>) {
    if let Some(owner) = cx.w.accessibility.as_mut() {
        owner.fit();
    }
}
fn effective(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> EvalResult<Value> {
    super::props::effective(cx, g, thing, leaf)
}
fn visible(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) -> EvalResult<bool> {
    if !cx.w.is_mounted(thing) || super::navigation::destination_covered(cx.w, thing) {
        return Ok(false);
    }
    Ok(effective(cx, g, thing, leaf!("existence.visible"))? == Value::Boolean(true)
        && effective(cx, g, thing, leaf!("accessibility.semantics.hidden"))? != Value::Boolean(true))
}
fn inside(cx: &Cx<'_>, thing: ThingRef, ancestor: ThingRef) -> bool {
    let mut at = Some(thing);
    while let Some(t) = at {
        if t == ancestor {
            return true;
        }
        at = cx.w.thing(t).and_then(|t| t.parent);
    }
    false
}
pub(crate) fn modal(cx: &mut Cx<'_>, g: &mut G) -> EvalResult<Value> {
    let Some(owner) = cx.w.accessibility.as_ref() else { return Ok(Value::None) };
    let signal = owner.registry;
    let candidates: Vec<_> = owner.modals.values().copied().collect();
    cx.read(g, signal)?;
    let structure = cx.w.structure;
    cx.read(g, structure)?;
    let mut winner = None;
    for thing in candidates {
        if visible(cx, g, thing)?
            && (super::navigation::is_overlay(cx.w, thing)
                || super::props::leaf(cx, g, thing, leaf!("accessibility.semantics.modal"))?
                    == Value::Boolean(true))
        {
            winner = Some(thing);
        }
    }
    Ok(winner.map_or(Value::None, Value::Thing))
}
struct Native<'c, 'a> {
    cx: &'c mut Cx<'a>,
    g: &'c mut G,
    modal: Option<ThingRef>,
    error: Option<EvalError>,
    ownership: Vec<(ThingRef, ThingRef)>,
}
impl Native<'_, '_> {
    fn get(&mut self, thing: ThingRef, leaf: Leaf) -> Value {
        match super::props::leaf(self.cx, self.g, thing, leaf) {
            Ok(v) => v,
            Err(e) => {
                self.error.get_or_insert(e);
                Value::None
            }
        }
    }
    fn text(&mut self, thing: ThingRef, leaf: Leaf) -> Option<Rc<str>> {
        match self.get(thing, leaf) {
            Value::Text(v) => Some(v),
            _ => None,
        }
    }
    fn shown(&mut self, thing: ThingRef) -> bool {
        if self.modal.is_some_and(|modal| !inside(self.cx, thing, modal)) {
            return false;
        }
        match visible(self.cx, self.g, thing) {
            Ok(v) => v,
            Err(e) => {
                self.error.get_or_insert(e);
                false
            }
        }
    }
    fn focusable(&mut self, thing: ThingRef) -> bool {
        let wanted = self.get(thing, leaf!("interaction.focus.focusable")) == Value::Boolean(true)
            || matches!(self.get(thing,leaf!("input.type")),Value::Symbol(t)if matches!(t.as_ref(),"line"|"multiline"))
                && self.get(thing, leaf!("input.editable")) != Value::Boolean(false);
        wanted
            && match effective(self.cx, self.g, thing, leaf!("existence.enabled")) {
                Ok(v) => v != Value::Boolean(false),
                Err(e) => {
                    self.error.get_or_insert(e);
                    false
                }
            }
    }
    fn noded(&mut self, thing: ThingRef) -> bool {
        let Some(node) = self.node(thing) else { return false };
        if node.role.is_none() {
            return false;
        }
        let focusable = self.focusable(thing);
        let mut parent = self.cx.w.thing(thing).and_then(|t| t.parent);
        while let Some(at) = parent {
            let Some(node) = self.node(at) else { return false };
            if node.merge {
                return false;
            }
            if !focusable && node.role.as_deref().is_some_and(|r| PRESENTATIONAL.contains(&r)) {
                return false;
            }
            parent = self.cx.w.thing(at).and_then(|t| t.parent);
        }
        true
    }
    fn semantic_children(&mut self, thing: ThingRef) -> Vec<ThingRef> {
        let mut children = self.children(thing);
        children.retain(|child| !self.ownership.iter().any(|(_, target)| target == child));
        children
            .extend(self.ownership.iter().filter(|(owner, _)| *owner == thing).map(|(_, target)| *target));
        // Same signed-zero/stable child ties as the frame projection.
        let mut ordered: Vec<_> = children
            .into_iter()
            .map(|thing| {
                let order = match self.get(thing, leaf!("accessibility.reading-order")) {
                    Value::Number(n) if n.is_finite() => n,
                    _ => 0.0,
                };
                (thing, order)
            })
            .collect();
        crate::engine::semantics::sort_reading(&mut ordered, |(_, order)| *order);
        ordered.into_iter().map(|(thing, _)| thing).collect()
    }
    fn role(&mut self, thing: ThingRef, text: &str, label: bool) -> Option<Rc<str>> {
        if let Value::Symbol(role) = self.get(thing, leaf!("accessibility.role")) {
            return Some(role);
        }
        if matches!(self.get(thing,leaf!("input.type")),Value::Symbol(t) if matches!(t.as_ref(),"line"|"multiline"))
        {
            return Some(Rc::from(if self.get(thing, leaf!("input.editable")) == Value::Boolean(false) {
                "static-text"
            } else if self.get(thing, leaf!("input.keyboard-type")) == Value::symbol("search") {
                "searchbox"
            } else {
                "textbox"
            }));
        }
        if !text.is_empty() {
            return Some(Rc::from("static-text"));
        }
        (label
            || self.get(thing, leaf!("interaction.focus.focusable")) == Value::Boolean(true)
            || self.get(thing, leaf!("accessibility.semantics.merge")) == Value::Boolean(true))
        .then(|| Rc::from("group"))
    }
}
impl names::Source for Native<'_, '_> {
    type Key = ThingRef;
    fn node(&mut self, thing: ThingRef) -> Option<names::Node<ThingRef>> {
        if !self.shown(thing) {
            return None;
        }
        let text = self.text(thing, leaf!("content.text.value")).unwrap_or_else(|| Rc::from(""));
        let label = self.text(thing, leaf!("accessibility.label"));
        let role = self.role(thing, &text, label.is_some());
        let input = matches!(self.get(thing,leaf!("input.type")),Value::Symbol(t)if matches!(t.as_ref(),"line"|"multiline"));
        let own = if input {
            if self.get(thing, leaf!("input.secure-entry")) == Value::Boolean(true) {
                None
            } else {
                self.text(thing, leaf!("input.value"))
            }
        } else {
            Some(text.clone())
        };
        let labelled_by = match self.get(thing, leaf!("accessibility.relations.labelled-by")) {
            Value::Thing(t) => Some(t),
            _ => None,
        };
        let described_by = match self.get(thing, leaf!("accessibility.relations.described-by")) {
            Value::Thing(t) => Some(t),
            _ => None,
        };
        Some(names::Node {
            role,
            label,
            own,
            text,
            placeholder: input.then(|| self.text(thing, leaf!("input.placeholder"))).flatten(),
            labelled_by,
            described_by,
            description: self.text(thing, leaf!("accessibility.description")),
            validation_error: input.then(|| self.text(thing, leaf!("input.validation.error"))).flatten(),
            merge: self.get(thing, leaf!("accessibility.semantics.merge")) == Value::Boolean(true),
        })
    }
    fn children(&mut self, thing: ThingRef) -> Vec<ThingRef> {
        let children = self.cx.w.child_things(thing);
        let mut ordered: Vec<_> = children
            .into_iter()
            .map(|thing| {
                let order = match self.get(thing, leaf!("accessibility.reading-order")) {
                    Value::Number(n) if n.is_finite() => n,
                    _ => 0.0,
                };
                (thing, order)
            })
            .collect();
        crate::engine::semantics::sort_reading(&mut ordered, |(_, order)| *order);
        ordered.into_iter().map(|(thing, _)| thing).collect()
    }
}
const PRESENTATIONAL: &[&str] = &[
    "button",
    "checkbox",
    "radio",
    "switch",
    "tab",
    "option",
    "menuitem",
    "menuitemcheckbox",
    "menuitemradio",
    "img",
    "progressbar",
    "meter",
    "slider",
    "separator",
    "scrollbar",
];
pub(crate) fn ownership(cx: &mut Cx<'_>, g: &mut G) -> EvalResult<Value> {
    let Some(owner) = cx.w.accessibility.as_ref() else { return Ok(Value::list(Vec::new())) };
    let signal = owner.registry;
    let modal = owner.modal;
    let candidates: Vec<_> = owner.owners.values().copied().collect();
    cx.read(g, signal)?;
    let structure = cx.w.structure;
    cx.read(g, structure)?;
    let modal = match cx.read(g, modal)? {
        Value::Thing(t) => Some(t),
        _ => None,
    };
    let mut source = Native { cx, g, modal, error: None, ownership: Vec::new() };
    let mut parents: BTreeMap<ThingRef, ThingRef> = BTreeMap::new();
    let mut pairs = Vec::new();
    for owner in candidates {
        if !source.noded(owner) {
            continue;
        }
        let Value::List(targets) = source.get(owner, leaf!("accessibility.relations.owns")) else { continue };
        for target in targets.iter() {
            let Value::Thing(target) = target else { continue };
            if *target == owner || parents.contains_key(target) || !source.noded(*target) {
                continue;
            }
            let mut parent = Some(owner);
            let mut cycle = false;
            let mut seen = BTreeSet::new();
            while let Some(at) = parent {
                if at == *target || !seen.insert(at) {
                    cycle = true;
                    break;
                }
                parent = parents.get(&at).copied().or_else(|| source.cx.w.thing(at).and_then(|t| t.parent));
            }
            if !cycle {
                parents.insert(*target, owner);
                pairs.push(Value::list(vec![Value::Thing(owner), Value::Thing(*target)]));
            }
        }
    }
    if let Some(error) = source.error {
        return Err(error);
    }
    Ok(Value::list(pairs))
}

pub(crate) fn input(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) -> EvalResult<Value> {
    let Some(owner) = cx.w.accessibility.as_ref() else { return Ok(Value::None) };
    let modal = owner.modal;
    let ownership = owner.ownership;
    let structure = cx.w.structure;
    cx.read(g, structure)?;
    let modal = match cx.read(g, modal)? {
        Value::Thing(t) => Some(t),
        _ => None,
    };
    let ownership = match cx.read(g, ownership)? {
        Value::List(pairs) => pairs
            .iter()
            .filter_map(|p| {
                let Value::List(p) = p else { return None };
                match (p.first(), p.get(1)) {
                    (Some(Value::Thing(owner)), Some(Value::Thing(target))) => Some((*owner, *target)),
                    _ => None,
                }
            })
            .collect(),
        _ => Vec::new(),
    };
    let mut source = Native { cx, g, modal, error: None, ownership };
    let Some(root) = source.node(thing) else { return source.error.map_or(Ok(Value::None), Err) };
    let role = root.role.as_deref().unwrap_or("");
    let politeness = match source.get(thing, leaf!("accessibility.live-region.politeness")) {
        Value::Symbol(p) => p,
        _ => Rc::from(match role {
            "alert" => "assertive",
            "status" | "log" => "polite",
            _ => "off",
        }),
    };
    let atomic = source.get(thing, leaf!("accessibility.live-region.atomic"));
    let busy = source.get(thing, leaf!("accessibility.state.busy"));
    let mut chunks = Vec::new();
    let mut stack = vec![(thing, false, false)];
    let mut seen = BTreeSet::new();
    while let Some((thing, presentational, merged)) = stack.pop() {
        if !seen.insert(thing) {
            continue;
        }
        let Some(node) = source.node(thing) else { continue };
        let focusable = source.focusable(thing);
        let noded = node.role.is_some() && !merged && (!presentational || focusable);
        if noded {
            let name = names::Resolver::new(&mut source).name(thing).text;
            if !name.trim().is_empty() {
                chunks.push(Value::list(vec![Value::Thing(thing), Value::Text(name)]));
            }
        }
        let under =
            presentational || noded && node.role.as_deref().is_some_and(|r| PRESENTATIONAL.contains(&r));
        let merged = merged || node.merge;
        stack.extend(source.semantic_children(thing).into_iter().rev().map(|child| (child, under, merged)));
    }
    if let Some(error) = source.error {
        return Err(error);
    }
    Ok(Value::record(
        [
            ("politeness".into(), Value::Symbol(politeness)),
            ("atomic".into(), atomic),
            ("busy".into(), busy),
            ("chunks".into(), Value::list(chunks)),
        ]
        .into_iter()
        .collect(),
    ))
}
fn chunks(value: &Value) -> Vec<(ThingRef, Rc<str>)> {
    let Value::Record(record) = value else { return Vec::new() };
    let Some(Value::List(items)) = record.get("chunks") else { return Vec::new() };
    items
        .iter()
        .filter_map(|item| {
            let Value::List(pair) = item else { return None };
            match (pair.first(), pair.get(1)) {
                (Some(Value::Thing(thing)), Some(Value::Text(text))) => Some((*thing, text.clone())),
                _ => None,
            }
        })
        .collect()
}
fn field<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    if let Value::Record(r) = value { r.get(key) } else { None }
}
/// This point observes each settled task, not just the last value at Tick.
pub(crate) fn completed(cx: &mut Cx<'_>, g: &mut G) -> Vec<Announcement> {
    let Some(owner) = cx.w.accessibility.as_mut() else { return Vec::new() };
    let dirty = std::mem::take(&mut owner.dirty);
    let mut notices = Vec::new();
    for seq in dirty {
        let Some((thing, node)) =
            cx.w.accessibility
                .as_ref()
                .and_then(|o| o.regions.get(&seq))
                .and_then(|r| r.node.map(|n| (r.thing, n)))
        else {
            continue;
        };
        if !cx.w.is_mounted(thing) {
            continue;
        }
        let Ok(current) = cx.read(g, node) else { continue };
        let Some(owner) = cx.w.accessibility.as_mut() else { continue };
        let Some(region) = owner.regions.get_mut(&seq) else { continue };
        let Some(previous) = region.last.replace(current.clone()) else { continue };
        if current.is_none() {
            region.pending.clear();
            continue;
        }
        if previous.is_none() {
            region.pending.clear();
            continue;
        }
        let before: BTreeMap<_, _> = chunks(&previous).into_iter().collect();
        let current_chunks = chunks(&current);
        for (thing, text) in &current_chunks {
            if before.get(thing) != Some(text) {
                region.pending.insert(*thing);
            }
        }
        region.pending.retain(|thing| current_chunks.iter().any(|(at, _)| at == thing));
        let politeness = match field(&current, "politeness") {
            Some(Value::Symbol(p)) if p.as_ref() == "polite" => Politeness::Polite,
            Some(Value::Symbol(p)) if p.as_ref() == "assertive" => Politeness::Assertive,
            _ => Politeness::Off,
        };
        if politeness == Politeness::Off {
            region.pending.clear();
            continue;
        }
        if field(&current, "busy") == Some(&Value::Boolean(true)) {
            continue;
        }
        if !region.pending.is_empty() {
            let atomic = field(&current, "atomic") == Some(&Value::Boolean(true));
            let mut text = String::new();
            for (thing, part) in current_chunks {
                if atomic || region.pending.contains(&thing) {
                    if !text.is_empty() {
                        text.push(' ')
                    }
                    text.push_str(&part);
                }
            }
            if !text.is_empty() {
                notices.push(Announcement { text, politeness });
            }
        }
        region.pending.clear();
    }
    if let Some(owner) = cx.w.accessibility.as_mut() {
        owner.fit();
    }
    notices
}

impl Accessibility {
    #[cfg(test)]
    pub(in crate::runtime) fn oracle_snapshot<'a>(
        &'a self,
        o: &super::oracle::Observer<'a>,
    ) -> super::oracle::OracleValue {
        use super::oracle::{optional, record, sequence, uint};
        record([
            (
                "regions",
                sequence(self.regions.iter().map(|(&mount, r)| {
                    record([
                        ("mount", uint(mount)),
                        ("thing", o.thing_semantic(r.thing)),
                        ("last", optional(r.last.as_ref(), |v| o.value(v))),
                        ("pending", super::oracle::sorted(r.pending.iter().map(|&t| o.thing_semantic(t)))),
                    ])
                })),
            ),
            (
                "modals",
                sequence(
                    self.modals
                        .iter()
                        .map(|(&mount, &t)| record([("mount", uint(mount)), ("thing", o.thing_semantic(t))])),
                ),
            ),
            (
                "owners",
                sequence(
                    self.owners
                        .iter()
                        .map(|(&mount, &t)| record([("mount", uint(mount)), ("thing", o.thing_semantic(t))])),
                ),
            ),
            ("dirty", sequence(self.dirty.iter().map(|&v| uint(v)))),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::Runtime;
    use crate::runtime::tests::{Harness, package};

    #[test]
    fn dirty_live_regions_account_once_per_batch_and_preserve_announcements() {
        for count in [32, 128, 512] {
            let items = (0..count).map(|i| i.to_string()).collect::<Vec<_>>().join(", ");
            let source = format!(
                r#"thing app
  state.local: {{ $word = "Initial" }}
  interaction.pointer.click: set $word = "Changed"

  thing notice
    structure.each: [{items}] as $item
    accessibility.role: status
    accessibility.label: "{{$word}} {{$item}}"
"#
            );
            let package = package("app", &[("screens/app.dsn", &source)]);
            let mut h = Harness::launch(&package);
            assert!(h.diagnostics().is_empty());
            assert_eq!(h.rt.w.accessibility.as_ref().unwrap().regions.len(), count);
            ACCOUNTED_REGIONS.with(|visits| visits.set(0));
            let app = h.find("screens/app.dsn#app");
            let (_, result) = h.click(app);
            let visits = ACCOUNTED_REGIONS.with(|visits| visits.replace(0));
            assert!(
                visits <= 4 * count,
                "one changed batch must account live values linearly: {visits} region visits for {count} regions"
            );
            assert!(h.diagnostics().is_empty());
            assert_eq!(
                result.announcements.iter().map(|notice| notice.text.clone()).collect::<Vec<_>>(),
                (0..count).map(|i| format!("Changed {i}")).collect::<Vec<_>>()
            );
            assert!(result.announcements.iter().all(|notice| notice.politeness == Politeness::Polite));
            let owner = h.rt.w.accessibility.as_ref().unwrap();
            assert_eq!(owner.allocation.bounds(), (owner.bytes(Count::Least), owner.bytes(Count::Most)));

            // Interleaved readers must see the real dirty-set allocation after
            // every marker, including an already-dirty region.
            let things = owner.regions.values().map(|region| region.thing).collect::<Vec<_>>();
            for thing in things {
                let mut cx = Runtime::cx(&mut h.rt.w, &mut *h.host);
                changed(&mut cx, thing);
                changed(&mut cx, thing);
                let owner = cx.w.accessibility.as_ref().unwrap();
                assert_eq!(owner.allocation.bounds(), (owner.bytes(Count::Least), owner.bytes(Count::Most)));
            }
            let (_, unchanged) = h.click(app);
            assert!(unchanged.announcements.is_empty());
            assert!(h.diagnostics().is_empty());
            let owner = h.rt.w.accessibility.as_ref().unwrap();
            assert_eq!(owner.allocation.bounds(), (owner.bytes(Count::Least), owner.bytes(Count::Most)));
        }
    }
}
