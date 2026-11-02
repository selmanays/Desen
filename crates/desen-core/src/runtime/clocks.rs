//! Reactive stepped clocks (05 §15.6, 07 §3.5 and §5.6).

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::world::{Payload, Site};
use crate::base::bytes::Count;
use crate::eval::Locals;
use crate::syntax::node::TimerOp;
use crate::value::{HandleRef, ThingRef};

use super::scope::Cx;
use super::world::G;
use super::{Host, Runtime, TaskKind, TaskResult, transaction};
use crate::eval::env::stepped_time;
use crate::eval::{EvalError, EvalResult};
use crate::reactive::NodeId;
use crate::value::Value;

/// A live step's next epoch boundary. The engine snapshots these before
/// the frame's tasks; new readers wait until the following frame.
#[derive(Debug, Clone, Copy)]
pub struct ClockTimer {
    pub step: f64,
    pub due: f64,
    pub(crate) cell: NodeId,
    pub(crate) order: u64,
}

pub(crate) fn next_boundary(time: f64, step: f64) -> f64 {
    let next = ((time / step).floor() + 1.0) * step;
    if next > time { next } else { ((time / step).floor() + 2.0) * step }
}

pub(crate) fn read(cx: &mut Cx<'_>, g: &mut G, step: f64) -> EvalResult<f64> {
    let key = step.to_bits();
    let timer = if let Some(timer) = cx.w.clocks.get(&key) {
        *timer
    } else {
        let time = stepped_time(cx.w.now(), step);
        let cell = g.cell(Value::Time(time.floor()));
        cx.w.clock_seq += 1;
        let timer = ClockTimer { step, due: next_boundary(time, step), cell, order: cx.w.clock_seq };
        cx.w.clocks.insert(key, timer);
        timer
    };
    match cx.read(g, timer.cell)? {
        Value::Time(time) => Ok(time),
        _ => Err(EvalError::new("R7005", "The clock has no time value.")),
    }
}

impl Runtime {
    fn prune_clocks(&mut self) {
        // A new read is linked only when its computation finishes.
        // All callers are outside graph computations.
        self.w.clocks.retain(|_, timer| {
            if self.g.has_readers(timer.cell) {
                true
            } else {
                self.g.remove(timer.cell);
                false
            }
        });
    }

    /// Frame-start timers, proportional to distinct live intervals.
    pub fn clock_timers(&mut self) -> Vec<ClockTimer> {
        self.prune_clocks();
        self.w.clocks.values().copied().collect()
    }

    /// Advances due snapshot sources atomically before settling their
    /// consumers as a task outside the gesture chain.
    pub fn clock_task(&mut self, host: &mut dyn Host, timers: &[ClockTimer], time: f64) -> TaskResult {
        self.prune_clocks();
        let live: Vec<_> = timers
            .iter()
            .filter_map(|timer| {
                let current = self.w.clocks.get_mut(&timer.step.to_bits())?;
                if current.cell != timer.cell || !self.g.has_readers(current.cell) {
                    return None;
                }
                let value = stepped_time(time, timer.step).floor();
                current.due = next_boundary(time, timer.step);
                Some((timer.cell, value))
            })
            .collect();
        if live.is_empty() {
            return TaskResult::default();
        }
        self.begin_task(host, TaskKind::Clock, time);
        for (cell, value) in live {
            transaction::write_kept(&mut self.w, &mut self.g, cell, Value::Time(value));
        }
        self.end_task(host)
    }

    /// The earliest live clock wake; cancelled sources release their
    /// cells and interval records together.
    pub fn clock_due(&mut self) -> Option<f64> {
        self.prune_clocks();
        self.w
            .clocks
            .values()
            .map(|timer| timer.due)
            .chain(self.w.timers.entries.values().map(|timer| timer.due))
            .filter(|due| due.is_finite())
            .min_by(f64::total_cmp)
    }
}

