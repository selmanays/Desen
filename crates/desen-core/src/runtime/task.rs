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
    pub announcements: Vec<desen_frame::Announcement>,
    /// Follow-up transactions the task ran (07 §3.4).
    pub follow_ups: u32,
}

/// Opens a task and its initial transaction (07 §3.2 item 1).
pub(crate) fn begin(cx: &mut Cx<'_>, g: &mut G, kind: TaskKind, time: f64) {
    cx.w.task_seq += 1;
    cx.w.requests.invoked.clear();
    cx.w.requests.sources.begin_task();
    let time = if !matches!(kind, TaskKind::Clock) && time < cx.w.last_time { cx.w.last_time } else { time };
    cx.w.last_time = cx.w.last_time.max(time);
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
    super::history::begin(cx.w, g, kind);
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
    let mut accessibility_changed = false;
    for id in g.take_stale_eager() {
        let Some(kind) = cx.w.nodes.get(&id).copied() else { continue };
        match kind {
            NodeKind::Mounted { .. } | NodeKind::Source { .. } => {
                mount::input_changed(cx, g, kind);
            }
            NodeKind::DataArguments { cell, .. } => cx.w.requests.sources.changed(cell),
            NodeKind::Test { watcher } => {
                if let Some(w) = cx.w.watcher_mut(watcher) {
                    w.dirty = true;
                }
            }
            NodeKind::Held { thing, leaf } => super::props::release(cx, g, thing, leaf),
            NodeKind::AccessibilityLive { thing } => {
                accessibility_changed |= super::accessibility::changed(cx, thing);
            }
            NodeKind::ImageInput { thing, leaf } => super::images::changed(cx, thing, leaf),
            NodeKind::MediaInput { thing, source } => super::media::changed(cx, thing, source),
            _ => {}
        }
    }
    if accessibility_changed {
        super::accessibility::collected(cx);
    }
    super::props::end_moves(cx, g);
    if !cx.w.visibility_events.is_empty() {
        return true;
    }
    cx.w.requests.sources.pending()
        || super::images::pending(cx)
        || super::media::pending(cx)
        || !cx.w.pending_navigation.is_empty()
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
                cx.w.pending_navigation.clear();
                cx.w.visibility_events.clear();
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
    super::navigation::maintain(cx, g);
    mount::maintain(cx, g);
    super::sources::maintain(cx, g);
    super::dispatch::visibility_changed(cx, g);
    super::images::maintain(cx, g);
    super::media::maintain(cx, g);
    super::dispatch::drain(cx, g);
    transaction::close(cx, g);
}

/// Ends the open task: commits its initial transaction, settles it, then
/// commits persistence (04 §3.4) and hands over its effects.
pub(crate) fn end(cx: &mut Cx<'_>, g: &mut G) -> TaskResult {
    let mut result = end_one(cx, g);
    while let Some(delivery) = super::requests::next(cx.w) {
        super::requests::begin_delivery(cx, g, delivery);
        let follow_up = end_one(cx, g);
        result.effects.extend(follow_up.effects);
        result.announcements.extend(follow_up.announcements);
    }
    // A kept drawing holds no handle the task's states let go when the
    // ledger collects.
    cx.w.let_go_unheld_drawings();
    super::requests::collect(cx, g);
    // Kept drawings fit the engine as the task leaves it, even when no
    // `expand` follows.
    cx.w.fit_drawings(g);
    result
}

fn end_one(cx: &mut Cx<'_>, g: &mut G) -> TaskResult {
    transaction::close(cx, g);
    settle(cx, g);
    super::media::activation(cx);
    loop {
        super::sources::bind_task(cx.w);
        if !super::sources::loads_ready(cx.w) || !start_follow_up(cx) {
            break;
        }
        transaction::open(cx, g);
        super::sources::flush_loads(cx, g);
        transaction::close(cx, g);
        settle(cx, g);
    }
    super::history::end(cx.w, g);
    commit_persistence(cx, g);
    cx.w.renames.clear();
    super::presentation::animation::committed(cx, g);
    super::presentation::clock::committed(cx, g);
    super::presentation::transition::committed(cx, g);
    let announcements = super::accessibility::completed(cx, g);
    match cx.w.task.take() {
        Some(task) => {
            TaskResult { seq: task.seq, effects: task.effects, announcements, follow_ups: task.follow_ups }
        }
        None => TaskResult::default(),
    }
}

/// Writes every persisted state whose stored representation changed
/// since it was last stored or read (04 §3.4), in commit order: before a
/// maintenance transaction and at the task's end.
fn commit_persistence(cx: &mut Cx<'_>, g: &mut G) {
    for i in 0..cx.w.persisted.len() {
        let Some(p) = cx.w.persisted.get(i).cloned() else { continue };
        if !cx.w.is_mounted(p.thing) {
            continue;
        }
        let Ok(value) = cx.read(g, p.cell) else { continue };
        if value.same(&p.stored) {
            continue;
        }
        if let Some(entry) = cx.w.persisted.get_mut(i) {
            entry.stored = value.clone();
        }
        let identity = cx.w.thing_origin(p.thing);
        let blob = match persist::encode_with_assets(&value, &|asset| {
            cx.w.program.persistent_asset_reference(asset)
        }) {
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
            task.effects.push(Effect::StorageWrite { address: p.address, blob });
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
    let cell = Scope {
        cx,
        g,
        site: super::world::Site::Thing(parent, layer),
        event: None,
        tokens: Default::default(),
    }
    .find_var(base);
    let Some(cell) = cell else { return Vec::new() };
    cx.w.renames
        .iter()
        .filter(|r| r.seq > s.renames_seen && r.cell == cell && r.path.get(1..) == path.get(1..))
        .map(|r| (r.from.clone(), r.to.clone()))
        .collect()
}
