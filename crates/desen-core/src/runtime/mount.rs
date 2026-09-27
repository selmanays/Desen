//! Mount, unmount and maintenance (spec 07 §8–§9).
//!
//! Every child definition of a mounted thing is a slot; a slot holds one
//! copy, or one copy per `structure.each` item. A copy exists before its
//! thing: it owns the item and index cells, the instance's parameter nodes
//! and the eager `existence.mounted` node, which are evaluated before the
//! thing exists (07 §8.2). Mounting a copy creates a new thing with a new
//! identity; unmounting drops it and its state.

use std::collections::BTreeSet;
use std::rc::Rc;

use super::dispatch;
use super::evaluate;
use super::persist;
use super::props::{self, eval_at};
use super::scope::{Cx, EVALUATION_STEPS};
use super::world::{
    Budget, Copy, CopyId, DeclNodes, G, LayerKind, NodeKind, Origin, Persisted, Site, Slot, SlotId, ThingRec,
};
use crate::compile::{DefId, HandlerKind};
use crate::value::{ThingRef, Value};

/// RECURSION_DEPTH (07 §16).
pub(crate) const RECURSION_DEPTH: usize = 64;

/// Escapes a copy key's text for an identity (08 §6.1 item 3).
fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '%' => out.push_str("%25"),
            '/' => out.push_str("%2F"),
            '#' => out.push_str("%23"),
            '@' => out.push_str("%40"),
            ':' => out.push_str("%3A"),
            '[' => out.push_str("%5B"),
            ']' => out.push_str("%5D"),
            c => out.push(c),
        }
    }
    out
}

/// The canonical one-line literal text of a copy key.
pub(crate) fn key_text(key: &Value) -> String {
    crate::syntax::format_value("key", key, true).unwrap_or_default()
}

fn bump_structure(cx: &mut Cx<'_>, g: &mut G) {
    let structure = cx.w.structure;
    let next = match cx.read(g, structure) {
        Ok(Value::Number(n)) => n + 1.0,
        _ => 1.0,
    };
    g.write(structure, Value::Number(next));
}

/// Creates a slot for `def` under `parent` and fills it: each copy's
/// parameters and `existence.mounted` are evaluated and the mounted copies
/// are mounted.
pub(crate) fn add_slot(
    cx: &mut Cx<'_>,
    g: &mut G,
    parent: Option<ThingRef>,
    lexical: Option<(ThingRef, LayerKind)>,
    def: DefId,
) -> SlotId {
    let slot = cx.w.add_slot(Slot { def, parent, lexical, source: None, copies: Vec::new(), dirty: false });
    let repeat = cx.w.program.def(def).is_some_and(|d| d.repeat.is_some());
    if repeat {
        let source = cx.derived(g, NodeKind::Source { slot });
        g.set_eager(source, true);
        if let Some(s) = cx.w.slot_mut(slot) {
            s.source = Some(source);
        }
    }
    if let Some(p) = parent.and_then(|p| cx.w.thing_mut(p)) {
        p.children.push(slot);
    }
    if let Some((l, _)) = lexical
        && let Some(t) = cx.w.thing_mut(l)
    {
        t.lexical.push(slot);
    }
    let entries = if repeat { source_entries(cx, g, slot, true) } else { vec![(Value::None, None, None)] };
    for (key, item, index) in entries {
        let copy = add_copy(cx, g, slot, key, item, index);
        if let Some(s) = cx.w.slot_mut(slot) {
            s.copies.push(copy);
        }
        if copy_mounted(cx, g, copy) == Some(true) {
            mount(cx, g, copy);
        }
    }
    slot
}

/// The `[key, item, index]` entries of a slot's source, first key wins
/// (R7003). A failed source gives no entries on first evaluation (07 §8.2).
fn source_entries(
    cx: &mut Cx<'_>,
    g: &mut G,
    slot: SlotId,
    report: bool,
) -> Vec<(Value, Option<Value>, Option<Value>)> {
    let Some(source) = cx.w.slot(slot).and_then(|s| s.source) else { return Vec::new() };
    let identity = slot_origin(cx, slot);
    let triples = match cx.read(g, source) {
        Ok(Value::List(items)) => items,
        Ok(_) => return Vec::new(),
        Err(error) => {
            cx.w.report(error.code, format!("`structure.each`: {}", error.message), Some(identity));
            return Vec::new();
        }
    };
    let mut out: Vec<(Value, Option<Value>, Option<Value>)> = Vec::with_capacity(triples.len());
    for triple in triples.iter() {
        let Value::List(parts) = triple else { continue };
        let [key, item, index] = &parts[..] else { continue };
        if out.iter().any(|(k, _, _)| k == key) {
            if report {
                cx.w.report(
                    "R7003",
                    format!("The `each` key {} appears twice; later items are not mounted.", key_text(key)),
                    Some(identity.clone()),
                );
            }
            continue;
        }
        out.push((key.clone(), Some(item.clone()), Some(index.clone())));
    }
    out
}