/// The frame-start identity and due time of an actual authored timer.
#[derive(Debug, Clone, Copy)]
pub struct ActionTimer {
    pub id: u64,
    pub due: f64,
    pub(crate) revision: u64,
    pub(crate) order: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct TimerKey {
    owner: ThingRef,
    layer: super::world::LayerKind,
    member: Rc<str>,
    path: Vec<u32>,
}

#[derive(Debug, Clone)]
pub(crate) struct Deferred {
    owner: ThingRef,
    site: Site,
    key: Option<TimerKey>,
    handle: Option<HandleRef>,
    op: TimerOp,
    revision: u64,
    order: u64,
    trailing: bool,
    captured_cells: u64,
    due: f64,
    interval: Option<f64>,
    body: Value,
    locals: Locals,
    event: Option<Payload>,
}

impl Deferred {
    fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        let event = self.event.as_ref().map_or(0, |event| {
            event.fields.heap_bytes(seen)
                + event.calls.capacity() * std::mem::size_of::<(Rc<str>, super::world::PayloadCall)>()
                + event.calls.iter().map(|(name, _)| Value::text_bytes(name, seen)).sum::<usize>()
        });
        self.body.heap_bytes(seen)
            + self.locals.heap_bytes(seen)
            + event
            + self.key.as_ref().map_or(0, |key| {
                key.path.capacity() * std::mem::size_of::<u32>() + Value::text_bytes(&key.member, seen)
            })
    }
}

/// Timer records use the same nested savepoint/transaction boundaries as
/// state and requests. The owner index makes unmount proportional to its timers.
#[derive(Debug, Default)]
pub(crate) struct Timers {
    live_cells: u64,
    next: u64,
    revision: u64,
    handles: BTreeMap<u64, u64>,
    keyed: BTreeMap<TimerKey, u64>,
    entries: BTreeMap<u64, Deferred>,
    owners: BTreeMap<ThingRef, BTreeSet<u64>>,
    journal: Vec<(u64, Option<Deferred>)>,
}

impl Timers {
    pub(crate) fn checkpoint(&self) -> usize {
        self.journal.len()
    }
    pub(crate) fn live_cells(&self) -> u64 {
        self.live_cells
    }
    #[cfg(test)]
    pub(crate) fn is_idle(&self) -> bool {
        self.entries.is_empty() && self.journal.is_empty()
    }

    fn assign(&mut self, id: u64, value: Option<Deferred>) -> Option<Deferred> {
        let old = self.entries.remove(&id);
        if let Some(old) = &old {
            self.live_cells = self.live_cells.saturating_sub(old.captured_cells);
            if let Some(ids) = self.owners.get_mut(&old.owner) {
                ids.remove(&id);
                if ids.is_empty() {
                    self.owners.remove(&old.owner);
                }
            }
        }
        if let Some(old) = &old {
            if let Some(handle) = &old.handle {
                self.handles.remove(&handle.id());
            }
            if let Some(key) = &old.key
                && self.keyed.get(key) == Some(&id)
            {
                self.keyed.remove(key);
            }
        }
        if let Some(value) = value {
            self.live_cells = self.live_cells.saturating_add(value.captured_cells);
            if let Some(handle) = &value.handle {
                self.handles.insert(handle.id(), id);
            }
            if let Some(key) = &value.key
                && self.keyed.get(key).is_none_or(|current| *current <= id)
            {
                self.keyed.insert(key.clone(), id);
            }
            self.owners.entry(value.owner).or_default().insert(id);
            self.entries.insert(id, value);
        }
        old
    }

    fn write(&mut self, id: u64, value: Option<Deferred>) -> Option<Deferred> {
        let old = self.assign(id, value);
        self.journal.push((id, old.clone()));
        old
    }

    pub(crate) fn rollback(&mut self, checkpoint: usize) {
        while self.journal.len() > checkpoint {
            if let Some((id, old)) = self.journal.pop() {
                self.assign(id, old);
            }
        }
    }

    pub(crate) fn commit(&mut self) {
        self.journal.clear();
    }

    pub(crate) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        use std::mem::size_of;
        Count::Most.map(self.entries.len(), size_of::<u64>(), size_of::<Deferred>())
            + self.entries.values().map(|timer| timer.heap_bytes(seen)).sum::<usize>()
            + Count::Most.map(self.owners.len(), size_of::<ThingRef>(), size_of::<BTreeSet<u64>>())
            + self.owners.values().map(|ids| Count::Most.set(ids.len(), size_of::<u64>())).sum::<usize>()
            + Count::Most.map(self.handles.len(), size_of::<u64>(), size_of::<u64>())
            + Count::Most.map(self.keyed.len(), size_of::<TimerKey>(), size_of::<u64>())
            + self
                .keyed
                .keys()
                .map(|key| key.path.capacity() * size_of::<u32>() + Value::text_bytes(&key.member, seen))
                .sum::<usize>()
            + self.journal.capacity() * size_of::<(u64, Option<Deferred>)>()
            + self
                .journal
                .iter()
                .filter_map(|(_, timer)| timer.as_ref())
                .map(|timer| timer.heap_bytes(seen))
                .sum::<usize>()
    }
}

