//! Transactions (spec 07 §4): a task's initial transaction, each
//! maintenance and each watcher run. Every commit checks the live state
//! limit (§4.2 item 2): past LIVE_CELLS the committing transaction rolls
//! back whole (R7206, §16). A transaction's graph savepoint holds its cell
//! writes; `Txn` (world.rs) holds the rest its rollback restores.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::mount;
use super::scope::Cx;
use super::world::{Buried, Copy, CopyId, Declared, G, ThingRec, Txn, World};
use crate::compile::{Program, ProgramTypes};
use crate::reactive::NodeId;
use crate::types::Type;
use crate::value::{Expr, List, Value};

/// LIVE_CELLS (07 §16).
pub(crate) const LIVE_CELLS: u64 = 100_000_000;

/// Opens a transaction; the one open before it must be closed.
pub(crate) fn open(cx: &mut Cx<'_>, g: &mut G) {
    g.savepoint();
    cx.w.txn = Some(Txn {
        effects: cx.w.task.as_ref().map_or(0, |t| t.effects.len()),
        emits: cx.w.emits.len(),
        renames: cx.w.renames.len(),
        mount_seq: cx.w.mount_seq,
        root: cx.w.root,
        root_slot: cx.w.root_slot,
        destinations: cx.w.destinations.clone(),
        history: cx.w.history.checkpoint(),
        requests: cx.w.requests.checkpoint(),
        timers: cx.w.timers.checkpoint(),
        images: super::images::checkpoint(cx),
        media: super::media::checkpoint(cx),
        ..Txn::default()
    });
}

/// Commits the open transaction, or rolls it back whole when the live
/// state would pass LIVE_CELLS (07 §4.2 item 2, R7206).
pub(crate) fn close(cx: &mut Cx<'_>, g: &mut G) {
    let Some(txn) = cx.w.txn.take() else { return };
    let change = live_change(cx, g, &txn);
    let requests = super::requests::live_change(cx, g, &change.references);
    let sources = super::sources::live_change(cx, g);
    let total = change
        .total
        .saturating_sub(requests.removed)
        .saturating_add(requests.added)
        .saturating_sub(sources.removed)
        .saturating_add(sources.added)
        .saturating_sub(cx.w.live.timers)
        .saturating_add(cx.w.timers.live_cells());
    if total <= LIVE_CELLS {
        g.commit_savepoint();
        let live = &mut cx.w.live;
        for cell in change.gone {
            live.cells.remove(&cell);
            live.handles.remove(&cell);
        }
        live.cells.extend(change.counted);
        for (cell, deltas) in change.handles {
            let handles = live.handles.entry(cell).or_default();
            for (id, delta) in deltas {
                let next = handles.get(&id).copied().unwrap_or(0).saturating_add_signed(delta);
                if next == 0 {
                    handles.remove(&id);
                } else {
                    handles.insert(id, next);
                }
            }
            if handles.is_empty() {
                live.handles.remove(&cell);
            }
        }
        live.total = total;
        live.timers = cx.w.timers.live_cells();
        live.written.clear();
        super::requests::commit_live(cx.w, requests);
        super::sources::commit_live(cx, sources);
        super::images::commit(cx);
        super::media::commit(cx);
        super::requests::commit(cx, g, txn.effects);
        super::navigation::commit(cx.w, txn.effects);
        commit(cx, g, txn);
        super::history::commit(cx.w);
        cx.w.timers.commit();
        // Observe only successful committed source, including watcher rounds.
        super::presentation::animation::committed(cx, g);
        super::presentation::clock::committed(cx, g);
        super::presentation::transition::committed(cx, g);
    } else {
        let data = txn.data;
        let source_data = txn.source_data;
        g.rollback_savepoint();
        rollback(cx, g, txn);
        if let Some(cell) = source_data {
            super::sources::rejected(cx, cell);
        }
        if let Some(id) = data {
            super::requests::reject_result(cx, id);
        }
        cx.w.report(
            "R7206",
            format!(
                "The transaction would hold more than {LIVE_CELLS} cells of live state; it was rolled back."
            ),
            None,
        );
    }
}

/// Frees what the committed transaction unmounted, in unmount order.
fn commit(cx: &mut Cx<'_>, g: &mut G, txn: Txn) {
    for buried in txn.buried {
        match buried {
            Buried::Thing(r, rec) => mount::finish_thing(cx, g, r, *rec),
            Buried::Slot(id, slot) => mount::finish_slot(cx, id, slot),
            Buried::Copy(id, copy) => mount::finish_copy(cx, g, id, copy),
            Buried::Watcher(id, _) => cx.w.release_watcher(id),
        }
    }
}