/// Where diagnostics about a slot point: its parent's identity continued by
/// the slot's definition.
fn slot_origin(cx: &Cx<'_>, slot: SlotId) -> Origin {
    match cx.w.slot(slot) {
        Some(s) => Origin {
            identity: Rc::from(slot_step(cx, s, s.def).as_str()),
            file: cx.w.program.file_path(s.def),
        },
        None => Origin { identity: Rc::from(""), file: Rc::from("") },
    }
}

fn add_copy(
    cx: &mut Cx<'_>,
    g: &mut G,
    slot: SlotId,
    key: Value,
    item: Option<Value>,
    index: Option<Value>,
) -> CopyId {
    let program = cx.w.program.clone();
    let def = cx.w.slot(slot).map(|s| s.def);
    let d = def.and_then(|d| program.def(d));
    let has_index = d.and_then(|d| d.repeat.as_ref()).is_some_and(|r| r.index.is_some());
    let item = item.map(|v| g.cell(v));
    let index = if has_index { index.map(|v| g.cell(v)) } else { None };
    // The node's kind names the copy, so it is registered once the copy
    // has its id.
    let mounted = g.derived();
    let copy = cx.w.add_copy(Copy {
        slot,
        key,
        item,
        index,
        params: Vec::new(),
        mounted,
        applied: false,
        thing: None,
        dirty: false,
    });
    cx.w.nodes.insert(mounted, NodeKind::Mounted { copy });
    g.set_eager(mounted, true);
    let is_root = cx.w.slot(slot).is_some_and(|s| s.parent.is_none());
    let declared = match d {
        Some(d) => match d.instance_of.and_then(|t| program.def(t)) {
            Some(t) => t.layer.params.as_slice(),
            None if is_root => d.layer.params.as_slice(),
            None => &[],
        },
        None => &[],
    };
    let mut params = Vec::with_capacity(declared.len());
    for (index, param) in declared.iter().enumerate() {
        let argued = d.is_some_and(|d| d.arguments.iter().any(|(name, _)| *name == param.name));
        let node = if param.bind && !argued {
            // A `bind` parameter without an argument is the instance's own
            // cell, starting at its default (03 §4.3 item 7).
            let start = match &param.default {
                Some(Value::Expr(_)) | None => Value::None,
                Some(plain) => plain.clone(),
            };
            g.cell(start)
        } else {
            cx.derived(g, NodeKind::Param { copy, index })
        };
        params.push(node);
    }
    if let Some(c) = cx.w.copy_mut(copy) {
        c.params = params;
    }
    copy
}

/// The copy's `existence.mounted`; `None` when it cannot be evaluated (the
/// structure then stays as it is, 07 §8.2 item 5).
fn copy_mounted(cx: &mut Cx<'_>, g: &mut G, copy: CopyId) -> Option<bool> {
    let node = cx.w.copy(copy)?.mounted;
    match cx.read(g, node) {
        Ok(Value::Boolean(b)) => Some(b),
        Ok(_) => Some(true),
        Err(error) => {
            let identity = cx.w.copy(copy).map(|c| c.slot).map(|s| slot_origin(cx, s));
            cx.w.report(error.code, format!("`existence.mounted`: {}", error.message), identity);
            None
        }
    }
}

/// Counts the instances of `template` on the ancestor chain.
fn recursion_depth(cx: &Cx<'_>, parent: Option<ThingRef>, template: DefId) -> usize {
    let mut count = 0;
    let mut at = parent;
    while let Some(r) = at {
        let Some(t) = cx.w.thing(r) else { break };
        if t.template == Some(template) {
            count += 1;
        }
        at = t.parent;
    }
    count
}

