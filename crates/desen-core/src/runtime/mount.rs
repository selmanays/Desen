//! Mount, unmount and maintenance (spec 07 §8–§9).
//!
//! Every child definition of a mounted thing is a slot; a slot holds one
//! copy, or one copy per `structure.each` item. A copy exists before its
//! thing: it owns the item and index cells, the instance's parameter nodes
//! and the `existence.mounted` input, which are evaluated before the
//! thing exists (07 §8.2). Mounting a copy creates a new thing with a new
//! identity; unmounting drops it and its state.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::dispatch;
use super::evaluate;
use super::persist;
use super::props::{self, eval_at};
use super::scope::{Cx, EVALUATION_STEPS};
use super::world::{
    Budget, Buried, Copy, CopyId, DeclNodes, G, LayerKind, NodeKind, Origin, Persisted, Site, Slot, SlotId,
    ThingRec, Watcher, WatcherId,
};
use crate::compile::{DefId, HandlerKind, ParamDecl, Program};
use crate::reactive::NodeId;
use crate::value::{DeepMap, List, Record, ThingRef, Value};

/// RECURSION_DEPTH (07 §16).
pub(crate) const RECURSION_DEPTH: usize = 64;

/// THING_DEPTH (07 §16): the deepest a thing is in its thing tree, where a
/// screen or layer root is at depth 0 (07 §8.7).
pub const THING_DEPTH: usize = 256;

#[cfg(test)]
thread_local! {
    static FORCE_FULL_MAINTENANCE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static MAINTENANCE_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(crate) fn force_full_maintenance(full: bool) {
    FORCE_FULL_MAINTENANCE.with(|value| value.set(full));
}

#[cfg(test)]
pub(crate) fn take_maintenance_visits() -> usize {
    MAINTENANCE_VISITS.with(|count| count.replace(0))
}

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

pub(crate) fn bump_structure(cx: &mut Cx<'_>, g: &mut G, ids: bool) {
    cx.w.invalidate_lifecycle_cache();
    for cell in [Some(cx.w.structure), ids.then_some(cx.w.id_structure)].into_iter().flatten() {
        let next = match cx.read(g, cell) {
            Ok(Value::Number(n)) => n + 1.0,
            _ => 1.0,
        };
        g.write(cell, Value::Number(next));
    }
}

/// The destination stack changed: the tree the id index searches did.
pub(crate) fn bump_id_structure(cx: &mut Cx<'_>, g: &mut G) {
    let cell = cx.w.id_structure;
    let next = match cx.read(g, cell) {
        Ok(Value::Number(n)) => n + 1.0,
        _ => 1.0,
    };
    g.write(cell, Value::Number(next));
}

/// Whether a mounted thing may carry an id, so its mount, departure or
/// removal changes the id index (`World::id_structure`).
fn may_carry_id(cx: &Cx<'_>, r: ThingRef) -> bool {
    cx.w.thing(r).is_some_and(|t| super::props::may_have_id(&cx.w.program, t.def))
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
    add_slot_with_arguments(cx, g, parent, lexical, def, None)
}

pub(crate) fn add_root(cx: &mut Cx<'_>, g: &mut G, def: DefId, arguments: Record) -> SlotId {
    add_slot_with_arguments(cx, g, None, None, def, Some(arguments))
}

fn add_slot_with_arguments(
    cx: &mut Cx<'_>,
    g: &mut G,
    parent: Option<ThingRef>,
    lexical: Option<(ThingRef, LayerKind)>,
    def: DefId,
    arguments: Option<Record>,
) -> SlotId {
    mounting(cx, |cx| fill_slot(cx, g, parent, lexical, def, arguments, false))
}

/// Runs a mount. On the canvas, what a mount reads stays read: what it
/// sets lasts until the tree opens again (08 §9.1 item 3).
fn mounting<T>(cx: &mut Cx<'_>, run: impl FnOnce(&mut Cx<'_>) -> T) -> T {
    if let Some(canvas) = cx.w.canvas.as_mut() {
        canvas.mounting += 1;
    }
    let out = run(cx);
    if let Some(canvas) = cx.w.canvas.as_mut() {
        canvas.mounting -= 1;
    }
    out
}

pub(crate) fn add_overlay_root(cx: &mut Cx<'_>, g: &mut G, def: DefId, arguments: Record) -> SlotId {
    mounting(cx, |cx| fill_slot(cx, g, None, None, def, Some(arguments), true))
}

fn fill_slot(
    cx: &mut Cx<'_>,
    g: &mut G,
    parent: Option<ThingRef>,
    lexical: Option<(ThingRef, LayerKind)>,
    def: DefId,
    arguments: Option<Record>,
    overlay: bool,
) -> SlotId {
    // Its copies are made from the source as it is, renames included.
    let renames_seen = cx.w.rename_seq;
    let slot = cx.w.add_slot(Slot {
        def,
        parent,
        lexical,
        arguments,
        overlay,
        source: None,
        applied_source: None,
        copies: Vec::new(),
        dirty: false,
        renames_seen,
    });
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
    // A canvas root drawing a named example is keyed by its name (08 §6.2
    // item 2).
    let key = match cx.w.canvas.as_ref().and_then(|c| c.example.as_ref()).and_then(|e| e.name.clone()) {
        Some(name) if parent.is_none() && lexical.is_none() => Value::Symbol(name),
        _ => Value::None,
    };
    let entries = if repeat {
        source_entries(cx, g, slot, true)
    } else {
        Entries { items: vec![(key, None, None)], ..Entries::default() }
    };
    for (key, item, index) in entries.items {
        let copy = add_copy(cx, g, slot, key, item, index);
        if let Some(s) = cx.w.slot_mut(slot) {
            s.copies.push(copy);
        }
        if copy_mounted(cx, g, copy) == Some(true) {
            mount(cx, g, copy);
        }
    }
    if let Some(s) = cx.w.slot_mut(slot) {
        s.applied_source = entries.source;
    }
    slot
}