/// Locate a native AST node once as its authored member and child path.
/// Pointer equality identifies the node being visited; no address is retained.
pub(crate) fn timer_key(
    cx: &mut Cx<'_>,
    site: Site,
    wanted: &crate::syntax::node::Node,
) -> EvalResult<TimerKey> {
    let Site::Thing(owner, layer) = site else {
        return Err(EvalError::new("R7005", "A timer requires a mounted source site."));
    };
    let program = cx.w.program.clone();
    let def =
        cx.w.site_def(site)
            .and_then(|id| program.def(id))
            .ok_or_else(|| EvalError::new("R7104", "The timer source is not mounted."))?;
    for line in &def.layer.handlers {
        let mut stack = vec![(Vec::new(), &line.value)];
        while let Some((path, value)) = stack.pop() {
            cx.w.step(1)?;
            if let Value::Expr(node) = value {
                if std::ptr::eq(&**node, wanted) {
                    return Ok(TimerKey { owner, layer, member: line.key.clone(), path });
                }
                let mut children = Vec::new();
                crate::syntax::normal::for_each_child(node, &mut |child| children.push(child));
                for (index, child) in children.into_iter().enumerate().rev() {
                    let mut next = path.clone();
                    next.push(index as u32);
                    stack.push((next, child));
                }
            } else if let Value::List(items) = value {
                for (index, child) in items.iter().enumerate().rev() {
                    let mut next = path.clone();
                    next.push(index as u32);
                    stack.push((next, child));
                }
            }
        }
    }
    Err(EvalError::new("R7005", "The timer has no authored member position."))
}

pub(crate) struct TimerAction {
    pub site: Site,
    pub op: TimerOp,
    pub delay: f64,
    pub key: Option<TimerKey>,
    pub body: Value,
    pub locals: Locals,
    pub event: Option<Payload>,
}

pub(crate) fn schedule(cx: &mut Cx<'_>, g: &mut G, action: TimerAction) -> EvalResult<(Value, bool)> {
    let TimerAction { site, op, delay, key, body, locals, event } = action;
    let Site::Thing(owner, _) = site else {
        return Err(EvalError::new("R7005", "A timer requires a mounted owner."));
    };
    if !cx.w.is_mounted(owner) {
        return Err(EvalError::new("R7104", "The timer owner is not mounted."));
    }
    let captured_cells =
        locals.values().chain(event.as_ref().map(|event| &event.fields)).fold(1u64, |total, value| {
            total.saturating_add(super::transaction::count_value(
                &cx.w.program.types,
                value,
                &crate::types::Type::Any,
            ))
        });
    let now = cx.w.now();
    let interval = (op == TimerOp::Every).then_some(delay.max(16.0));
    let due = now + interval.unwrap_or(if op == TimerOp::After { delay.max(0.0) } else { delay });
    if !delay.is_finite() || !due.is_finite() {
        return Err(EvalError::new("R7004", "A timer deadline must be finite."));
    }
    let existing = key.as_ref().and_then(|key| cx.w.timers.keyed.get(key)).copied();
    if let Some(id) = existing
        && let Some(mut old) = cx.w.timers.entries.get(&id).cloned()
    {
        if op == TimerOp::Debounce || now < old.due {
            if op == TimerOp::Debounce {
                cx.w.timers.revision += 1;
                old.revision = cx.w.timers.revision;
                old.due = due;
            }
            old.trailing = true;
            old.captured_cells = captured_cells;
            old.body = body;
            old.locals = locals;
            old.event = event;
            cx.w.timers.write(id, Some(old));
            return Ok((Value::None, false));
        }
        // A prior trailing run keeps its deadline while this source
        // opens a new throttle window. Its key index may point forward.
        if !old.trailing {
            cx.w.timers.write(id, None);
        }
    }
    if cx.w.timers.entries.len() >= 4096 {
        return Err(EvalError::new("R7209", "The package has 4096 active timers."));
    }
    let handle = matches!(op, TimerOp::After | TimerOp::Every)
        .then(|| super::requests::timer_handle(cx, g, interval.is_some()));
    cx.w.timers.next += 1;
    cx.w.timers.revision += 1;
    cx.w.clock_seq += 1;
    let id = cx.w.timers.next;
    let timer = Deferred {
        owner,
        site,
        key,
        handle: handle.clone(),
        op,
        due,
        interval,
        revision: cx.w.timers.revision,
        order: cx.w.clock_seq,
        trailing: false,
        captured_cells,
        body,
        locals,
        event,
    };
    cx.w.timers.write(id, Some(timer));
    Ok((handle.map_or(Value::None, Value::Handle), op == TimerOp::Throttle))
}