/// A slot's runtime identity without a copy key (08 §6.2): the lexical
/// parent's identity, `/.` into a template or `/` otherwise, and the name.
fn slot_step(cx: &Cx<'_>, slot: &Slot, def: DefId) -> String {
    let program = &cx.w.program;
    let Some(d) = program.def(def) else { return String::new() };
    match slot.lexical.and_then(|(p, l)| cx.w.thing(p).map(|t| (t.identity.clone(), l))) {
        Some((parent, LayerKind::Template)) => format!("{parent}/.{}", d.name),
        Some((parent, LayerKind::Own)) => format!("{parent}/{}", d.name),
        None => program.identity(def),
    }
}

fn identity_of(cx: &Cx<'_>, slot: &Slot, key: &Value, def: DefId) -> Rc<str> {
    let mut text = slot_step(cx, slot, def);
    if cx.w.program.def(def).is_some_and(|d| d.repeat.is_some()) {
        text.push('[');
        text.push_str(&escape(&key_text(key)));
        text.push(']');
    }
    Rc::from(text.as_str())
}

/// Recomputes the runtime identities of a thing and its subtree after its
/// copy key was renamed.
fn refresh_identity(cx: &mut Cx<'_>, r: ThingRef) {
    let mut stack = vec![r];
    while let Some(at) = stack.pop() {
        let Some(t) = cx.w.thing(at) else { continue };
        let (copy, def) = (t.copy, t.def);
        let Some(c) = cx.w.copy(copy) else { continue };
        let Some(slot) = cx.w.slot(c.slot) else { continue };
        let identity = identity_of(cx, slot, &c.key, def);
        if let Some(t) = cx.w.thing_mut(at) {
            t.identity = identity;
        }
        // Descendants come after their ancestors, so every lexical parent
        // (fill things included) is renamed before its children.
        stack.extend(cx.w.child_things(at));
    }
}

/// Mounts a copy's thing (07 §8.3). `None` when it cannot mount.
pub(crate) fn mount(cx: &mut Cx<'_>, g: &mut G, copy: CopyId) -> Option<ThingRef> {
    let program = cx.w.program.clone();
    let c = cx.w.copy(copy)?.clone();
    let slot = cx.w.slot(c.slot)?.clone();
    let def = program.def(slot.def)?;
    let template = def.instance_of;
    let identity = identity_of(cx, &slot, &c.key, slot.def);
    if let Some(t) = template
        && recursion_depth(cx, slot.parent, t) + 1 > RECURSION_DEPTH
    {
        cx.w.report(
            "R7204",
            format!("`{}` would nest more than {RECURSION_DEPTH} instances of its template.", def.name),
            Some(Origin { identity, file: program.file_path(slot.def) }),
        );
        return None;
    }
    cx.w.mount_seq += 1;
    let rec = ThingRec {
        def: slot.def,
        template,
        copy,
        parent: slot.parent,
        children: Vec::new(),
        lexical: Vec::new(),
        own: DeclNodes::default(),
        template_decls: DeclNodes::default(),
        leaves: Default::default(),
        effective: Default::default(),
        lines: Default::default(),
        spreads: Default::default(),
        readouts: Default::default(),
        binds: Default::default(),
        visibility: None,
        watchers: Vec::new(),
        mount_seq: cx.w.mount_seq,
        identity,
        leaving: false,
        listeners_detached: false,
    };
    let r = cx.w.add_thing(rec);
    if slot.parent.is_none() {
        cx.w.root = Some(r);
        cx.w.root_slot = Some(c.slot);
    }
    if let Some(copy) = cx.w.copy_mut(copy) {
        copy.thing = Some(r);
        copy.applied = true;
    }
    bump_structure(cx, g);

    let layers: Vec<(LayerKind, DefId)> =
        template.map(|t| (LayerKind::Template, t)).into_iter().chain([(LayerKind::Own, slot.def)]).collect();
    for (layer, layer_def) in &layers {
        let params = match layer {
            LayerKind::Template => c.params.clone(),
            LayerKind::Own if template.is_none() && slot.parent.is_none() => c.params.clone(),
            LayerKind::Own => Vec::new(),
        };
        let derived_count = program.def(*layer_def).map_or(0, |d| d.layer.derived.len());
        let derived: Vec<_> = (0..derived_count)
            .map(|index| cx.derived(g, NodeKind::Derived { thing: r, layer: *layer, index }))
            .collect();
        if let Some(t) = cx.w.thing_mut(r) {
            let nodes = match layer {
                LayerKind::Template => &mut t.template_decls,
                LayerKind::Own => &mut t.own,
            };
            nodes.params = params;
            nodes.derived = derived;
        }
        if !init_locals(cx, g, r, *layer, *layer_def) {
            discard(cx, g, r);
            return None;
        }
    }
    for (layer, layer_def) in &layers {
        let Some(d) = program.def(*layer_def) else { continue };
        for (line, handler) in d.layer.handlers.iter().enumerate() {
            if let HandlerKind::When { changes, .. } = handler.kind {
                super::watch::add(cx, g, r, *layer, line, changes);
            }
        }
    }
    dispatch::lifecycle(cx, g, r, "lifecycle.create");

    // Children: a template's children for an instance; the fill things
    // instead of a placeholder's own children when the instance has any.
    let (children, lexical) = match template.and_then(|t| program.def(t)) {
        Some(t) => (t.children.clone(), (r, LayerKind::Template)),
        None => (def.children.clone(), (r, LayerKind::Own)),
    };
    let (children, lexical) = match def.placeholder.as_ref().and_then(|name| fills(cx, r, name)) {
        Some((instance, fills)) if !fills.is_empty() => (fills, (instance, LayerKind::Own)),
        _ => (children, lexical),
    };
    for child in children {
        add_slot(cx, g, Some(r), Some(lexical), child);
    }
    dispatch::lifecycle(cx, g, r, "lifecycle.mount");
    Some(r)
}