/// Undoes the rest of a transaction once its cell writes are rolled back:
/// what it created goes, what it unmounted comes back, the slots, copies
/// and identities it changed are as before, and so are its effects, emits
/// and key renames. Values the engine stage and the shell wrote keep their
/// last value.
fn rollback(cx: &mut Cx<'_>, g: &mut G, txn: Txn) {
    cx.w.invalidate_lifecycle_cache();
    // Children were created after their parents.
    for r in txn.born_things.into_iter().rev() {
        mount::drop_thing(cx, g, r);
    }
    for id in txn.born_copies {
        mount::drop_copy(cx, g, id);
    }
    for id in txn.born_slots {
        mount::drop_slot(cx, g, id);
    }
    // What it unmounted comes back with new derived nodes: slots first, as
    // copies read their definitions, and copies before things, as things
    // take their parameters.
    let (mut things, mut slots, mut copies, mut watchers) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for buried in txn.buried {
        match buried {
            Buried::Thing(r, rec) => things.push((r, rec)),
            Buried::Slot(id, slot) => slots.push((id, slot)),
            Buried::Copy(id, copy) => copies.push((id, copy)),
            Buried::Watcher(id, watcher) => watchers.push((id, watcher)),
        }
    }
    for (id, slot) in slots {
        mount::revive_slot(cx, g, id, slot);
    }
    for (id, copy) in copies {
        mount::revive_copy(cx, g, id, copy);
    }
    for (id, watcher) in watchers {
        mount::revive_watcher(cx, g, id, watcher);
    }
    // Slots and copies take back what the transaction changed.
    for (id, old) in txn.slots {
        if let Some(slot) = cx.w.slots.get_mut(id.0 as usize).and_then(Option::as_mut) {
            slot.copies = old.copies;
            slot.applied_source = old.applied_source;
            slot.dirty = old.dirty;
            slot.renames_seen = old.renames_seen;
        }
    }
    for (id, old) in txn.copies {
        if let Some(copy) = cx.w.copies.get_mut(id.0 as usize).and_then(Option::as_mut) {
            copy.key = old.key;
            if copy.item != old.item {
                if let Some(node) = copy.item {
                    g.remove(node);
                }
                copy.item = old.item;
            }
            copy.item_source = old.item_source;
            // A cache first created against this transaction's future source
            // must not survive rollback with that future value. Existing cells
            // are already restored by the graph savepoint.
            if copy.index != old.index {
                if let Some(node) = copy.index {
                    g.remove(node);
                }
                copy.index = old.index;
            }
            copy.index_source = old.index_source;
            copy.thing = old.thing;
            copy.applied = old.applied;
            copy.dirty = old.dirty;
        }
    }
    for (r, rec) in things {
        mount::revive_thing(cx, g, r, *rec);
    }
    for (r, identity) in txn.identities.into_iter().rev() {
        if let Some(t) = cx.w.thing_mut(r) {
            t.identity = identity;
        }
    }
    cx.w.root = txn.root;
    cx.w.root_slot = txn.root_slot;
    cx.w.destinations = txn.destinations;
    cx.w.mount_seq = txn.mount_seq;
    for (cell, value) in txn.kept {
        g.write(cell, value);
    }
    if let Some(task) = cx.w.task.as_mut() {
        task.effects.truncate(txn.effects);
        task.effects.extend(txn.kept_requests.into_iter().map(super::world::Effect::Request));
    }
    cx.w.emits.truncate(txn.emits);
    cx.w.renames.truncate(txn.renames);
    super::history::rollback(cx.w, txn.history);
    cx.w.requests.rollback(g, txn.requests);
    cx.w.timers.rollback(txn.timers);
    super::images::rollback(cx, txn.images);
    super::media::rollback(cx, txn.media);
    cx.w.invalidate_lifecycle_cache();
    cx.w.dirty_parents.full = true;
}

/// A credential update from a physical 2xx response survives rollback
/// of the subscriber/payload, and precedes requests made by that subscriber.
pub(crate) fn keep_request(w: &mut World, request: desen_frame::Request) {
    w.requests.authorization.observe(&request);
    if let Some(txn) = w.txn.as_mut() {
        txn.kept_requests.push(request.clone());
    }
    if let Some(task) = w.task.as_mut() {
        task.effects.push(super::world::Effect::Request(request));
    }
}

/// Writes a value the engine stage or the shell reports (a readout, an
/// engine-held bind value, the layout epoch, the environment): the open
/// transaction writes it again if it rolls back.
pub(crate) fn write_kept(w: &mut World, g: &mut G, cell: NodeId, value: Value) -> bool {
    if let Some(txn) = w.txn.as_mut() {
        txn.kept.push((cell, value.clone()));
    }
    g.write(cell, value)
}

/// The live state a transaction would commit (07 §16): the tally without
/// the state of the things it unmounted, with the state of the things it
/// mounted, and with the state cells written since the last commit
/// counted again. A written cell's count changes by what its value does
/// not share with the value last counted.
struct Change {
    total: u64,
    gone: Vec<NodeId>,
    counted: Vec<(NodeId, (u64, Declared))>,
    handles: Vec<(NodeId, BTreeMap<u64, i64>)>,
    references: BTreeMap<u64, i64>,
}

