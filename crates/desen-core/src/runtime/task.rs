//! Tasks (spec 07 §3–§4): the initial transaction, the settle loop of
//! check points, maintenance and watcher rounds, the follow-up transaction
//! budget, and the effects a task delivers at its end.

use super::mount;
use super::persist;
use super::scope::{Cx, Scope};
use super::transaction;
use super::watch;
use super::world::{Effect, G, NodeKind, SlotId, Task, TaskKind};
use crate::value::Value;

/// FOLLOW_UP_TRANSACTIONS (07 §16).
pub(crate) const FOLLOW_UP_TRANSACTIONS: u32 = 100;

/// What a task produced.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TaskResult {
    /// The task's sequence number: launch is 1 (10 §5.1 item 2).
    pub seq: u64,
    /// Effects in commit order (07 §3.2 item 3).
    pub effects: Vec<Effect>,
    /// Follow-up transactions the task ran (07 §3.4).
    pub follow_ups: u32,
}

/// Opens a task and its initial transaction (07 §3.2 item 1).
pub(crate) fn begin(cx: &mut Cx<'_>, g: &mut G, kind: TaskKind, time: f64) {
    cx.w.task_seq += 1;
    let time = if time < cx.w.last_time { cx.w.last_time } else { time };
    cx.w.last_time = time;
    cx.w.builtin_depth = 0;
    cx.w.reported.clear();
    cx.w.task = Some(Task {
        seq: cx.w.task_seq,
        time,
        kind,
        follow_ups: 0,
        budget_reported: false,
        effects: Vec::new(),
        steps: 0,
    });
    transaction::open(cx, g);
}

/// Counts a follow-up transaction; false when the budget is spent (R7202
/// once per task).
pub(crate) fn start_follow_up(cx: &mut Cx<'_>) -> bool {
    let Some(task) = cx.w.task.as_mut() else { return true };
    if task.follow_ups >= FOLLOW_UP_TRANSACTIONS {
        if !task.budget_reported {
            task.budget_reported = true;
            cx.w.report(
                "R7202",
                format!(
                    "The task ran {FOLLOW_UP_TRANSACTIONS} follow-up transactions; the rest were dropped."
                ),
                None,
            );
        }
        return false;
    }
    task.follow_ups += 1;
    true
}

/// Marks what the stale eager nodes feed; returns whether a maintenance
/// input changed what the structure shows (07 §3.2 item 2.1, §8.1).
fn collect(cx: &mut Cx<'_>, g: &mut G) -> bool {
    for id in g.take_stale_eager() {
        let Some(kind) = cx.w.nodes.get(&id).copied() else { continue };
        match kind {
            NodeKind::Mounted { .. } | NodeKind::Source { .. } => {
                mount::input_changed(cx, g, kind);
            }
            NodeKind::DataArguments { thing, layer, index } => {
                cx.w.sources.dirty.insert((thing, layer, index));
            }
            NodeKind::Test { watcher } => {
                if let Some(w) = cx.w.watcher_mut(watcher) {
                    w.dirty = true;
                }
            }
            NodeKind::Held { thing, leaf } => super::props::release(cx, g, thing, leaf),
            _ => {}
        }
    }
    super::props::end_moves(cx, g);
    cx.w.sources.dirty.iter().any(|key| cx.w.is_mounted(key.0))
        || cx.w.slots.iter().flatten().any(|s| s.dirty)
        || cx.w.copies.iter().flatten().any(|c| c.dirty)
}

/// Whether a check point would do anything: maintenance or a watcher test
/// to evaluate.
pub(crate) fn pending_work(cx: &mut Cx<'_>, g: &mut G) -> bool {
    collect(cx, g) || cx.w.watchers.iter().flatten().any(|w| w.dirty || w.fresh || w.pending)
}

/// The settle loop (07 §3.2 item 2).
pub(crate) fn settle(cx: &mut Cx<'_>, g: &mut G) {
    loop {
        if collect(cx, g) {
            if !start_follow_up(cx) {
                watch::discard_pending(cx);
                return;
            }
            maintenance(cx, g);
            continue;
        }
        if !watch::check(cx, g) {
            return;
        }
        if !watch::round(cx, g) {
            return;
        }
    }
}

/// A maintenance transaction (07 §8.1). The transactions before it have
/// committed, so the persisted states it may unmount are written first
/// (04 §3.4); only its own writes to them are discarded (07 §8.4 item 4).
pub(crate) fn maintenance(cx: &mut Cx<'_>, g: &mut G) {
    commit_persistence(cx, g);
    transaction::open(cx, g);
    mount::maintain(cx, g);
    super::source::maintain(cx, g);
    super::dispatch::drain(cx, g);
    transaction::close(cx, g);
}