/// The fill things for a placeholder named `name` inside the template
/// instance that encloses `placeholder` (03 §7).
fn fills(cx: &Cx<'_>, placeholder: ThingRef, name: &str) -> Option<(ThingRef, Vec<DefId>)> {
    let program = &cx.w.program;
    let file = program.def(cx.w.thing(placeholder)?.def)?.file;
    let root = program.file(file)?.root;
    let mut at = cx.w.thing(placeholder)?.parent;
    while let Some(r) = at {
        let t = cx.w.thing(r)?;
        if t.template == Some(root) {
            let fills = program
                .def(t.def)?
                .children
                .iter()
                .copied()
                .filter(|c| program.def(*c).is_some_and(|d| d.fill.as_deref().unwrap_or("default") == name))
                .collect();
            return Some((r, fills));
        }
        at = t.parent;
    }
    None
}

/// Starts a layer's `state.local` cells in entry order (07 §8.3 item 3).
/// False when a default failed without a zero value (R7013).
fn init_locals(cx: &mut Cx<'_>, g: &mut G, r: ThingRef, layer: LayerKind, layer_def: DefId) -> bool {
    let program = cx.w.program.clone();
    let Some(d) = program.def(layer_def) else { return true };
    let site = Site::Thing(r, layer);
    let identity = cx.w.site_origin(site);
    for local in &d.layer.locals {
        let mut value = None;
        let mut address = None;
        if let Some(key) = &local.persist {
            let chain = key_chain(cx, r);
            let at = persist::address(&program.owner, &program.name, key, &chain);
            address = Some(at);
            if let Some(blob) = cx.w.store.get(&at) {
                let decoded = persist::decode(blob).filter(|v| evaluate::fits(v, &local.ty, &program.types));
                match decoded.map(|v| evaluate::convert(v, &local.ty, &program.types)) {
                    Some(Ok(v)) => value = Some(v),
                    _ => cx.w.report(
                        "R7009",
                        format!("The stored `${}` did not fit its type; its default was used.", local.name),
                        Some(identity.clone()),
                    ),
                }
            }
        }
        let value = match value {
            Some(v) => v,
            None => match &local.default {
                None => Value::None,
                Some(default) => {
                    // A default has its own evaluation budget (07 §4.4).
                    cx.w.budgets.push(Budget::Evaluation(EVALUATION_STEPS));
                    let result = eval_at(cx, g, site, default)
                        .and_then(|v| evaluate::convert(v, &local.ty, &program.types));
                    cx.w.budgets.pop();
                    match result {
                        Ok(v) => v,
                        Err(error) => {
                            cx.w.report(
                                error.code,
                                format!("The default of `${}` failed: {}", local.name, error.message),
                                Some(identity.clone()),
                            );
                            match props::zero_of(cx, &local.ty) {
                                Some(zero) => zero,
                                None => {
                                    cx.w.report(
                                        "R7013",
                                        format!(
                                            "`${}` has no zero value; the thing was not mounted.",
                                            local.name
                                        ),
                                        Some(identity.clone()),
                                    );
                                    return false;
                                }
                            }
                        }
                    }
                }
            },
        };
        let cell = g.cell(value.clone());
        if let Some(t) = cx.w.thing_mut(r) {
            match layer {
                LayerKind::Template => t.template_decls.locals.push(cell),
                LayerKind::Own => t.own.locals.push(cell),
            }
        }
        if let Some(address) = address {
            cx.w.persisted.push(Persisted { thing: r, cell, address, stored: value });
        }
    }
    true
}