fn live_change(cx: &mut Cx<'_>, g: &mut G, txn: &Txn) -> Change {
    let program = cx.w.program.clone();
    let live = &cx.w.live;
    let mut total = live.total;
    let mut references = BTreeMap::new();
    let buried_copies: BTreeMap<CopyId, &Copy> = txn
        .buried
        .iter()
        .filter_map(|b| match b {
            Buried::Copy(id, copy) => Some((*id, copy)),
            _ => None,
        })
        .collect();
    // A cell belongs to one thing, so none is here twice.
    let mut gone = Vec::new();
    for buried in &txn.buried {
        let Buried::Thing(_, t) = buried else { continue };
        let copy = cx.w.copy(t.copy).or_else(|| buried_copies.get(&t.copy).copied());
        let params = copy.into_iter().flat_map(|copy| copy.params.values());
        for cell in t.own.locals.iter().chain(&t.template_decls.locals).chain(params) {
            if let Some((count, _)) = live.cells.get(cell) {
                total = total.saturating_sub(*count);
                gone.push(*cell);
                if let Some(handles) = live.handles.get(cell) {
                    for (id, count) in handles {
                        *references.entry(*id).or_insert(0) -= *count as i64;
                    }
                }
            }
        }
    }
    let mut fresh: Vec<(NodeId, Declared)> = Vec::new();
    for r in &txn.born_things {
        if let Some(t) = cx.w.thing(*r) {
            state_cells(&program, cx.w, t, &mut fresh);
        }
    }
    let mut rewritten: Vec<(NodeId, u64, Declared, Value)> = Vec::new();
    if !live.written.is_empty() {
        let gone: BTreeSet<&NodeId> = gone.iter().collect();
        for (cell, before) in &live.written {
            if let Some((count, declared)) = live.cells.get(cell)
                && !gone.contains(cell)
            {
                total = total.saturating_sub(*count);
                rewritten.push((*cell, *count, *declared, before.clone()));
            }
        }
    }
    let mut counter = Counter::new(&program.types);
    let any = Type::Any;
    let mut counted = Vec::with_capacity(fresh.len() + rewritten.len());
    let mut handles = Vec::new();
    for (cell, declared) in fresh {
        let ty = declared.ty(&program).unwrap_or(&any);
        counter.handles.clear();
        let count = cx.read(g, cell).map_or(1, |value| counter.count(&value, ty));
        total = total.saturating_add(count);
        counted.push((cell, (count, declared)));
        if !counter.handles.is_empty() {
            merge_references(&mut references, &counter.handles);
            handles.push((cell, std::mem::take(&mut counter.handles)));
        }
    }
    // The old values stay alive while counting, as the text cache needs.
    for (cell, count, declared, before) in &rewritten {
        let ty = declared.ty(&program).unwrap_or(&any);
        counter.handles.clear();
        let count = cx.read(g, *cell).map_or(1, |value| counter.recount(*count, before, &value, ty));
        total = total.saturating_add(count);
        counted.push((*cell, (count, *declared)));
        counter.handles.retain(|_, delta| *delta != 0);
        if !counter.handles.is_empty() {
            merge_references(&mut references, &counter.handles);
            handles.push((*cell, std::mem::take(&mut counter.handles)));
        }
    }
    references.retain(|_, delta| *delta != 0);
    Change { total, gone, counted, handles, references }
}

fn merge_references(target: &mut BTreeMap<u64, i64>, changes: &BTreeMap<u64, i64>) {
    for (id, delta) in changes {
        *target.entry(*id).or_insert(0) += delta;
    }
}

/// A mounted thing's state cells and where their types are declared: its
/// layers' `state.local` cells and its copy's own `bind` cells (03 §4.3
/// item 7).
fn state_cells(program: &Program, w: &World, t: &ThingRec, out: &mut Vec<(NodeId, Declared)>) {
    for (def, nodes) in [(Some(t.def), &t.own), (t.template, &t.template_decls)] {
        if let Some(def) = def {
            out.extend(nodes.locals.iter().enumerate().map(|(i, cell)| (*cell, Declared::Local(def, i))));
        }
    }
    let Some(copy) = w.copy(t.copy) else { return };
    let Some(slot) = w.slot(copy.slot) else { return };
    let Some(owner) = mount::params_def(program, slot.def, slot.parent.is_none()) else { return };
    let declared = program.def(owner).map_or(&[][..], |d| d.layer.params.as_slice());
    for (&index, node) in &copy.params {
        let Some(param) = declared.get(index) else { continue };
        if mount::own_bind_cell(program, slot.def, param) {
            out.push((*node, Declared::Param(owner, index)));
        }
    }
}

/// Texts at least this long are counted once per count.
const SHARED_TEXT: usize = 256;

#[cfg(test)]
thread_local! {
    static COUNT_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static NODE_PROJECTIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static NODE_COMPARISONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Counts cells (07 §16): a scalar is 1 cell, a text 1 plus its code
/// points, a list, record or map 1 plus its elements' cells, and a map's
/// keys count as texts. The declared type tells a map from a record; a
/// record in an `any` counts as a map. A count stops past LIVE_CELLS.
struct Counter<'a> {
    types: &'a ProgramTypes,
    /// Code point counts of the long texts counted so far, by address: the
    /// values are alive and immutable while one count runs.
    texts: BTreeMap<usize, u64>,
    /// The cells of the new parts and of the gone parts of the value being
    /// recounted.
    added: u64,
    removed: u64,
    /// Handle occurrences gained or lost in the counted parts.
    handles: BTreeMap<u64, i64>,
    direction: i64,
}