pub(crate) fn cancel(cx: &mut Cx<'_>, g: &mut G, handle: &HandleRef) -> bool {
    let Some(id) = cx.w.timers.handles.get(&handle.id()).copied() else { return false };
    if !cx.w.timers.entries.get(&id).is_some_and(|timer| timer.handle.as_ref() == Some(handle)) {
        return false;
    }
    cx.w.timers.write(id, None);
    super::requests::timer_status(cx, g, handle, "cancelled", false);
    true
}

pub(crate) fn forget(cx: &mut Cx<'_>, g: &mut G, owner: ThingRef) {
    let ids: Vec<_> = cx.w.timers.owners.get(&owner).into_iter().flatten().copied().collect();
    for id in ids {
        if let Some(timer) = cx.w.timers.write(id, None)
            && let Some(handle) = &timer.handle
        {
            super::requests::timer_status(cx, g, handle, "cancelled", false);
        }
    }
}

impl Runtime {
    /// One snapshot per frame. A missed every interval becomes its last
    /// due time at or before this frame, then fires once in message order.
    pub fn action_timers(&self, time: f64) -> Vec<ActionTimer> {
        self.w
            .timers
            .entries
            .iter()
            .map(|(id, timer)| {
                let due = match timer.interval {
                    Some(interval) if timer.due <= time => {
                        timer.due + ((time - timer.due) / interval).floor() * interval
                    }
                    _ => timer.due,
                };
                ActionTimer { id: *id, due, revision: timer.revision, order: timer.order }
            })
            .collect()
    }

    pub fn action_timer_task(&mut self, host: &mut dyn Host, due: ActionTimer) -> TaskResult {
        let Some(timer) =
            self.w.timers.entries.get(&due.id).filter(|timer| timer.revision == due.revision).cloned()
        else {
            return TaskResult::default();
        };
        if !self.w.is_mounted(timer.owner) {
            return TaskResult::default();
        }
        let next = timer.interval.map(|interval| Deferred { due: due.due + interval, ..timer.clone() });
        self.w.timers.assign(due.id, next);
        if timer.op == TimerOp::Throttle && !timer.trailing {
            return TaskResult::default();
        }
        self.begin_task(host, TaskKind::Clock, due.due);
        {
            let mut cx = Self::cx(&mut self.w, host);
            if timer.op == TimerOp::After
                && let Some(handle) = &timer.handle
            {
                super::requests::timer_status(&mut cx, &mut self.g, handle, "success", true);
            }
            cx.savepoint(&mut self.g);
            cx.w.budgets.push(super::world::Budget::Task);
            let run = super::actions::Run { site: timer.site, event: timer.event.as_ref() };
            let mut locals = timer.locals;
            let result = run.run(&mut cx, &mut self.g, &mut locals, &timer.body, 0);
            cx.w.budgets.pop();
            match result {
                Ok(()) => cx.commit(&mut self.g),
                Err(error) => {
                    cx.rollback(&mut self.g);
                    let origin = cx.w.site_origin(timer.site);
                    cx.w.report(error.code, error.message, Some(origin));
                }
            }
        }
        self.end_task(host)
    }
}