/// The canonical literal texts of the `each` keys of the copies around a
/// thing, outermost first, its own included (04 §3.2 item 2).
fn key_chain(cx: &Cx<'_>, r: ThingRef) -> Vec<String> {
    let mut chain = Vec::new();
    let mut at = Some(r);
    while let Some(current) = at {
        let Some(t) = cx.w.thing(current) else { break };
        if let Some(copy) = cx.w.copy(t.copy)
            && cx.w.slot(copy.slot).is_some_and(|s| s.source.is_some())
        {
            chain.push(key_text(&copy.key));
        }
        at = t.parent;
    }
    chain.reverse();
    chain
}

/// Drops a thing that could not finish mounting.
fn discard(cx: &mut Cx<'_>, g: &mut G, r: ThingRef) {
    remove_nodes(cx, g, r);
    if let Some(copy) = cx.w.thing(r).map(|t| t.copy)
        && let Some(c) = cx.w.copy_mut(copy)
    {
        c.thing = None;
        c.applied = false;
    }
    if cx.w.root == Some(r) {
        cx.w.root = None;
    }
    cx.w.remove_thing(r);
    bump_structure(cx, g);
}

/// Removes every node a thing owns (not its copy's).
fn remove_nodes(cx: &mut Cx<'_>, g: &mut G, r: ThingRef) {
    let Some(t) = cx.w.thing(r) else { return };
    let mut nodes: Vec<_> = Vec::new();
    nodes.extend(t.own.locals.iter().copied());
    nodes.extend(t.own.derived.iter().copied());
    nodes.extend(t.template_decls.locals.iter().copied());
    nodes.extend(t.template_decls.derived.iter().copied());
    // A screen root's own parameters belong to its copy.
    nodes.extend(t.leaves.values().copied());
    nodes.extend(t.effective.values().copied());
    nodes.extend(t.lines.values().copied());
    nodes.extend(t.spreads.values().copied());
    nodes.extend(t.readouts.values().copied());
    nodes.extend(t.binds.values().copied());
    nodes.extend(t.visibility);
    let watchers = t.watchers.clone();
    for id in nodes {
        cx.remove_node(g, id);
    }
    for watcher in watchers {
        super::watch::remove(cx, g, watcher);
    }
    cx.w.persisted.retain(|p| p.thing != r);
}

/// Unmounts a thing and its subtree in post-order (07 §8.4).
pub(crate) fn unmount(cx: &mut Cx<'_>, g: &mut G, r: ThingRef) {
    let Some(children) = cx.w.thing(r).map(|t| t.children.clone()) else { return };
    if let Some(t) = cx.w.thing_mut(r) {
        t.leaving = true;
    }
    for slot in &children {
        let copies = cx.w.slot(*slot).map(|s| s.copies.clone()).unwrap_or_default();
        for copy in copies {
            if let Some(child) = cx.w.copy(copy).and_then(|c| c.thing) {
                unmount(cx, g, child);
            }
        }
    }
    // Watchers and listeners detach before `lifecycle.destroy` runs.
    let watchers = cx.w.thing(r).map(|t| t.watchers.clone()).unwrap_or_default();
    for watcher in watchers {
        super::watch::remove(cx, g, watcher);
    }
    if let Some(t) = cx.w.thing_mut(r) {
        t.watchers.clear();
        t.listeners_detached = true;
    }
    dispatch::lifecycle(cx, g, r, "lifecycle.destroy");
    for slot in children {
        remove_slot(cx, g, slot);
    }
    remove_nodes(cx, g, r);
    if let Some(copy) = cx.w.thing(r).map(|t| t.copy)
        && let Some(c) = cx.w.copy_mut(copy)
    {
        c.thing = None;
        c.applied = false;
    }
    if cx.w.root == Some(r) {
        cx.w.root = None;
    }
    cx.w.remove_thing(r);
    bump_structure(cx, g);
}