impl Counter<'_> {
    fn new(types: &ProgramTypes) -> Counter<'_> {
        Counter {
            types,
            texts: BTreeMap::new(),
            added: 0,
            removed: 0,
            handles: BTreeMap::new(),
            direction: 1,
        }
    }

    fn count(&mut self, value: &Value, ty: &Type) -> u64 {
        #[cfg(test)]
        COUNT_VISITS.with(|n| n.set(n.get() + 1));
        let any = Type::Any;
        let mut cells: u64 = 1;
        match value {
            Value::Handle(handle) => *self.handles.entry(handle.id()).or_insert(0) += self.direction,
            Value::Text(text) => return self.text(text),
            Value::List(items) => {
                let shape = self.shape(ty, value);
                let element = match &shape {
                    Type::List(element) => element,
                    _ => &any,
                };
                for item in items.iter() {
                    cells = cells.saturating_add(self.count(item, element));
                    if cells > LIVE_CELLS {
                        break;
                    }
                }
            }
            Value::Record(record) => {
                let shape = self.shape(ty, value);
                for (key, field) in record.iter() {
                    let key_cells = self.key_cells(&shape, key);
                    let field_ty = field_type(&shape, key);
                    cells = cells.saturating_add(key_cells).saturating_add(self.count(field, field_ty));
                    if cells > LIVE_CELLS {
                        break;
                    }
                }
            }
            // A document node counts as its field record (08 §2.3–§2.6).
            Value::Expr(_) => {
                if let Some(node) = value.as_node() {
                    #[cfg(test)]
                    NODE_PROJECTIONS.with(|n| n.set(n.get() + 1));
                    for (_, field) in crate::eval::node_map::node_fields(node).iter() {
                        cells = cells.saturating_add(self.count(field, &any));
                        if cells > LIVE_CELLS {
                            break;
                        }
                    }
                }
            }
            _ => {}
        }
        cells
    }

    /// The count of `new`, whose cell held `old` of `count` cells when it
    /// was last counted: `count` less the gone parts plus the new ones.
    /// Parts `new` shares with `old` hold the same cells, so a write to one
    /// item of a long list counts that item. The new parts stop being
    /// counted past LIVE_CELLS, and then so is the result.
    fn recount(&mut self, count: u64, old: &Value, new: &Value, ty: &Type) -> u64 {
        self.added = 0;
        self.removed = 0;
        self.change(old, new, ty);
        count.saturating_sub(self.removed).saturating_add(self.added)
    }

    /// Adds up the cells that differ between an old and a new value of one
    /// type: whole parts where they differ in kind, else a list's items by
    /// position and a record's fields by key, skipping shared parts.
    fn change(&mut self, old: &Value, new: &Value, ty: &Type) {
        self.change_inner(old, new, ty, false);
    }

    fn change_inner(&mut self, old: &Value, new: &Value, ty: &Type, nodes_compared: bool) {
        if self.added > LIVE_CELLS {
            return;
        }
        let any = Type::Any;
        match (old, new) {
            (Value::List(a), Value::List(b)) if List::ptr_eq(a, b) => {}
            (Value::Record(a), Value::Record(b)) if Rc::ptr_eq(a, b) => {}
            (Value::Text(a), Value::Text(b)) if Rc::ptr_eq(a, b) => {}
            (Value::Expr(a), Value::Expr(b)) if Expr::ptr_eq(a, b) => {}
            (Value::Handle(a), Value::Handle(b)) if a == b => {}
            (Value::List(a), Value::List(b)) => {
                let shape = self.shape(ty, new);
                let element = match &shape {
                    Type::List(element) => element,
                    _ => &any,
                };
                let common = a.len().min(b.len());
                for (item, was) in b.iter().zip(a.iter()) {
                    self.change_inner(was, item, element, nodes_compared);
                }
                for was in &a[common..] {
                    let cells = self.remove(was, element);
                    self.removed = self.removed.saturating_add(cells);
                }
                for item in &b[common..] {
                    self.add(item, element);
                }
            }
            (Value::Record(a), Value::Record(b)) => {
                let shape = self.shape(ty, new);
                for (key, field) in b.iter() {
                    let field_ty = field_type(&shape, key);
                    match a.get(key) {
                        Some(was) => self.change_inner(was, field, field_ty, nodes_compared),
                        None => {
                            let key_cells = self.key_cells(&shape, key);
                            self.added = self.added.saturating_add(key_cells);
                            self.add(field, field_ty);
                        }
                    }
                }
                for (key, was) in a.iter().filter(|(key, _)| b.get(key).is_none()) {
                    let cells =
                        self.key_cells(&shape, key).saturating_add(self.remove(was, field_type(&shape, key)));
                    self.removed = self.removed.saturating_add(cells);
                }
            }
            (Value::Expr(a), Value::Expr(b)) => {
                // Equal nodes have the same cell count without shared
                // storage. Try whole-subtree equality once so an unequal
                // result does not repeat that search at each depth.
                if !nodes_compared {
                    #[cfg(test)]
                    NODE_COMPARISONS.with(|n| n.set(n.get() + 1));
                    if a == b {
                        return;
                    }
                }
                // Nodes count as field records (08 §2.3–§2.6). Diff their
                // fields too, so a changed node keeps its shared subtrees.
                #[cfg(test)]
                NODE_PROJECTIONS.with(|n| n.set(n.get() + 2));
                let a = crate::eval::node_map::node_fields(a);
                let b = crate::eval::node_map::node_fields(b);
                for (key, field) in b.iter() {
                    match a.get(key) {
                        Some(was) => self.change_inner(was, field, &any, true),
                        None => self.add(field, &any),
                    }
                }
                for (_, was) in a.iter().filter(|(key, _)| b.get(key).is_none()) {
                    let cells = self.remove(was, &any);
                    self.removed = self.removed.saturating_add(cells);
                }
            }
            _ => {
                let cells = self.remove(old, ty);
                self.removed = self.removed.saturating_add(cells);
                self.add(new, ty);
            }
        }
    }

    fn add(&mut self, value: &Value, ty: &Type) {
        if self.added <= LIVE_CELLS {
            let cells = self.count(value, ty);
            self.added = self.added.saturating_add(cells);
        }
    }

    fn remove(&mut self, value: &Value, ty: &Type) -> u64 {
        self.direction = -1;
        let cells = self.count(value, ty);
        self.direction = 1;
        cells
    }

    /// The cells of a field's key: none in a record, a text's in a map.
    fn key_cells(&mut self, shape: &Type, key: &Rc<str>) -> u64 {
        match shape {
            Type::Record(_) => 0,
            _ => self.text(key),
        }
    }

    fn text(&mut self, text: &Rc<str>) -> u64 {
        if text.len() < SHARED_TEXT {
            return 1 + text.chars().count() as u64;
        }
        let address = Rc::as_ptr(text).cast::<u8>() as usize;
        *self.texts.entry(address).or_insert_with(|| 1 + text.chars().count() as u64)
    }

    /// The container type `ty` gives `value`: named types unfolded, and of
    /// a union the first member of the value's kind. Values of one kind
    /// take the same shape.
    fn shape(&self, ty: &Type, value: &Value) -> Type {
        let fits = |member: &Type| match value {
            Value::List(_) => matches!(member, Type::List(_)),
            Value::Record(_) => matches!(member, Type::Record(_) | Type::Map(_)),
            _ => false,
        };
        match self.types.unfold(&ty.non_optional()) {
            Type::Union(members) => {
                members.iter().map(|m| self.types.unfold(&m.non_optional())).find(fits).unwrap_or(Type::Any)
            }
            other => other,
        }
    }
}