#[cfg(test)]
impl Timers {
    pub(super) fn oracle_snapshot<'a>(
        &'a self,
        o: &super::oracle::Observer<'a>,
    ) -> super::oracle::OracleActionTimers {
        use super::oracle::*;
        fn key(k: &TimerKey, o: &super::oracle::Observer<'_>) -> OracleTimerKey {
            OracleTimerKey {
                owner: o.thing(k.owner),
                layer: k.layer,
                member: k.member.to_string(),
                path: k.path.clone(),
            }
        }
        fn timer<'a>(t: &'a Deferred, o: &super::oracle::Observer<'a>) -> OracleDeferredTimer {
            let (frames, bindings) = t.locals.oracle_bindings();
            let site = match t.site {
                Site::Thing(thing, layer) => OracleTimerSite::Thing(o.thing(thing), layer),
                Site::Copy(copy, layer) => OracleTimerSite::Copy(o.copy(copy), layer),
                Site::Definition(definition) => OracleTimerSite::Definition(o.definition(definition)),
            };
            OracleDeferredTimer {
                owner: o.thing(t.owner),
                site,
                key: t.key.as_ref().map(|k| key(k, o)),
                handle: t.handle.as_ref().map(|h| o.handle(h)),
                op: t.op.text(),
                revision: t.revision,
                order: t.order,
                trailing: t.trailing,
                captured_cells: t.captured_cells,
                due: t.due.to_bits(),
                interval: t.interval.map(f64::to_bits),
                body: o.value(&t.body),
                local_frames: frames.to_vec(),
                local_bindings: bindings
                    .iter()
                    .map(|(name, value)| (name.to_string(), o.value(value)))
                    .collect(),
                event: t.event.as_ref().map(|event| {
                    (
                        o.value(&event.fields),
                        event
                            .calls
                            .iter()
                            .map(|(name, call)| {
                                let call = match call {
                                    super::world::PayloadCall::Point { x, y } => {
                                        OracleTimerCall::Point([x.to_bits(), y.to_bits()])
                                    }
                                    super::world::PayloadCall::Delta { from, to } => OracleTimerCall::Delta(
                                        [from.0.to_bits(), from.1.to_bits()],
                                        [to.0.to_bits(), to.1.to_bits()],
                                    ),
                                };
                                (name.to_string(), call)
                            })
                            .collect(),
                    )
                }),
            }
        }
        OracleActionTimers {
            next: self.next,
            revision: self.revision,
            live_cells: self.live_cells,
            entries: self.entries.iter().map(|(&id, t)| (id, timer(t, o))).collect(),
            handles: self.handles.iter().map(|(&a, &b)| (a, b)).collect(),
            keyed: self.keyed.iter().map(|(k, &id)| (key(k, o), id)).collect(),
            owners: self
                .owners
                .iter()
                .map(|(&owner, ids)| (o.thing(owner), ids.iter().copied().collect()))
                .collect(),
            journal: self.journal.iter().map(|(id, t)| (*id, t.as_ref().map(|t| timer(t, o)))).collect(),
        }
    }
}

#[cfg(test)]
mod timer_key_rollback_tests {
    use super::*;
    use crate::runtime::tests::{Harness, package};

    #[test]
    fn throttle_owner_rollback_preserves_the_newest_window_and_its_real_source_behavior() {
        let document = package(
            "app",
            &[(
                "pages/app.dsn",
                r#"page app

thing app
  structure.screen: true
  accessibility.label: "Throttle owner"
  state.local: { $runs = 0 }
  interaction.pointer.click: throttle 20ms do increment $runs
"#,
            )],
        );
        let mut native = Harness::launch(&document);
        let owner = native.rt.root().expect("the actual mounted timer owner");
        // Real native input tasks at1016/1032/1048 create a pending old
        // trailing run and a newer throttle window through the DSL owner.
        native.click(owner);
        native.click(owner);
        native.click(owner);
        assert_eq!(native.state(owner, "runs"), Value::Number(2.0));
        assert_eq!(native.rt.w.timers.entries.len(), 2);
        let checkpoint = native.rt.w.timers.checkpoint();
        {
            let mut cx = Runtime::cx(&mut native.rt.w, &mut *native.host);
            forget(&mut cx, &mut native.rt.g, owner);
            assert!(cx.w.timers.entries.is_empty());
            // A rolled-back structural owner restores these exact records.
            // The ordinary registry journal is used, no mirrored key logic.
            cx.w.timers.rollback(checkpoint);
        }
        assert_eq!(native.rt.w.timers.entries.len(), 2);
        //1064 lies inside the actual newer window ending1068. Restoring
        //the older key index incorrectly starts a third inline leading run.
        native.click(owner);
        assert_eq!(native.state(owner, "runs"), Value::Number(2.0));
        assert_eq!(native.rt.w.timers.entries.len(), 2);
    }
}

// The oracle borrows every native value. No clone/drop of SourceRef,
// HandleRef or FileRef; no queue drain, callback, prune or graph pull.
