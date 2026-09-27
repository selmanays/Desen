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
use crate::value::Value;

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
        ..Txn::default()
    });
}

/// Commits the open transaction, or rolls it back whole when the live
/// state would pass LIVE_CELLS (07 §4.2 item 2, R7206).
pub(crate) fn close(cx: &mut Cx<'_>, g: &mut G) {
    let Some(txn) = cx.w.txn.take() else { return };
    let change = live_change(cx, g, &txn);
    if change.total <= LIVE_CELLS {
        g.commit_savepoint();
        let live = &mut cx.w.live;
        for cell in change.gone {
            live.cells.remove(&cell);
        }
        live.cells.extend(change.counted);
        live.total = change.total;
        live.written.clear();
        commit(cx, g, txn);
    } else {
        g.rollback_savepoint();
        rollback(cx, g, txn);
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
            slot.dirty = old.dirty;
        }
    }
    for (id, old) in txn.copies {
        if let Some(copy) = cx.w.copies.get_mut(id.0 as usize).and_then(Option::as_mut) {
            copy.key = old.key;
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
    cx.w.mount_seq = txn.mount_seq;
    for (cell, value) in txn.kept {
        g.write(cell, value);
    }
    if let Some(task) = cx.w.task.as_mut() {
        task.effects.truncate(txn.effects);
    }
    cx.w.emits.truncate(txn.emits);
    cx.w.renames.truncate(txn.renames);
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
/// counted again.
struct Change {
    total: u64,
    gone: Vec<NodeId>,
    counted: Vec<(NodeId, (u64, Declared))>,
}

fn live_change(cx: &mut Cx<'_>, g: &mut G, txn: &Txn) -> Change {
    let program = cx.w.program.clone();
    let live = &cx.w.live;
    let mut total = live.total;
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
        let params = copy.map_or(&[][..], |c| c.params.as_slice());
        for cell in t.own.locals.iter().chain(&t.template_decls.locals).chain(params) {
            if let Some((count, _)) = live.cells.get(cell) {
                total = total.saturating_sub(*count);
                gone.push(*cell);
            }
        }
    }
    let mut fresh: Vec<(NodeId, Declared)> = Vec::new();
    for r in &txn.born_things {
        if let Some(t) = cx.w.thing(*r) {
            state_cells(&program, cx.w, t, &mut fresh);
        }
    }
    if !live.written.is_empty() {
        let gone: BTreeSet<&NodeId> = gone.iter().collect();
        for cell in &live.written {
            if let Some((count, declared)) = live.cells.get(cell)
                && !gone.contains(cell)
            {
                total = total.saturating_sub(*count);
                fresh.push((*cell, *declared));
            }
        }
    }
    let mut counter = Counter { types: &program.types, texts: BTreeMap::new() };
    let any = Type::Any;
    let mut counted = Vec::with_capacity(fresh.len());
    for (cell, declared) in fresh {
        let ty = declared.ty(&program).unwrap_or(&any);
        let count = cx.read(g, cell).map_or(1, |value| counter.count(&value, ty));
        total = total.saturating_add(count);
        counted.push((cell, (count, declared)));
    }
    Change { total, gone, counted }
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
    for (index, (node, param)) in copy.params.iter().zip(declared).enumerate() {
        if mount::own_bind_cell(program, slot.def, param) {
            out.push((*node, Declared::Param(owner, index)));
        }
    }
}

/// Texts at least this long are counted once per count.
const SHARED_TEXT: usize = 256;

/// Counts cells (07 §16): a scalar is 1 cell, a text 1 plus its code
/// points, a list, record or map 1 plus its elements' cells, and a map's
/// keys count as texts. The declared type tells a map from a record; a
/// record in an `any` counts as a map. A count stops past LIVE_CELLS.
struct Counter<'a> {
    types: &'a ProgramTypes,
    /// Code point counts of the long texts counted so far, by address: the
    /// values are alive and immutable while one count runs.
    texts: BTreeMap<usize, u64>,
}

impl Counter<'_> {
    fn count(&mut self, value: &Value, ty: &Type) -> u64 {
        let any = Type::Any;
        let mut cells: u64 = 1;
        match value {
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
                    let (key_cells, field_ty) = match &shape {
                        Type::Record(fields) => {
                            (0, fields.iter().find(|f| f.name == *key).map_or(&any, |f| &f.ty))
                        }
                        Type::Map(element) => (self.text(key), &**element),
                        _ => (self.text(key), &any),
                    };
                    cells = cells.saturating_add(key_cells).saturating_add(self.count(field, field_ty));
                    if cells > LIVE_CELLS {
                        break;
                    }
                }
            }
            // A document node counts as its field record (08 §2.3–§2.6).
            Value::Expr(_) => {
                if let Some(node) = value.as_node() {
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

    fn text(&mut self, text: &Rc<str>) -> u64 {
        if text.len() < SHARED_TEXT {
            return 1 + text.chars().count() as u64;
        }
        let address = Rc::as_ptr(text).cast::<u8>() as usize;
        *self.texts.entry(address).or_insert_with(|| 1 + text.chars().count() as u64)
    }

    /// The container type `ty` gives `value`: named types unfolded, and of
    /// a union the first member of the value's kind.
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