/// A copy's `[key, item, index]` entry of its slot's source.
type Entry = (Value, Option<Value>, Option<Value>);

type ReconcilePlan = (SlotId, Vec<Entry>, Option<(NodeId, List)>);

/// A slot's source entries in source order, each key once, and where each
/// key is among them.
#[derive(Default)]
struct Entries {
    items: Vec<Entry>,
    positions: DeepMap<usize>,
    source: Option<(NodeId, List)>,
}

impl Entries {
    /// The entry of a key, by deep equality (07 §9 item 1).
    fn find(&self, key: &Value) -> Option<&Entry> {
        self.positions.get(key).and_then(|at| self.items.get(*at))
    }
}

#[cfg(test)]
thread_local! {
    static SOURCE_ENTRY_INDICES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static SOURCE_COPY_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn take_source_entry_indices() -> usize {
    SOURCE_ENTRY_INDICES.with(|count| count.replace(0))
}

#[cfg(test)]
pub(super) fn take_source_copy_reads() -> usize {
    SOURCE_COPY_READS.with(|count| count.replace(0))
}

/// The entries of a slot's source, first key wins (R7003). A failed source
/// gives no entries on first evaluation (07 §8.2).
fn source_entries(cx: &mut Cx<'_>, g: &mut G, slot: SlotId, report: bool) -> Entries {
    let Some(source) = cx.w.slot(slot).and_then(|s| s.source) else { return Entries::default() };
    let identity = slot_origin(cx, slot);
    let triples = match cx.read(g, source) {
        Ok(Value::List(items)) => items,
        Ok(_) => return Entries::default(),
        Err(error) => {
            cx.w.report(error.code, format!("`structure.each`: {}", error.message), Some(identity));
            return Entries::default();
        }
    };
    #[cfg(test)]
    SOURCE_ENTRY_INDICES.with(|count| count.set(count.get() + 1));
    let mut out = Entries {
        items: Vec::with_capacity(triples.len()),
        positions: DeepMap::with_capacity(triples.len()),
        source: Some((source, triples.clone())),
    };
    for triple in triples.iter() {
        let Value::List(parts) = triple else { continue };
        let [key, item, index] = &parts[..] else { continue };
        if !out.positions.insert_first(key.clone(), out.items.len()) {
            if report {
                cx.w.report(
                    "R7003",
                    format!("The `each` key {} appears twice; later items are not mounted.", key_text(key)),
                    Some(identity.clone()),
                );
            }
            continue;
        }
        out.items.push((key.clone(), Some(item.clone()), Some(index.clone())));
    }
    out
}

/// Where diagnostics about a slot point: its parent's identity continued by
/// the slot's definition.
pub(crate) fn slot_origin(cx: &Cx<'_>, slot: SlotId) -> Origin {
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
    let item_source = item;
    let index_source = if has_index { index } else { None };
    // The node's kind names the copy, so it is registered once the copy
    // has its id.
    let mounted = mounted_node(g, &program, def);
    let copy = cx.w.add_copy(Copy {
        slot,
        key,
        item_source,
        item: None,
        index_source,
        index: None,
        params: BTreeMap::new(),
        bind_aliases: None,
        mounted,
        applied: false,
        thing: None,
        dirty: false,
    });
    if let Some(mounted) = mounted {
        cx.w.nodes.insert(mounted, NodeKind::Mounted { copy });
        g.set_eager(mounted, true);
    }
    let is_root = cx.w.slot(slot).is_some_and(|s| s.parent.is_none());
    let declared = def.map_or(&[][..], |d| declared_params(&program, d, is_root));
    // On the canvas the root's parameters are cells its scope starts
    // (08 §9.1 item 1).
    let canvas_root = is_root && cx.w.canvas.is_some() && d.is_some_and(|d| d.instance.is_none());
    let mut params = BTreeMap::new();
    for (index, param) in declared.iter().enumerate() {
        let node = if canvas_root {
            g.cell(Value::None)
        } else if def.is_some_and(|d| own_bind_cell(&program, d, param)) {
            // A `bind` parameter without an argument is the instance's own
            // cell, starting at its default (03 §4.3 item 7).
            let start =
                cx.w.slot(slot)
                    .filter(|slot| slot.parent.is_none())
                    .and_then(|slot| slot.arguments.as_ref())
                    .and_then(|arguments| arguments.get(&param.name))
                    .cloned()
                    .unwrap_or_else(|| match &param.default {
                        Some(Value::Expr(_)) | None => Value::None,
                        Some(plain) => plain.clone(),
                    });
            g.cell(start)
        } else {
            // The immutable declaration is already its address. An unread
            // argument needs no Graph cache until an actual consumer resolves it.
            continue;
        };
        params.insert(index, node);
    }
    // Alias checking is a derived cache, not mount state. Allocate its
    // graph node at the first actual bind-argument write resolution.
    if let Some(c) = cx.w.copy_mut(copy) {
        c.params = params.clone();
    }
    if canvas_root && let Some(def) = def {
        let key = cx.w.copy(copy).map_or(Value::None, |c| c.key.clone());
        let root = cx.w.slot(slot).map(|s| identity_of(cx, s, &key, def));
        let name = program.def(def).map(|d| d.name.clone());
        if let (Some(root), Some(name)) = (root, name) {
            super::canvas::example_scope(cx, g, Site::Copy(copy, LayerKind::Own), &name, &root);
        }
        for (index, cell) in params {
            let value = root_argument(cx, g, copy, &declared[index]);
            g.write(cell, value);
        }
    }
    copy
}

/// Without either layer's mounted line the copy's input stays true and
/// needs no graph node.
fn mounted_node(g: &mut G, program: &Program, def: Option<DefId>) -> Option<NodeId> {
    let fixed = def.and_then(|def| program.def(def)).is_some_and(|def| {
        def.layer.mounted.is_none()
            && def
                .instance_of
                .and_then(|template| program.def(template))
                .is_none_or(|template| template.layer.mounted.is_none())
    });
    (!fixed).then(|| g.derived())
}

/// A root parameter's value on the canvas (08 §9.1 item 1): `scope.arguments`,
/// then 03 §6 item 9's order: the drawn example's field, the default,
/// `none` for an optional parameter, the type's zero value. A required
/// parameter with none of them leaves the root without children (D3804).
fn root_argument(cx: &mut Cx<'_>, g: &mut G, copy: CopyId, param: &ParamDecl) -> Value {
    let program = cx.w.program.clone();
    let site = Site::Copy(copy, LayerKind::Own);
    let origin = cx.w.site_origin(site);
    let given = cx.w.canvas.as_ref().and_then(|c| c.arguments.get(&param.name).cloned());
    let arguments = cx.w.canvas.as_ref().and_then(|c| c.example.as_ref()).and_then(|e| e.arguments.clone());
    let example = match arguments {
        Some(example) => match eval_at(cx, g, site, &example) {
            Ok(Value::Record(fields)) => fields.get(&param.name).cloned(),
            _ => None,
        },
        None => None,
    };
    let default = match &param.default {
        Some(default) => match eval_at(cx, g, site, default) {
            Ok(value) => Some(value),
            Err(error) => {
                let message = format!("The default of `${}` failed: {}", param.name, error.message);
                cx.w.report(error.code, message, Some(origin.clone()));
                None
            }
        },
        None => None,
    };
    for (from, value) in [("scope.arguments", given), ("structure.example", example), ("default", default)] {
        let Some(value) = value.filter(|v| !v.is_none()) else { continue };
        match props::param_value(param, value, &program.types) {
            Ok(value) => return value,
            Err(error) => cx.w.report(
                error.code,
                format!("The `{from}` value of `${}` does not fit its type: {}", param.name, error.message),
                Some(origin.clone()),
            ),
        }
    }
    if param.ty.is_optional() {
        return Value::None;
    }
    match props::zero_of(cx, &param.ty) {
        Some(zero) => zero,
        None => {
            if let Some(canvas) = cx.w.canvas.as_mut() {
                canvas.missing = true;
            }
            Value::None
        }
    }
}

/// The parameters a copy of `def` binds: its template's, or a screen
/// root's own.
pub(crate) fn declared_params(program: &Program, def: DefId, is_root: bool) -> &[ParamDecl] {
    params_def(program, def, is_root).and_then(|d| program.def(d)).map_or(&[], |d| &d.layer.params)
}

/// The definition declaring the parameters a copy of `def` binds.
pub(crate) fn params_def(program: &Program, def: DefId, is_root: bool) -> Option<DefId> {
    match program.def(def)?.instance_of {
        Some(template) => Some(template),
        None => is_root.then_some(def),
    }
}

/// Whether a copy of `def` holds its own cell for `param`: a `bind`
/// parameter without an argument (03 §4.3 item 7).
pub(crate) fn own_bind_cell(program: &Program, def: DefId, param: &ParamDecl) -> bool {
    param.bind && !program.def(def).is_some_and(|d| d.arguments.iter().any(|(name, _)| *name == param.name))
}

/// The copy's `existence.mounted`; `None` when it cannot be evaluated (the
/// structure then stays as it is, 07 §8.2 item 5).
fn copy_mounted(cx: &mut Cx<'_>, g: &mut G, copy: CopyId) -> Option<bool> {
    let Some(node) = cx.w.copy(copy)?.mounted else { return Some(true) };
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

/// The depth of a thing mounted under `parent` (07 §8.7): 0 for a screen
/// root, one more than its parent's otherwise.
fn thing_depth(cx: &Cx<'_>, parent: Option<ThingRef>) -> usize {
    let mut depth = 0;
    let mut at = parent;
    while let Some(r) = at {
        let Some(t) = cx.w.thing(r) else { break };
        depth += 1;
        at = t.parent;
    }
    depth
}

/// A slot's runtime identity without a copy key (08 §6.2): the lexical
/// parent's identity, `/.` into a template or `/` otherwise, and the name.
fn slot_step(cx: &Cx<'_>, slot: &Slot, def: DefId) -> String {
    let program = &cx.w.program;
    let Some(d) = program.def(def) else { return String::new() };
    match slot.lexical.and_then(|(p, l)| cx.w.thing(p).map(|t| (t.identity.clone(), l))) {
        Some((parent, LayerKind::Template)) => format!("{parent}/.{}", d.name),
        Some((parent, LayerKind::Own)) => format!("{parent}/{}", d.name),
        None if cx.w.canvas.is_some() => program.identity(def),
        None => program.runtime_identity(def),
    }
}

/// A copy's runtime identity (08 §6.2): its slot's step, with its copy key
/// under `structure.each` or, on a canvas root, its example's name.
pub(crate) fn identity_of(cx: &Cx<'_>, slot: &Slot, key: &Value, def: DefId) -> Rc<str> {
    let mut text = slot_step(cx, slot, def);
    let example = slot.parent.is_none() && slot.lexical.is_none() && !key.is_none();
    if example || cx.w.program.def(def).is_some_and(|d| d.repeat.is_some()) {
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
        if let Some(old) = cx.w.thing(at).map(|t| t.identity.clone())
            && let Some(txn) = cx.w.txn.as_mut()
        {
            txn.identities.push((at, old));
        }
        if let Some(t) = cx.w.thing_mut(at) {
            t.identity = identity;
        }
        // Descendants come after their ancestors, so every lexical parent
        // (fill things included) is renamed before its children.
        stack.extend(cx.w.child_things(at));
    }
}

#[cfg(test)]
thread_local! {
    static SLOT_SNAPSHOT_COPIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn take_slot_snapshot_copies() -> usize {
    SLOT_SNAPSHOT_COPIES.with(|count| count.replace(0))
}

/// Mounts a copy's thing (07 §8.3). `None` when it cannot mount.
pub(crate) fn mount(cx: &mut Cx<'_>, g: &mut G, copy: CopyId) -> Option<ThingRef> {
    mounting(cx, |cx| mount_copy(cx, g, copy))
}

fn mount_copy(cx: &mut Cx<'_>, g: &mut G, copy: CopyId) -> Option<ThingRef> {
    let program = cx.w.program.clone();
    let c = cx.w.copy(copy)?.clone();
    let (def, definition, parent, identity) = {
        let slot = cx.w.slot(c.slot)?;
        let def = program.def(slot.def)?;
        (def, slot.def, slot.parent, identity_of(cx, slot, &c.key, slot.def))
    };
    let template = def.instance_of;
    // Each limit keeps the thing, and so its subtree, unmounted and reports
    // on its own (07 §8.6, §8.7).
    let origin = || Origin { identity: identity.clone(), file: program.file_path(definition) };
    let too_recursive = template.is_some_and(|t| recursion_depth(cx, parent, t) + 1 > RECURSION_DEPTH);
    if too_recursive {
        cx.w.report(
            "R7204",
            format!("`{}` would nest more than {RECURSION_DEPTH} instances of its template.", def.name),
            Some(origin()),
        );
    }
    let too_deep = thing_depth(cx, parent) > THING_DEPTH;
    if too_deep {
        cx.w.report(
            "R7214",
            format!("`{}` would be deeper than {THING_DEPTH} in its thing tree.", def.name),
            Some(origin()),
        );
    }
    if too_recursive || too_deep {
        return None;
    }
    cx.w.mount_seq += 1;
    let rec = ThingRec {
        def: definition,
        template,
        copy,
        parent,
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
        holds: Default::default(),
        moved: Default::default(),
        visibility: None,
        on_screen: false,
        watchers: Vec::new(),
        mount_seq: cx.w.mount_seq,
        identity,
        leaving: false,
        listeners_detached: false,
    };
    let r = cx.w.add_thing(rec);
    super::presentation::exit::mounted(cx, r);
    if parent.is_none() {
        cx.w.root = Some(r);
        cx.w.root_slot = Some(c.slot);
    }
    if let Some(copy) = cx.w.copy_mut(copy) {
        copy.thing = Some(r);
        copy.applied = true;
    }
    let ids = may_carry_id(cx, r);
    bump_structure(cx, g, ids);

    let layers: Vec<(LayerKind, DefId)> = template
        .map(|t| (LayerKind::Template, t))
        .into_iter()
        .chain([(LayerKind::Own, definition)])
        .collect();
    for (layer, layer_def) in &layers {
        let params = match layer {
            LayerKind::Template => c.params.clone(),
            LayerKind::Own if template.is_none() && parent.is_none() => c.params.clone(),
            LayerKind::Own => BTreeMap::new(),
        };
        let source_count = program.def(*layer_def).map_or(0, |d| d.layer.sources.len());
        let sources: Vec<_> = (0..source_count)
            .map(|index| {
                let node = if cx.w.canvas.is_some() {
                    cx.derived(g, NodeKind::DataSource { thing: r, layer: *layer, index })
                } else {
                    super::sources::install(cx, g, Site::Thing(r, *layer), index)
                };
                super::sources::register(cx, node, Site::Thing(r, *layer), index);
                node
            })
            .collect();
        if let Some(t) = cx.w.thing_mut(r) {
            let nodes = match layer {
                LayerKind::Template => &mut t.template_decls,
                LayerKind::Own => &mut t.own,
            };
            nodes.params = params;
            nodes.sources = sources;
        }
        if !init_locals(cx, g, r, *layer, *layer_def) {
            discard(cx, g, r);
            return None;
        }
        super::history::install(cx.w, g, r, *layer);
    }
    super::props::hold_binds(cx, g, r);
    super::images::prepare(cx, g, r);
    super::media::prepare(cx, g, r);
    super::accessibility::prepare(cx, g, r);
    // The canvas runs no trigger and no lifecycle event (08 §9.1 item 3).
    let canvas = cx.w.canvas.is_some();
    for (layer, layer_def) in &layers {
        let Some(d) = program.def(*layer_def).filter(|_| !canvas) else { continue };
        for (line, handler) in d.layer.handlers.iter().enumerate() {
            if let HandlerKind::When { changes, .. } = handler.kind {
                super::watch::add(cx, g, r, *layer, line, changes);
            }
        }
    }
    if !canvas {
        dispatch::lifecycle(cx, g, r, "lifecycle.create");
    }
    // A canvas root whose required parameter found no value has no
    // children (08 §9.1 item 1).
    if canvas && parent.is_none() && cx.w.canvas.as_ref().is_some_and(|c| c.missing) {
        return Some(r);
    }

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
    if !canvas {
        super::images::prepare(cx, g, r);
        super::media::prepare(cx, g, r);
        super::accessibility::prepare(cx, g, r);
        dispatch::lifecycle(cx, g, r, "lifecycle.mount");
    }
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
        // Explicit scope states precede the example's own definition and
        // the local's default (08 §9.1 item 3); nothing is stored.
        let given = cx.w.canvas.as_ref().and_then(|c| {
            let key = format!("{}@state.local:${}", identity.identity, local.name);
            c.states
                .get(key.as_str())
                .or_else(|| {
                    c.example_states
                        .get(key.as_str())
                        .filter(|(owner, _)| *owner == layer_def)
                        .map(|(_, value)| value)
                })
                .cloned()
        });
        if let Some(given) = given {
            match props::convert_at(cx, site, given, &local.ty) {
                Ok(v) => value = Some(v),
                Err(error) => cx.w.report(
                    error.code,
                    format!(
                        "The `scope.states` value of `${}` does not fit its type: {}",
                        local.name, error.message
                    ),
                    Some(identity.clone()),
                ),
            }
        }
        if let Some(key) = local.persist.as_ref().filter(|_| cx.w.canvas.is_none()) {
            let chain = key_chain(cx, r);
            let at = persist::address(&program.owner, &program.name, key, &chain);
            address = Some(at);
            if let Some(blob) = cx.w.store.get(&at) {
                let decoded = persist::decode(blob).filter(|v| evaluate::fits(v, &local.ty, &program.types));
                match decoded.map(|v| props::convert_at(cx, site, v, &local.ty)) {
                    Some(Ok(v)) => value = Some(v),
                    _ => cx.w.report(
                        "R7009",
                        format!("The stored `${}` did not fit its type; its default was used.", local.name),
                        Some(identity.clone()),
                    ),
                }
            }
        }
        if let Some(kept) = super::reload::local(cx.w, r, &identity.identity, layer, &local.name, &local.ty) {
            value = Some(kept);
        }
        let value = match value {
            Some(v) => v,
            None => match &local.default {
                None => Value::None,
                Some(default) => {
                    // A default has its own evaluation budget (07 §4.4).
                    cx.w.budgets.push(Budget::Evaluation(EVALUATION_STEPS));
                    let result =
                        eval_at(cx, g, site, default).and_then(|v| props::convert_at(cx, site, v, &local.ty));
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
    if let Some(copy) = cx.w.thing(r).map(|t| t.copy)
        && let Some(c) = cx.w.copy_mut(copy)
    {
        c.thing = None;
        c.applied = false;
    }
    if cx.w.root == Some(r) {
        cx.w.root = None;
    }
    let ids = may_carry_id(cx, r);
    drop_thing(cx, g, r);
    bump_structure(cx, g, ids);
}

/// Unmounts a thing and its subtree in post-order (07 §8.4).
pub(crate) fn unmount(cx: &mut Cx<'_>, g: &mut G, r: ThingRef) {
    super::presentation::exit::record(cx, g, r);
    super::focus_closure::record(cx, g, r, false);
    let Some(children) = cx.w.thing(r).map(|t| t.children.clone()) else { return };
    if let Some(t) = cx.w.thing_mut(r) {
        t.leaving = true;
    }
    // Lookups stop returning the departing thing before its lifecycle runs.
    let ids = may_carry_id(cx, r);
    bump_structure(cx, g, ids);
    for slot in &children {
        let copies = cx.w.slot(*slot).map(|s| s.copies.clone()).unwrap_or_default();
        for copy in copies {
            if let Some(child) = cx.w.copy(copy).and_then(|c| c.thing) {
                unmount(cx, g, child);
            }
        }
    }
    super::clocks::forget(cx, g, r);
    // Watchers and listeners detach before `lifecycle.destroy` runs.
    let watchers = cx.w.thing(r).map(|t| t.watchers.clone()).unwrap_or_default();
    for watcher in watchers {
        bury_watcher(cx, g, watcher);
    }
    if let Some(t) = cx.w.thing_mut(r) {
        t.listeners_detached = true;
    }
    cx.w.invalidate_lifecycle_cache();
    let pending_disappear = cx.w.visibility_events.iter().any(|(thing, shown)| *thing == r && !*shown);
    if pending_disappear || cx.w.thing(r).is_some_and(|t| t.on_screen) {
        cx.w.visibility_events.retain(|(thing, _)| *thing != r);
        dispatch::lifecycle(cx, g, r, "lifecycle.disappear");
    }
    dispatch::lifecycle(cx, g, r, "lifecycle.destroy");
    for slot in children {
        bury_slot(cx, g, slot);
    }
    if let Some(copy) = cx.w.thing(r).map(|t| t.copy)
        && let Some(c) = cx.w.copy_mut(copy)
    {
        c.thing = None;
        c.applied = false;
    }
    if cx.w.root == Some(r) {
        cx.w.root = None;
    }
    bury_thing(cx, g, r);
    bump_structure(cx, g, ids);
}

/// Takes an unmounted thing out of its arena and removes its derived
/// nodes. An open transaction keeps the record, and with it the cells that
/// hold state, until it commits (`finish_thing`) or rolls back
/// (`revive_thing`), so a rollback can put it back (07 §4.2 item 2);
/// without one the record goes at once. Slots, copies and watchers go the
/// same way.
fn bury_thing(cx: &mut Cx<'_>, g: &mut G, r: ThingRef) {
    let Some(mut rec) = cx.w.take_thing(r) else { return };
    strip_thing(cx, g, &mut rec);
    match cx.w.txn.as_mut() {
        Some(txn) => txn.buried.push(Buried::Thing(r, Box::new(rec))),
        None => finish_thing(cx, g, r, rec),
    }
}

/// Takes out a slot whose things are already unmounted, with its copies.
pub(crate) fn bury_slot(cx: &mut Cx<'_>, g: &mut G, id: SlotId) {
    let Some(slot) = cx.w.take_slot(id) else { return };
    for copy in &slot.copies {
        bury_copy(cx, g, *copy);
    }
    strip_slot(cx, g, &slot);
    match cx.w.txn.as_mut() {
        Some(txn) => txn.buried.push(Buried::Slot(id, slot)),
        None => finish_slot(cx, id, slot),
    }
}

/// Removes a copy whose key left its source, its thing first.
fn remove_copy(cx: &mut Cx<'_>, g: &mut G, copy: CopyId) {
    if let Some(thing) = cx.w.copy(copy).and_then(|c| c.thing) {
        unmount(cx, g, thing);
    }
    bury_copy(cx, g, copy);
}

fn bury_copy(cx: &mut Cx<'_>, g: &mut G, id: CopyId) {
    let Some(copy) = cx.w.take_copy(id) else { return };
    strip_copy(cx, g, &copy);
    match cx.w.txn.as_mut() {
        Some(txn) => txn.buried.push(Buried::Copy(id, copy)),
        None => finish_copy(cx, g, id, copy),
    }
}

fn bury_watcher(cx: &mut Cx<'_>, g: &mut G, id: WatcherId) {
    let Some(watcher) = cx.w.take_watcher(id) else { return };
    cx.remove_node(g, watcher.test);
    match cx.w.txn.as_mut() {
        Some(txn) => txn.buried.push(Buried::Watcher(id, watcher)),
        None => cx.w.release_watcher(id),
    }
}

/// Removes a taken thing's derived nodes; leaves, lines and spreads are
/// made again when read, holds when the thing comes back.
fn strip_thing(cx: &mut Cx<'_>, g: &mut G, t: &mut ThingRec) {
    super::presentation::forget(cx, g, t.mount_seq);
    super::images::strip(cx, g, t.mount_seq);
    super::media::strip(cx, g, t.mount_seq);
    super::accessibility::strip(cx, g, t.mount_seq);
    let caches =
        t.leaves.values().chain(t.effective.values()).chain(t.lines.values()).chain(t.spreads.values());
    let holds = t.holds.values().map(|(id, _)| id);
    for id in t.own.sources.iter().chain(&t.template_decls.sources) {
        if cx.w.canvas.is_none() {
            super::sources::detach(cx, *id);
        }
    }
    for id in t.own.derived.values().chain(t.template_decls.derived.values()).chain(caches).chain(holds) {
        cx.remove_node(g, *id);
    }
    t.leaves.clear();
    t.effective.clear();
    t.lines.clear();
    t.spreads.clear();
    t.holds.clear();
}

fn strip_slot(cx: &mut Cx<'_>, g: &mut G, slot: &Slot) {
    if let Some(source) = slot.source {
        cx.remove_node(g, source);
    }
}

/// Removes a taken copy's parameters but its own `bind` cells, and its
/// `existence.mounted` input.
fn strip_copy(cx: &mut Cx<'_>, g: &mut G, copy: &Copy) {
    for node in copy.params.values() {
        if cx.w.nodes.remove(node).is_some() {
            g.remove(*node);
        }
    }
    if let Some(node) = copy.mounted {
        cx.remove_node(g, node);
    }
    if let Some(node) = copy.bind_aliases {
        cx.remove_node(g, node);
    }
}

/// Frees a taken and stripped thing: its cells (a screen root's own
/// parameters belong to its copy), its persisted entries and its place.
pub(crate) fn finish_thing(cx: &mut Cx<'_>, g: &mut G, r: ThingRef, t: ThingRec) {
    super::media::finish(cx, t.mount_seq);
    super::accessibility::finish(cx, t.mount_seq);
    cx.w.selections.remove(r);
    if let Some(&id) = t.readouts.get("manipulation.selected") {
        cx.remove_node(g, id);
    }
    super::history::forget(cx.w, g, super::history::Owner(r, LayerKind::Own), t.own.history.as_ref());
    super::history::forget(
        cx.w,
        g,
        super::history::Owner(r, LayerKind::Template),
        t.template_decls.history.as_ref(),
    );
    for cell in t.own.sources.iter().chain(&t.template_decls.sources) {
        if cx.w.canvas.is_some() {
            cx.w.requests.sources.forget(*cell);
            cx.remove_node(g, *cell);
        } else {
            super::sources::finish(cx, g, *cell);
        }
    }
    let locals = t.own.locals.iter().chain(&t.template_decls.locals);
    let cells = t.readouts.values().chain(t.binds.values()).chain(t.moved.values()).chain(&t.visibility);
    for id in locals.chain(cells) {
        g.remove(*id);
    }
    cx.w.persisted.retain(|p| p.thing != r);
    cx.w.release_thing(r);
}

/// Frees a taken and stripped slot: its place in its lexical parent's list
/// and its own place.
pub(crate) fn finish_slot(cx: &mut Cx<'_>, id: SlotId, slot: Slot) {
    if let Some((l, _)) = slot.lexical
        && let Some(t) = cx.w.thing_mut(l)
    {
        t.lexical.retain(|x| *x != id);
    }
    cx.w.release_slot(id);
}

/// Frees a taken and stripped copy: its cells (its own `bind` cells, item
/// and index) and its place. Removing a removed node does nothing.
pub(crate) fn finish_copy(cx: &mut Cx<'_>, g: &mut G, id: CopyId, copy: Copy) {
    for node in copy.params.values().chain(&copy.item).chain(&copy.index) {
        g.remove(*node);
    }
    cx.w.release_copy(id);
}

/// Removes a thing and what only it owns at once: its watchers, nodes and
/// persisted entries. Its slots and copy go on their own.
pub(crate) fn drop_thing(cx: &mut Cx<'_>, g: &mut G, r: ThingRef) {
    let Some(mut rec) = cx.w.take_thing(r) else { return };
    for id in &rec.watchers {
        if let Some(watcher) = cx.w.take_watcher(*id) {
            cx.remove_node(g, watcher.test);
            cx.w.release_watcher(*id);
        }
    }
    strip_thing(cx, g, &mut rec);
    finish_thing(cx, g, r, rec);
}

/// Removes a slot and a copy a rolled back transaction created.
pub(crate) fn drop_slot(cx: &mut Cx<'_>, g: &mut G, id: SlotId) {
    if let Some(slot) = cx.w.take_slot(id) {
        strip_slot(cx, g, &slot);
        finish_slot(cx, id, slot);
    }
}

pub(crate) fn drop_copy(cx: &mut Cx<'_>, g: &mut G, id: CopyId) {
    if let Some(copy) = cx.w.take_copy(id) {
        strip_copy(cx, g, &copy);
        finish_copy(cx, g, id, copy);
    }
}

/// Puts back a thing a rolled back transaction unmounted, with new derived
/// nodes; its parameters are its copy's, which is back already.
pub(crate) fn revive_thing(cx: &mut Cx<'_>, g: &mut G, r: ThingRef, mut rec: ThingRec) {
    rec.leaving = false;
    rec.listeners_detached = false;
    let params = cx.w.copy(rec.copy).map(|c| c.params.clone()).unwrap_or_default();
    for (layer, nodes) in [(LayerKind::Own, &mut rec.own), (LayerKind::Template, &mut rec.template_decls)] {
        // Rebuild only declarations that this real mounting had read.
        // Unread lexical addresses still have no graph cache to restore.
        for (&index, node) in &mut nodes.derived {
            *node = cx.derived(g, NodeKind::Derived { thing: r, layer, index });
        }
        if !nodes.params.is_empty() {
            nodes.params = params.clone();
        }
    }
    cx.w.put_thing(r, rec);
    super::props::hold_binds(cx, g, r);
    super::images::prepare(cx, g, r);
    super::media::prepare(cx, g, r);
    super::accessibility::prepare(cx, g, r);
}

/// Puts back a slot a rolled back transaction took out, with a new source
/// node; the next check point looks at it.
pub(crate) fn revive_slot(cx: &mut Cx<'_>, g: &mut G, id: SlotId, mut slot: Slot) {
    slot.applied_source = None;
    if slot.source.is_some() {
        let source = cx.derived(g, NodeKind::Source { slot: id });
        g.set_eager(source, true);
        slot.source = Some(source);
    }
    cx.w.put_slot(id, slot);
}

/// Puts back a copy a rolled back transaction took out, with new
/// parameter and `existence.mounted` nodes; its slot is back already.
pub(crate) fn revive_copy(cx: &mut Cx<'_>, g: &mut G, id: CopyId, mut copy: Copy) {
    if cx.w.slot(copy.slot).is_some() {
        for (&index, node) in &mut copy.params {
            // Private bind and canvas parameter cells survive stripping. Only
            // real parameter caches that existed before rollback are rebuilt.
            if g.stored_cell(*node).is_none() {
                *node = cx.derived(g, NodeKind::Param { copy: id, index });
            }
        }
    }
    if copy.bind_aliases.is_some() {
        copy.bind_aliases = Some(cx.derived(g, NodeKind::BindAliases { copy: id }));
    }
    let def = cx.w.slot(copy.slot).map(|slot| slot.def);
    let mounted = mounted_node(g, &cx.w.program, def);
    copy.mounted = mounted;
    if let Some(mounted) = mounted {
        cx.w.nodes.insert(mounted, NodeKind::Mounted { copy: id });
        g.set_eager(mounted, true);
    }
    cx.w.put_copy(id, copy);
}

/// Puts back a watcher a rolled back transaction took out, with a new test
/// node the next check point evaluates.
pub(crate) fn revive_watcher(cx: &mut Cx<'_>, g: &mut G, id: WatcherId, mut watcher: Watcher) {
    watcher.test = cx.derived(g, NodeKind::Test { watcher: id });
    g.set_eager(watcher.test, true);
    watcher.dirty = true;
    cx.w.put_watcher(id, watcher);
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
            if changed {
                cx.w.set_copy_dirty(copy);
            }
            changed
        }
        NodeKind::Source { slot } => {
            if let Some(changed) = source_difference(cx, g, slot) {
                if changed {
                    cx.w.set_slot_dirty(slot);
                }
                return changed;
            }
            let entries = source_entries(cx, g, slot, false).items;
            let copies = cx.w.slot(slot).map(|s| s.copies.clone()).unwrap_or_default();
            let mut changed = entries.len() != copies.len();
            for ((key, item, index), copy) in entries.iter().zip(&copies) {
                if changed {
                    break;
                }
                #[cfg(test)]
                SOURCE_COPY_READS.with(|count| count.set(count.get() + 1));
                let Some((same_key, current_item, current_index)) =
                    cx.w.copy(*copy).map(|c| (c.key == *key, c.item_source.clone(), c.index_source.clone()))
                else {
                    changed = true;
                    break;
                };
                let same_item = match (&current_item, item) {
                    (Some(current), Some(item)) => current.same(item),
                    (None, None) => true,
                    _ => false,
                };
                changed = !same_key || !same_item || (current_index.is_some() && current_index != *index);
            }
            if changed {
                cx.w.set_slot_dirty(slot);
            }
            changed
        }
        _ => false,
    }
}

/// The applied immutable source needs no copy scan. Other equal-length
/// sources can be compared directly with their unique copies.
/// Any duplicate would make the deduplicated source shorter, hence changed.
/// Other lengths and malformed triples keep ordinary deduplication.
fn source_difference(cx: &mut Cx<'_>, g: &mut G, slot: SlotId) -> Option<bool> {
    let source = cx.w.slot(slot).and_then(|s| s.source)?;
    let Ok(Value::List(triples)) = cx.read(g, source) else { return None };
    if cx
        .w
        .slot(slot)
        .and_then(|s| s.applied_source.as_ref())
        .is_some_and(|(node, value)| *node == source && List::ptr_eq(value, &triples))
    {
        return Some(false);
    }
    let copies = cx.w.slot(slot).map(|s| s.copies.clone()).unwrap_or_default();
    if triples.len() != copies.len() {
        return None;
    }
    for (triple, copy) in triples.iter().zip(copies) {
        let Value::List(parts) = triple else { return None };
        let [key, item, index] = &parts[..] else { return None };
        #[cfg(test)]
        SOURCE_COPY_READS.with(|count| count.set(count.get() + 1));
        let (same_key, current_item, current_index) =
            cx.w.copy(copy).map(|c| (c.key == *key, c.item_source.clone(), c.index_source.clone()))?;
        if !same_key
            || current_item.as_ref().is_none_or(|current| !current.same(item))
            || current_index.as_ref().is_some_and(|current| current != index)
        {
            return Some(true);
        }
    }
    Some(false)
}

/// A maintenance transaction's structural pass (07 §8.1 item 2.2): walks
/// the dirty ancestor paths in pre-order and reconciles every dirty slot and copy.
pub(crate) fn maintain(cx: &mut Cx<'_>, g: &mut G) {
    let dirty = std::mem::take(&mut cx.w.dirty_parents);
    let full = dirty.full;
    #[cfg(test)]
    let full = full || FORCE_FULL_MAINTENANCE.with(std::cell::Cell::get);
    let mut stack: Vec<ThingRef> = if cx.w.destinations.is_empty() {
        cx.w.root.into_iter().collect()
    } else {
        cx.w.destinations.iter().rev().map(|d| d.root).collect()
    };
    while let Some(r) = stack.pop() {
        if !cx.w.is_mounted(r) {
            continue;
        }
        // New hints stay queued for the next pass, and also participate in
        // this pass when their parent has not been visited yet.
        let full = full || cx.w.dirty_parents.full;
        if !full && !dirty.paths.contains(&r) && !cx.w.dirty_parents.paths.contains(&r) {
            continue;
        }
        if full || dirty.parents.contains(&r) || cx.w.dirty_parents.parents.contains(&r) {
            #[cfg(test)]
            MAINTENANCE_VISITS.with(|count| count.set(count.get() + 1));
            reconcile_children(cx, g, r);
        }
        // Reconciliation may reorder or mount children. Traverse the
        // resulting physical order, never a worklist's insertion order.
        let children = cx.w.child_things(r);
        stack.extend(children.into_iter().rev());
    }
}

/// The key each of a slot's copies has once the key renames the slot has
/// not taken yet apply, in the order they were written (07 §9 item 5):
/// the copy holding a rename's old key takes the new one, with its state.
/// A copy holding the new key lost its item before the rename, since a
/// rename to a key the list holds is R7002 (06 §2.4 item 5): it has no key
/// left and unmounts (`None`).
fn renamed_keys(cx: &mut Cx<'_>, g: &mut G, slot: SlotId, copies: &[CopyId]) -> Vec<Option<Value>> {
    let mut keys: Vec<Option<Value>> = copies.iter().map(|c| cx.w.copy(*c).map(|c| c.key.clone())).collect();
    for (from, to) in super::task::renames_for(cx, g, slot) {
        let moved = keys.iter().position(|key| key.as_ref() == Some(&from));
        if let Some(held) = keys.iter_mut().find(|key| key.as_ref() == Some(&to)) {
            *held = None;
        }
        if let Some(key) = moved.and_then(|at| keys.get_mut(at)) {
            *key = Some(to);
        }
    }
    keys
}

/// Reconciles the child slots of one parent (07 §8.1 item 2.2, §9): first
/// the departing copies unmount in child order (their key left the source,
/// or their `existence.mounted` turned false), then kept copies take their
/// new order, then new copies mount in child order.
fn reconcile_children(cx: &mut Cx<'_>, g: &mut G, parent: ThingRef) {
    let Some(slots) = cx.w.thing(parent).map(|t| t.children.clone()) else { return };
    let mut plans: Vec<ReconcilePlan> = Vec::new();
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
        let old = cx.w.slot(*slot).map(|s| s.copies.clone()).unwrap_or_default();
        let keys = renamed_keys(cx, g, *slot, &old);
        // A later maintenance of the same task does not take them again.
        let seq = cx.w.rename_seq;
        if let Some(s) = cx.w.slot_mut(*slot) {
            s.renames_seen = seq;
        }
        for (copy, key) in old.into_iter().zip(keys) {
            let Some((key, (_, item, index))) = key.and_then(|key| Some((key.clone(), entries.find(&key)?)))
            else {
                gone.insert(copy);
                continue;
            };
            let Some(c) = cx.w.copy_mut(copy) else { continue };
            let old_key = std::mem::replace(&mut c.key, key.clone());
            if c.item_source.is_some()
                && let Some(item) = item
            {
                c.item_source = Some(item.clone());
            }
            if c.index_source.is_some()
                && let Some(index) = index
            {
                c.index_source = Some(index.clone());
            }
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
            if mounted.is_some_and(|node| g.is_stale(node))
                && let Some(c) = cx.w.copy_mut(copy)
            {
                c.dirty = true;
            }
        }
        plans.push((*slot, entries.items, entries.source));
    }
    // Departing copies unmount in child order, whichever way they depart:
    // slot by slot and, inside a slot, copy by copy (07 §8.4).
    let mut to_mount: BTreeSet<CopyId> = BTreeSet::new();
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
                (Some(true), None) => {
                    to_mount.insert(copy);
                }
                _ => {}
            }
        }
        if let Some(s) = cx.w.slot_mut(*slot) {
            s.copies.retain(|c| !gone.contains(c));
        }
    }
    // Kept copies take the source order; new keys get new copies. Of kept
    // copies with the same key, the first in the old order takes it.
    for (slot, entries, source) in plans {
        let kept = cx.w.slot(slot).map(|s| s.copies.clone()).unwrap_or_default();
        let mut by_key = DeepMap::with_capacity(kept.len());
        for copy in kept {
            if let Some(c) = cx.w.copy(copy) {
                by_key.insert_first(c.key.clone(), copy);
            }
        }
        let mut order = Vec::with_capacity(entries.len());
        for (key, item, index) in entries {
            match by_key.get(&key) {
                Some(copy) => order.push(*copy),
                None => {
                    let copy = add_copy(cx, g, slot, key, item, index);
                    to_mount.insert(copy);
                    order.push(copy);
                }
            }
        }
        let reordered = cx.w.slot(slot).is_some_and(|s| s.copies != order);
        if reordered {
            // Copies that stay in a new relative order may move things that
            // carry ids; added and removed copies report their own things.
            let moved = cx.w.slot(slot).is_some_and(|s| {
                let old: BTreeSet<CopyId> = s.copies.iter().copied().collect();
                let new: BTreeSet<CopyId> = order.iter().copied().collect();
                !s.copies.iter().filter(|c| new.contains(c)).eq(order.iter().filter(|c| old.contains(c)))
            });
            if let Some(s) = cx.w.slot_mut(slot) {
                s.copies = order;
            }
            bump_structure(cx, g, moved);
        }
        if let Some(s) = cx.w.slot_mut(slot) {
            s.applied_source = source;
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