/// Ends the open task: commits its initial transaction, settles it, then
/// commits persistence (04 §3.4) and hands over its effects.
pub(crate) fn end(cx: &mut Cx<'_>, g: &mut G) -> TaskResult {
    let activation = cx.w.task.as_ref().is_some_and(|t| {
        matches!(t.kind, TaskKind::Input { activation: true } | TaskKind::FollowUp { activation: true })
    });
    let mut result = end_one(cx, g);
    while let Some(delivery) = cx.w.handles.deliveries.pop_front() {
        begin(cx, g, TaskKind::FollowUp { activation }, cx.w.last_time);
        super::handle::follow_up(cx, g, delivery);
        let next = end_one(cx, g);
        result.effects.extend(next.effects);
        result.follow_ups += next.follow_ups;
    }
    result
}

fn end_one(cx: &mut Cx<'_>, g: &mut G) -> TaskResult {
    transaction::close(cx, g);
    settle(cx, g);
    commit_persistence(cx, g);
    cx.w.renames.clear();
    cx.w.sources.prune();
    cx.w.handles.prune();
    super::handle::collect(cx, g);
    match cx.w.task.take() {
        Some(task) => {
            let effects = task
                .effects
                .into_iter()
                .filter_map(|effect| match effect {
                    super::world::TaskEffect::Ready(effect) => Some(effect),
                    super::world::TaskEffect::Invoke(id) => {
                        cx.w.report("R7005", format!("The handle h{id} has no committed request."), None);
                        None
                    }
                    super::world::TaskEffect::Discarded => None,
                })
                .collect();
            TaskResult { seq: task.seq, effects, follow_ups: task.follow_ups }
        }
        None => TaskResult::default(),
    }
}

/// Writes every persisted state whose value changed (deep comparison)
/// since it was last stored or read (04 §3.4), in commit order: before a
/// maintenance transaction and at the task's end.
fn commit_persistence(cx: &mut Cx<'_>, g: &mut G) {
    for i in 0..cx.w.persisted.len() {
        let Some(p) = cx.w.persisted.get(i).cloned() else { continue };
        if !cx.w.is_mounted(p.thing) {
            continue;
        }
        let Ok(value) = cx.read(g, p.cell) else { continue };
        if value == p.stored {
            continue;
        }
        if let Some(entry) = cx.w.persisted.get_mut(i) {
            entry.stored = value.clone();
        }
        let identity = cx.w.thing_origin(p.thing);
        let blob = match persist::encode(&value) {
            Ok(blob) => blob.into_bytes(),
            Err(unstorable) => {
                cx.w.report(
                    "R7014",
                    format!("A persisted value holds a {} and cannot be stored.", unstorable.kind),
                    identity,
                );
                continue;
            }
        };
        let old = cx.w.store.get(&p.address).map_or(0, |b| b.len() + persist::ADDRESS_BYTES);
        let total = cx.w.stored_bytes.saturating_sub(old) + persist::ADDRESS_BYTES + blob.len();
        if total > persist::QUOTA {
            cx.w.report(
                "R7207",
                format!(
                    "Storing {} bytes would pass the persistence quota; the stored value was kept.",
                    blob.len()
                ),
                identity,
            );
            continue;
        }
        cx.w.stored_bytes = total;
        cx.w.store.insert(p.address, blob.clone());
        if let Some(task) = cx.w.task.as_mut() {
            task.effects
                .push(super::world::TaskEffect::Ready(Effect::StorageWrite { address: p.address, blob }));
        }
    }
}

/// Key renames recorded this task for the path a slot's source reads
/// (07 §9 item 5) that its copies do not reflect yet: `(from, to)` pairs.
pub(crate) fn renames_for(cx: &mut Cx<'_>, g: &mut G, slot: SlotId) -> Vec<(Value, Value)> {
    if cx.w.renames.is_empty() {
        return Vec::new();
    }
    let program = cx.w.program.clone();
    let Some(s) = cx.w.slot(slot).cloned() else { return Vec::new() };
    let Some(path) = program.def(s.def).and_then(|d| d.repeat.as_ref()).and_then(|r| r.source_path.clone())
    else {
        return Vec::new();
    };
    let Some((parent, layer)) = s.lexical else { return Vec::new() };
    let Some(base) = path.first() else { return Vec::new() };
    let cell = Scope { cx, g, site: super::world::Site::Thing(parent, layer), event: None }.find_var(base);
    let Some(cell) = cell else { return Vec::new() };
    cx.w.renames
        .iter()
        .filter(|r| r.seq > s.renames_seen && r.cell == cell && r.path.get(1..) == path.get(1..))
        .map(|r| (r.from.clone(), r.to.clone()))
        .collect()
}