/// Removes a slot whose things are already unmounted.
fn remove_slot(cx: &mut Cx<'_>, g: &mut G, slot: SlotId) {
    let Some(s) = cx.w.slot(slot).cloned() else { return };
    for copy in &s.copies {
        remove_copy(cx, g, *copy);
    }
    if let Some(source) = s.source {
        cx.remove_node(g, source);
    }
    if let Some((l, _)) = s.lexical
        && let Some(t) = cx.w.thing_mut(l)
    {
        t.lexical.retain(|x| *x != slot);
    }
    if let Some(entry) = cx.w.slots.get_mut(slot.0 as usize) {
        *entry = None;
        cx.w.free_slots.push(slot.0);
    }
}

fn remove_copy(cx: &mut Cx<'_>, g: &mut G, copy: CopyId) {
    let Some(c) = cx.w.copy(copy).cloned() else { return };
    if let Some(thing) = c.thing {
        unmount(cx, g, thing);
    }
    for id in c.params.iter().copied().chain([c.mounted]) {
        cx.remove_node(g, id);
    }
    for id in c.item.into_iter().chain(c.index) {
        g.remove(id);
    }
    if let Some(entry) = cx.w.copies.get_mut(copy.0 as usize) {
        *entry = None;
        cx.w.free_copies.push(copy.0);
    }
}

/// Whether a stale maintenance input changed what the structure shows.
pub(crate) fn input_changed(cx: &mut Cx<'_>, g: &mut G, kind: NodeKind) -> bool {
    match kind {
        NodeKind::Mounted { copy } => {
            let applied = cx.w.copy(copy).map(|c| c.applied);
            let changed = match (copy_mounted(cx, g, copy), applied) {
                (Some(value), Some(applied)) => value != applied,
                _ => false,
            };
            if changed && let Some(c) = cx.w.copy_mut(copy) {
                c.dirty = true;
            }
            changed
        }
        NodeKind::Source { slot } => {
            let entries = source_entries(cx, g, slot, false);
            let copies = cx.w.slot(slot).map(|s| s.copies.clone()).unwrap_or_default();
            let mut changed = entries.len() != copies.len();
            for ((key, item, index), copy) in entries.iter().zip(&copies) {
                if changed {
                    break;
                }
                let Some(c) = cx.w.copy(*copy).cloned() else {
                    changed = true;
                    break;
                };
                let current_item = c.item.and_then(|id| cx.read(g, id).ok());
                let current_index = c.index.and_then(|id| cx.read(g, id).ok());
                changed = c.key != *key
                    || current_item != *item
                    || (current_index.is_some() && current_index != *index);
            }
            if changed && let Some(s) = cx.w.slot_mut(slot) {
                s.dirty = true;
            }
            changed
        }
        _ => false,
    }
}

/// A maintenance transaction's structural pass (07 §8.1 item 2.2): walks
/// the tree in pre-order and reconciles every dirty slot and copy.
pub(crate) fn maintain(cx: &mut Cx<'_>, g: &mut G) {
    let mut stack: Vec<ThingRef> = cx.w.root.into_iter().collect();
    while let Some(r) = stack.pop() {
        if !cx.w.is_mounted(r) {
            continue;
        }
        reconcile_children(cx, g, r);
        let children = cx.w.child_things(r);
        stack.extend(children.into_iter().rev());
    }
}

type Entry = (Value, Option<Value>, Option<Value>);