/// Counts an externally delivered value with the same rules as state.
pub(crate) fn count_value(types: &ProgramTypes, value: &Value, ty: &Type) -> u64 {
    Counter::new(types).count(value, ty)
}

/// The type of a field under a record's shape: its declared type in a
/// record, the element type in a map, else `any`.
fn field_type<'t>(shape: &'t Type, key: &str) -> &'t Type {
    const ANY: &Type = &Type::Any;
    match shape {
        Type::Record(fields) => fields.iter().find(|f| &*f.name == key).map_or(ANY, |f| &f.ty),
        Type::Map(element) => element,
        _ => ANY,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::NoCompute;
    use crate::runtime::tests::{Harness, package};
    use crate::runtime::world::Payload;
    use std::cell::Cell;

    #[test]
    fn changed_nodes_keep_shared_subtrees_out_of_live_cell_recounts() {
        use crate::syntax::node::{Node, expr};
        let shared = expr(Node::List { items: vec![Value::Number(1.0); 200] });
        let mut items = vec![shared; 256];
        let old = expr(Node::List { items: items.clone() });
        items[128] = expr(Node::List { items: vec![Value::Number(2.0)] });
        let new = expr(Node::List { items });
        let program = Program::new(&package("s", &[("screens/s.dsn", "thing s\n")])).unwrap();
        let mut counter = Counter::new(&program.types);
        let before = counter.count(&old, &Type::Any);
        COUNT_VISITS.with(|n| n.set(0));
        let counted = counter.recount(before, &old, &new, &Type::Any);
        let visits = COUNT_VISITS.with(Cell::get);
        assert_eq!(counted, counter.count(&new, &Type::Any));
        assert!(visits < 500, "a changed node recounted {visits} values");
    }

    #[test]
    fn handle_reference_recounts_visit_only_changed_parts() {
        use crate::value::HandleRef;

        let program = Program::new(&package("s", &[("screens/s.dsn", "thing s\n")])).unwrap();
        let handle = HandleRef::new(1, Type::File, Rc::new(std::cell::RefCell::new(BTreeSet::new())));
        let mut items = vec![Value::list(vec![Value::Handle(handle.clone()); 200]); 256];
        let old = Value::list(items.clone());
        items[128] = Value::list(vec![Value::Handle(handle.clone()); 199]);
        let new = Value::list(items);
        let mut counter = Counter::new(&program.types);
        let before = counter.count(&old, &Type::Any);
        assert_eq!(counter.handles, BTreeMap::from([(1, 51_200)]));
        counter.handles.clear();
        COUNT_VISITS.with(|n| n.set(0));
        let after = counter.recount(before, &old, &new, &Type::Any);
        assert_eq!(after, before - 1);
        assert_eq!(counter.handles, BTreeMap::from([(1, -1)]));
        assert!(COUNT_VISITS.with(Cell::get) < 500, "shared handle lists are not scanned again");
    }

    #[test]
    fn aliases_share_one_handle_result_and_copied_state_counts_it_again() {
        use desen_frame::message::{DataPart, DataReply, File, ReplyValue};

        let source = "thing s\n  interaction.pointer.click: set $h = invoke system.directory.open()\n  interaction.pointer.double-click: if $h != none then set $aliases = [$h, $h]\n  interaction.pointer.context: [set $h = none, set $aliases = []]\n  state.local: { $h: handle<map<file>>?, $aliases: list<handle<map<file>>> = [], $copy: map<file> = {} }\n\n  thing copy\n    interaction.pointer.click: [stop, set $copy = $h.result ?? {}]\n\n  thing clear\n    interaction.pointer.click: [stop, set $copy = {}]\n";
        let mut h = Harness::launch(&package("s", &[("screens/s.dsn", source)]));
        let s = h.find("screens/s.dsn#s");
        let baseline = h.rt.w.live.total;
        h.click(s);
        assert_eq!(h.rt.w.live.total, baseline + 2, "pending result and last are none scalars");
        h.rt.data_task(
            &mut *h.host,
            2000.0,
            &DataReply {
                request: 1,
                part: DataPart::End {
                    value: ReplyValue::Record(vec![(
                        "one.dsn".into(),
                        ReplyValue::File(File {
                            reference: 1,
                            name: "one.dsn".into(),
                            mime_type: "text/plain".into(),
                            size: 0,
                            bytes: Some(Vec::new()),
                        }),
                    )]),
                },
            },
        );
        assert_eq!(h.rt.w.live.total, baseline + 11, "the file map is ten cells, last is one");
        h.fire(s, "interaction.pointer.double-click", Payload::none());
        assert_eq!(h.rt.w.live.total, baseline + 13, "two aliases add their scalar references");
        let copy = h.find("screens/s.dsn#s/copy");
        h.click(copy);
        assert_eq!(h.rt.w.live.total, baseline + 22, "copying the result into state counts its map again");
        h.fire(s, "interaction.pointer.context", Payload::none());
        assert_eq!(
            h.rt.w.live.total,
            baseline + 9,
            "forgetting the final alias frees the handle contribution"
        );
        assert!(h.rt.w.live.handles.is_empty());
        let clear = h.find("screens/s.dsn#s/clear");
        h.click(clear);
        assert_eq!(h.rt.w.live.total, baseline);
        assert!(h.diagnostics().is_empty());
    }

    #[test]
    fn a_response_handler_can_forget_its_handle_before_the_commit_is_counted() {
        use desen_frame::message::{DataPart, DataReply, File, ReplyValue};

        let source = "thing s\n  interaction.pointer.click: set $h = invoke system.file.open()\n  network.response($h): set $h = none\n  state.local: { $h: handle<list<file>>? }\n";
        let mut h = Harness::launch(&package("s", &[("screens/s.dsn", source)]));
        let s = h.find("screens/s.dsn#s");
        let baseline = h.rt.w.live.total;
        h.click(s);
        h.rt.data_task(
            &mut *h.host,
            2000.0,
            &DataReply {
                request: 1,
                part: DataPart::End {
                    value: ReplyValue::List(vec![ReplyValue::File(File {
                        reference: 1,
                        name: "one.dsn".into(),
                        mime_type: "text/plain".into(),
                        size: 0,
                        bytes: Some(Vec::new()),
                    })]),
                },
            },
        );
        assert_eq!(h.rt.w.live.total, baseline);
        assert!(h.rt.w.live.handles.is_empty());
        assert!(h.diagnostics().is_empty());
    }

    #[test]
    fn equal_unshared_nodes_keep_their_live_cell_counts_without_projection() {
        use crate::syntax::node::{Node, expr};
        use crate::value::Record;

        fn nested(reverse: bool) -> Value {
            let number = if reverse { Value::Length { px: 2.0, pct: 0.0 } } else { Value::Number(2.0) };
            let mut fields = vec![
                (Rc::from("number"), number),
                (Rc::from("text"), Value::text("İstanbul")),
                (Rc::from("length"), Value::length(4.0, 25.0).unwrap()),
            ];
            if reverse {
                fields.reverse();
            }
            let record = Value::record(fields.into_iter().collect::<Record>());
            expr(Node::Call {
                function: Rc::from("concat"),
                args: vec![expr(Node::List {
                    items: vec![
                        expr(Node::Record { entries: vec![(Rc::from("value"), record)] }),
                        Value::None,
                        Value::Boolean(true),
                    ],
                })],
            })
        }

        let program = Program::new(&package("s", &[("screens/s.dsn", "thing s\n")])).unwrap();
        let mut counter = Counter::new(&program.types);
        let equal = [
            (expr(Node::Var { name: Rc::from("x") }), expr(Node::Var { name: Rc::from("x") })),
            (nested(false), nested(true)),
        ];
        for (old, new) in &equal {
            let (Value::Expr(a), Value::Expr(b)) = (old, new) else { panic!() };
            assert!(!Expr::ptr_eq(a, b));
            assert_eq!(old, new);
            let before = counter.count(old, &Type::Any);
            let expected = counter.count(new, &Type::Any);
            assert_eq!(before, expected);
            NODE_PROJECTIONS.with(|n| n.set(0));
            NODE_COMPARISONS.with(|n| n.set(0));
            COUNT_VISITS.with(|n| n.set(0));
            assert_eq!(counter.recount(before, old, new, &Type::Any), expected);
            assert_eq!(NODE_PROJECTIONS.with(Cell::get), 0, "equal nodes need no field records");
            assert_eq!(NODE_COMPARISONS.with(Cell::get), 1);
            assert_eq!(COUNT_VISITS.with(Cell::get), 0, "equal nodes need no cell recount");
        }

        let changed = [
            (expr(Node::Var { name: Rc::from("x") }), expr(Node::Var { name: Rc::from("longer") })),
            (nested(false), expr(Node::List { items: vec![Value::text("different")] })),
            (
                expr(Node::Record {
                    entries: vec![(Rc::from("a"), Value::Number(1.0)), (Rc::from("b"), Value::None)],
                }),
                expr(Node::Record {
                    entries: vec![(Rc::from("b"), Value::None), (Rc::from("a"), Value::Number(1.0))],
                }),
            ),
        ];
        for (old, new) in &changed {
            assert_ne!(old, new);
            let before = counter.count(old, &Type::Any);
            let expected = counter.count(new, &Type::Any);
            assert_eq!(counter.recount(before, old, new, &Type::Any), expected);
        }

        // The structural comparison of an unequal node must not repeat
        // through the lists and records between its descendant nodes.
        let chain = |text: &str| {
            (0..24).fold(Value::text(text), |child, _| {
                expr(Node::Record { entries: vec![(Rc::from("child"), Value::list(vec![child]))] })
            })
        };
        let old = chain("before");
        let new = chain("after");
        let before = counter.count(&old, &Type::Any);
        let expected = counter.count(&new, &Type::Any);
        NODE_COMPARISONS.with(|n| n.set(0));
        assert_eq!(counter.recount(before, &old, &new, &Type::Any), expected);
        assert_eq!(NODE_COMPARISONS.with(Cell::get), 1, "an unequal subtree is compared once");

        // Independent nodes within an ordinary container each get their
        // own comparison, rather than inheriting another node's result.
        let old = Value::list(equal.iter().map(|(old, _)| old.clone()).collect::<Vec<_>>());
        let new = Value::list(equal.iter().map(|(_, new)| new.clone()).collect::<Vec<_>>());
        let before = counter.count(&old, &Type::Any);
        let expected = counter.count(&new, &Type::Any);
        NODE_COMPARISONS.with(|n| n.set(0));
        NODE_PROJECTIONS.with(|n| n.set(0));
        assert_eq!(counter.recount(before, &old, &new, &Type::Any), expected);
        assert_eq!(NODE_COMPARISONS.with(Cell::get), equal.len());
        assert_eq!(NODE_PROJECTIONS.with(Cell::get), 0);

        // Shared text keeps the boundary fixture small. Its count still
        // includes every occurrence, and one additional scalar exceeds it.
        let text = Value::text(&"x".repeat(1 << 20));
        let text_cells = counter.count(&text, &Type::Any);
        let mut items = vec![text; (LIVE_CELLS / text_cells) as usize];
        let base = expr(Node::List { items: items.clone() });
        let remaining = LIVE_CELLS - counter.count(&base, &Type::Any);
        items.push(Value::text(&"x".repeat((remaining - 1) as usize)));
        let old = expr(Node::List { items: items.clone() });
        let equal = expr(Node::List { items: items.clone() });
        assert_eq!(counter.count(&old, &Type::Any), LIVE_CELLS);
        assert_eq!(counter.recount(LIVE_CELLS, &old, &equal, &Type::Any), LIVE_CELLS);
        items.push(Value::Boolean(false));
        let over = expr(Node::List { items });
        let expected = counter.count(&over, &Type::Any);
        assert_eq!(expected, LIVE_CELLS + 1);
        assert_eq!(counter.recount(LIVE_CELLS, &equal, &over, &Type::Any), expected);
    }

    /// The tally holds exactly the state cells of the mounted things, each
    /// with the count a count from scratch gives its value.
    fn assert_tally_is_exact(h: &mut Harness) {
        let program = h.rt.w.program.clone();
        let mut cells = Vec::new();
        for r in h.rt.w.pre_order() {
            if let Some(t) = h.rt.w.thing(r) {
                state_cells(&program, &h.rt.w, t, &mut cells);
            }
        }
        let tallied: Vec<NodeId> = h.rt.w.live.cells.keys().copied().collect();
        let mut mounted: Vec<NodeId> = cells.iter().map(|(cell, _)| *cell).collect();
        mounted.sort();
        assert_eq!(tallied, mounted, "the tally counts the mounted state cells");
        let mut counter = Counter::new(&program.types);
        let mut total = 0;
        for (cell, (count, declared)) in h.rt.w.live.cells.clone() {
            let value = h.rt.g.read(cell, &mut NoCompute).unwrap_or(Value::None);
            let ty = declared.ty(&program).cloned().unwrap_or(Type::Any);
            assert_eq!(count, counter.count(&value, &ty), "the count of {cell}");
            total += count;
        }
        assert_eq!(h.rt.w.live.total, total);
        assert!(h.rt.w.live.written.is_empty());
    }

    /// 07 §16: counting only what a write changed gives the tally a count
    /// from scratch gives, whatever the write shares with the old value.
    #[test]
    fn a_written_cell_is_counted_by_what_changed() {
        let package = package(
            "s",
            &[
                (
                    "types.dsn",
                    "type Item key id\n  id: text\n  title: text\n  tags: map<number>\n  extra: any\n",
                ),
                (
                    "screens/s.dsn",
                    "thing s\n  state.local: {\n    $n = 0,\n    \
                     $items: list<Item> = map(range(40), $i -> { id: \"i{$i}\", title: \"Item {$i}\", \
                     tags: { a: $i, b: 2 }, extra: [$i, \"x\"] }),\n    \
                     $loose: any = { k: [1, 2, { deep: \"t\" }], m: { z: \"zz\" } },\n    \
                     $words: map<text> = { one: \"1\" },\n    $text = \"hello\",\n  }\n\n  \
                     thing edit\n    interaction.pointer.click: [\n      \
                     set $items[3].title = \"edited {$n} ü\",\n      increment $n,\n    ]\n\n  \
                     thing insert\n    interaction.pointer.click: [\n      \
                     add { id: \"n{$n}\", title: \"new\", tags: {}, extra: none } to $items at 2,\n      \
                     increment $n,\n    ]\n\n  \
                     thing drop\n    interaction.pointer.click: remove $items[5] from $items\n\n  \
                     thing tag\n    interaction.pointer.click: set $items[7].tags = { a: 1, c: 30, dd: 4 }\n\n  \
                     thing extra\n    interaction.pointer.click: set $items[8].extra = { list: [1, \"two\"] }\n\n  \
                     thing loose\n    interaction.pointer.click: set $loose = { k: [1, 2, 3, \"four\"], n: $n }\n\n  \
                     thing wrap\n    interaction.pointer.click: set $loose = [$loose, \"wrapped\"]\n\n  \
                     thing words\n    interaction.pointer.click: [\n      \
                     set $words = { one: \"uno\", two: \"dos\" },\n      set $text = \"{$text}!\",\n    ]\n\n  \
                     thing turn\n    interaction.pointer.click: set $items = reverse($items)\n\n  \
                     thing cut\n    interaction.pointer.click: set $items = slice($items, 0, 10)\n\n  \
                     thing row\n    state.local: { $seen = $item.title }\n    \
                     structure.each: $items as $item\n",
                ),
            ],
        );
        let mut h = Harness::launch(&package);
        assert_tally_is_exact(&mut h);
        let steps =
            ["edit", "insert", "drop", "tag", "extra", "loose", "wrap", "words", "turn", "edit", "cut"];
        for step in steps.into_iter().chain(steps) {
            let thing = h.find(&format!("screens/s.dsn#s/{step}"));
            h.click(thing);
            assert!(h.diagnostics().is_empty(), "{step}");
            assert_tally_is_exact(&mut h);
        }
        let s = h.find("screens/s.dsn#s");
        assert_eq!(h.state(s, "n"), Value::Number(6.0));
        assert!(matches!(h.state(s, "items"), Value::List(items) if items.len() == 10));
        assert_eq!(h.rt.children(s).len(), 10 + 10, "ten controls and ten rows");
    }

    /// 07 §4.2 item 2, §16: a write that shares all but one item with the
    /// old list is still held to LIVE_CELLS exactly: one item more than the
    /// limit allows rolls back, and fits once another item shrinks.
    #[test]
    fn the_limit_holds_exactly_for_a_change_to_one_item() {
        let grow = vec!["set $t = \"{$t}{$t}\""; 20].join(",\n    ");
        let many = format!("[{}]", vec!["$t"; 94].join(", "));
        let package = package(
            "s",
            &[(
                "screens/s.dsn",
                &format!(
                    "thing s\n  interaction.pointer.click: [\n    {grow},\n    set $m = {many},\n  ]\n  \
                     interaction.pointer.double-click: add $t to $m\n  \
                     interaction.pointer.context: set $m[0] = \"x\"\n  \
                     state.local: {{ $t = \"x\", $m: list<text> = [] }}\n"
                ),
            )],
        );
        let mut h = Harness::launch(&package);
        let s = h.find("screens/s.dsn#s");
        let items = |h: &mut Harness| match h.state(s, "m") {
            Value::List(items) => items.len(),
            other => panic!("{other:?}"),
        };
        // $t is 2^20 + 1 cells, and $m 1 + 94 (2^20 + 1): 99,614,816.
        h.click(s);
        assert!(h.diagnostics().is_empty());
        assert_eq!(h.rt.w.live.total, 99_614_816);
        // One more item is 100,663,393 cells.
        h.fire(s, "interaction.pointer.double-click", Payload::none());
        let codes: Vec<String> = h.diagnostics().iter().map(|d| d[..5].to_string()).collect();
        assert_eq!(codes, ["R7206"]);
        assert_eq!(items(&mut h), 94);
        assert_eq!(h.rt.w.live.total, 99_614_816);
        h.fire(s, "interaction.pointer.context", Payload::none());
        assert_eq!(h.rt.w.live.total, 99_614_816 - 1_048_577 + 2);
        h.fire(s, "interaction.pointer.double-click", Payload::none());
        assert!(h.diagnostics().is_empty());
        assert_eq!(items(&mut h), 95);
        assert_eq!(h.rt.w.live.total, 99_614_816 + 2);
        assert_tally_is_exact(&mut h);
    }
}

#[cfg(test)]
#[path = "transaction/media_tests.rs"]
mod media_tests;