/// Reconciles the child slots of one parent (07 §8.1 item 2.2, §9): first
/// the departing copies unmount in child order (their key left the source,
/// or their `existence.mounted` turned false), then kept copies take their
/// new order, then new copies mount in child order.
fn reconcile_children(cx: &mut Cx<'_>, g: &mut G, parent: ThingRef) {
    let Some(slots) = cx.w.thing(parent).map(|t| t.children.clone()) else { return };
    let mut plans: Vec<(SlotId, Vec<Entry>)> = Vec::new();
    // Copies whose key left their source.
    let mut gone: BTreeSet<CopyId> = BTreeSet::new();
    for slot in &slots {
        if !cx.w.slot(*slot).is_some_and(|s| s.dirty) {
            continue;
        }
        if let Some(s) = cx.w.slot_mut(*slot) {
            s.dirty = false;
        }
        let Some(source) = cx.w.slot(*slot).and_then(|s| s.source) else { continue };
        if let Err(error) = cx.read(g, source) {
            // A failed source keeps its copies (07 §9 item 6).
            let identity = slot_origin(cx, *slot);
            cx.w.report(error.code, format!("`structure.each`: {}", error.message), Some(identity));
            continue;
        }
        let entries = source_entries(cx, g, *slot, true);
        let renamed = super::task::renames_for(cx, g, *slot);
        let old = cx.w.slot(*slot).map(|s| s.copies.clone()).unwrap_or_default();
        for copy in old {
            let old_key = cx.w.copy(copy).map(|c| c.key.clone()).unwrap_or(Value::None);
            // A renamed key keeps its copy (07 §9 item 5), through every
            // rename of the task in order.
            let mut key = old_key.clone();
            for (from, to) in &renamed {
                if *from == key {
                    key = to.clone();
                }
            }
            let Some((_, item, index)) = entries.iter().find(|(k, _, _)| *k == key) else {
                gone.insert(copy);
                continue;
            };
            let Some(c) = cx.w.copy_mut(copy) else { continue };
            c.key = key.clone();
            let (thing, item_cell, index_cell, mounted) = (c.thing, c.item, c.index, c.mounted);
            if key != old_key
                && let Some(thing) = thing
            {
                refresh_identity(cx, thing);
            }
            // A kept copy sees its new item before its `existence.mounted`
            // is looked at.
            if let (Some(cell), Some(item)) = (item_cell, item) {
                g.write(cell, item.clone());
            }
            if let (Some(cell), Some(index)) = (index_cell, index) {
                g.write(cell, index.clone());
            }
            if g.is_stale(mounted)
                && let Some(c) = cx.w.copy_mut(copy)
            {
                c.dirty = true;
            }
        }
        plans.push((*slot, entries));
    }
    // Departing copies unmount in child order, whichever way they depart:
    // slot by slot and, inside a slot, copy by copy (07 §8.4).
    let mut to_mount: Vec<CopyId> = Vec::new();
    for slot in &slots {
        let copies = cx.w.slot(*slot).map(|s| s.copies.clone()).unwrap_or_default();
        for copy in copies {
            if gone.contains(&copy) {
                remove_copy(cx, g, copy);
                continue;
            }
            let Some(c) = cx.w.copy(copy) else { continue };
            if !c.dirty {
                continue;
            }
            let thing = c.thing;
            if let Some(c) = cx.w.copy_mut(copy) {
                c.dirty = false;
            }
            match (copy_mounted(cx, g, copy), thing) {
                (Some(false), Some(thing)) => unmount(cx, g, thing),
                (Some(true), None) => to_mount.push(copy),
                _ => {}
            }
        }
        if let Some(s) = cx.w.slot_mut(*slot) {
            s.copies.retain(|c| !gone.contains(c));
        }
    }
    // Kept copies take the source order; new keys get new copies.
    for (slot, entries) in plans {
        let kept = cx.w.slot(slot).map(|s| s.copies.clone()).unwrap_or_default();
        let mut order = Vec::with_capacity(entries.len());
        for (key, item, index) in entries {
            match kept.iter().copied().find(|c| cx.w.copy(*c).is_some_and(|copy| copy.key == key)) {
                Some(copy) => order.push(copy),
                None => {
                    let copy = add_copy(cx, g, slot, key, item, index);
                    to_mount.push(copy);
                    order.push(copy);
                }
            }
        }
        if let Some(s) = cx.w.slot_mut(slot) {
            s.copies = order;
        }
    }
    // New things mount in child order.
    let mut ordered: Vec<CopyId> = Vec::new();
    for slot in &slots {
        for copy in cx.w.slot(*slot).map(|s| s.copies.clone()).unwrap_or_default() {
            if to_mount.contains(&copy) {
                ordered.push(copy);
            }
        }
    }
    for copy in ordered {
        let absent = cx.w.copy(copy).is_some_and(|c| c.thing.is_none());
        if absent && copy_mounted(cx, g, copy) == Some(true) {
            mount(cx, g, copy);
        }
    }
}
