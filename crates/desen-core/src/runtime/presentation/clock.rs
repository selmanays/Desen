//! Injected-frame clock animation. Source running edges are observed at each
//! actual settled task; presentation cells never become source leaves.
use super::super::scope::Cx;
use super::super::world::{G, NodeKind};
use super::super::{Reports, props, read_reports};
use crate::base::bytes::Count;
use crate::eval::EvalResult;
use crate::leaf;
use crate::reactive::NodeId;
use crate::value::{ThingRef, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy)]
struct Phase {
    origin: f64,
    duration: f64,
    repeat: f64,
    iteration: f64,
    u: f64,
    reverse: bool,
    finished: bool,
    alternate: bool,
}
struct Entry {
    thing: ThingRef,
    enabled: NodeId,
    position: NodeId,
    mark: u64,
    active: bool,
    start: Option<f64>,
    phase: Option<Phase>,
    due: Option<f64>,
}
#[derive(Default)]
pub(crate) struct Clocks {
    entries: BTreeMap<u64, Entry>,
    active: BTreeSet<u64>,
    reports: Option<Reports>,
    frame_time: Option<f64>,
}
impl Clocks {
    pub(super) fn mounts(&self) -> impl Iterator<Item = u64> + '_ {
        self.active.iter().copied()
    }
    pub(super) fn heap_bytes(&self) -> usize {
        use std::mem::size_of;
        let reports = self.reports.as_ref().map_or(0, |reports| {
            let places = reports.0.borrow();
            2 * size_of::<usize>()
                + size_of::<std::cell::RefCell<super::super::Places>>()
                + places.list.capacity() * size_of::<u32>()
                + places.bits.capacity() * size_of::<u64>()
        });
        Count::Most.map(self.entries.len(), size_of::<u64>(), size_of::<Entry>())
            + Count::Most.map(self.active.len(), size_of::<u64>(), 0)
            + reports
    }
}
fn number(value: Value, fallback: f64) -> f64 {
    match value {
        Value::Number(value) | Value::Duration(value) => value,
        _ => fallback,
    }
}
fn nonempty(value: &Value) -> bool {
    match value {
        Value::Record(value) => !value.is_empty(),
        Value::List(value) => !value.is_empty(),
        _ => false,
    }
}
pub(crate) fn source_enabled(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) -> EvalResult<Value> {
    if props::leaf(cx, g, thing, leaf!("motion.timeline"))? != Value::symbol("clock") {
        return Ok(Value::Boolean(false));
    }
    let from = props::leaf(cx, g, thing, leaf!("motion.animation.from"))?;
    let to = props::leaf(cx, g, thing, leaf!("motion.animation.to"))?;
    let frames = props::leaf(cx, g, thing, leaf!("motion.keyframes"))?;
    let duration = number(props::leaf(cx, g, thing, leaf!("motion.animation.duration"))?, 0.0);
    let repeat = props::leaf(cx, g, thing, leaf!("motion.animation.repeat"))?;
    let repeat = matches!(repeat,Value::Symbol(ref name) if &**name=="infinite")
        || matches!(repeat,Value::Number(value) if value>0.0);
    let play = props::leaf(cx, g, thing, leaf!("motion.animation.play"))? == Value::Boolean(true);
    let visible = props::effective(cx, g, thing, leaf!("existence.visible"))? == Value::Boolean(true);
    Ok(Value::Boolean(
        (nonempty(&from) || nonempty(&to) || nonempty(&frames))
            && duration > 0.0
            && repeat
            && play
            && visible,
    ))
}
fn shared_reports(cx: &mut Cx<'_>, g: &mut G) -> Reports {
    if let Some(reports) = cx.w.presentations.clocks.reports.as_ref() {
        return Reports(reports.0.clone());
    }
    let reports = Reports::new();
    read_reports::take_touched(cx.w, g, &reports);
    cx.w.presentations.clocks.reports = Some(Reports(reports.0.clone()));
    reports
}
/// One boolean source watcher per actually consumed clock animation.
/// Its owner reports through the same broadcaster as every other retainer.
pub(crate) fn position(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) -> EvalResult<Option<f64>> {
    let mount =
        cx.w.thing(thing)
            .map(|t| t.mount_seq)
            .ok_or_else(|| crate::eval::EvalError::new("R7011", "The thing is not mounted."))?;
    if !cx.w.presentations.clocks.entries.contains_key(&mount) {
        let _reports = shared_reports(cx, g);
        let enabled = cx.derived(g, NodeKind::MotionEnabled { thing });
        g.set_owner(enabled, thing.index);
        let active = cx.read(g, enabled)? == Value::Boolean(true);
        let position = g.cell(Value::None);
        let mark = g.clock();
        cx.w.presentations.clocks.entries.insert(
            mount,
            Entry { thing, enabled, position, mark, active, start: None, phase: None, due: None },
        );
        if active {
            cx.w.presentations.clocks.active.insert(mount);
        }
        if let Some(now) = cx.w.presentations.clocks.frame_time {
            advance(cx, g, mount, now)?;
        }
    }
    let (enabled, position) = {
        let entry = &cx.w.presentations.clocks.entries[&mount];
        (entry.enabled, entry.position)
    };
    if cx.read(g, enabled)? != Value::Boolean(true) {
        return Ok(None);
    }
    Ok(match cx.read(g, position)? {
        Value::Number(value) => Some(value),
        _ => None,
    })
}
pub(crate) fn committed(cx: &mut Cx<'_>, g: &mut G) {
    let Some(reports) = cx.w.presentations.clocks.reports.as_ref().map(|reports| Reports(reports.0.clone()))
    else {
        return;
    };
    for owner in read_reports::take_touched(cx.w, g, &reports) {
        let Some(mount) =
            cx.w.things.get(owner as usize).and_then(|entry| entry.rec.as_ref()).map(|thing| thing.mount_seq)
        else {
            continue;
        };
        let Some(entry) = cx.w.presentations.clocks.entries.get(&mount) else {
            continue;
        };
        let (enabled, mark, was, position) = (entry.enabled, entry.mark, entry.active, entry.position);
        if g.unchanged_since(enabled, mark) {
            continue;
        }
        let active = cx.read(g, enabled).ok() == Some(Value::Boolean(true));
        let mark = g.clock();
        if let Some(entry) = cx.w.presentations.clocks.entries.get_mut(&mount) {
            entry.mark = mark;
            entry.active = active;
            if active != was {
                entry.start = None;
                entry.phase = None;
                entry.due = None;
                g.write(position, Value::None);
            }
        }
        if active
            && cx
                .w
                .presentations
                .clocks
                .entries
                .get(&mount)
                .is_none_or(|entry| entry.phase.is_none_or(|phase| !phase.finished))
        {
            cx.w.presentations.clocks.active.insert(mount);
        } else {
            cx.w.presentations.clocks.active.remove(&mount);
        }
    }
}
fn advance(cx: &mut Cx<'_>, g: &mut G, mount: u64, now: f64) -> EvalResult<bool> {
    let Some(entry) = cx.w.presentations.clocks.entries.get(&mount) else {
        return Ok(false);
    };
    let (thing, position, start) = (entry.thing, entry.position, entry.start.unwrap_or(now));
    let duration = number(props::leaf(cx, g, thing, leaf!("motion.animation.duration"))?, 0.0);
    let delay = number(props::leaf(cx, g, thing, leaf!("motion.animation.delay"))?, 0.0);
    let repeat = match props::leaf(cx, g, thing, leaf!("motion.animation.repeat"))? {
        Value::Symbol(ref name) if &**name == "infinite" => f64::INFINITY,
        Value::Number(value) => value,
        _ => 0.0,
    };
    let alternate = props::leaf(cx, g, thing, leaf!("motion.animation.alternate"))? == Value::Boolean(true);
    let elapsed = now - start - delay;
    if !now.is_finite()
        || !start.is_finite()
        || !(start + delay).is_finite()
        || (duration > 0.0 && !(elapsed / duration).is_finite())
    {
        if let Some(entry) = cx.w.presentations.clocks.entries.get_mut(&mount) {
            entry.phase = None;
            entry.due = None;
        }
        return Err(crate::eval::EvalError::new(
            "R7004",
            "Motion clock arithmetic produced a non-finite number.",
        ));
    }
    let (value, phase, due) = if duration <= 0.0 || repeat <= 0.0 {
        (Value::None, None, None)
    } else if elapsed < 0.0 {
        (Value::None, None, Some(start + delay))
    } else {
        let cycles = elapsed / duration;
        let finished = cycles >= repeat;
        let (iteration, local) = if finished {
            let iteration = (repeat.ceil() - 1.0).max(0.0);
            (iteration, repeat - iteration)
        } else {
            let iteration = cycles.floor();
            (iteration, cycles - iteration)
        };
        let reverse = alternate && iteration % 2.0 >= 1.0;
        let u = if reverse { 1.0 - local } else { local };
        let u = u.clamp(0.0, 1.0);
        (
            Value::Number(u),
            Some(Phase {
                origin: start + delay,
                duration,
                repeat,
                iteration,
                u,
                reverse,
                finished,
                alternate,
            }),
            None,
        )
    };
    if let Some(entry) = cx.w.presentations.clocks.entries.get_mut(&mount) {
        entry.start = Some(start);
        entry.phase = phase;
        entry.due = due;
    }
    // A completed descriptor still supplies its final position and stop
    // snapshot, but no longer participates in per-frame active work.
    if phase.is_some_and(|phase| phase.finished) {
        cx.w.presentations.clocks.active.remove(&mount);
    }
    Ok(g.write(position, value))
}
/// Called for an actual requested frame, before its layout. A task only
/// arms/rearms a run; this timestamp is its first painted frame's origin.
pub(crate) fn set_frame_time(cx: &mut Cx<'_>, now: f64) {
    cx.w.presentations.clocks.frame_time = Some(now);
}
pub(crate) fn frame(cx: &mut Cx<'_>, g: &mut G, now: f64) {
    set_frame_time(cx, now);
    let active: Vec<_> = cx.w.presentations.clocks.active.iter().copied().collect();
    for mount in active {
        if let Err(error) = advance(cx, g, mount, now) {
            let origin =
                cx.w.presentations
                    .clocks
                    .entries
                    .get(&mount)
                    .and_then(|entry| cx.w.thing_origin(entry.thing));
            cx.w.report(error.code, error.message, origin);
        }
    }
}
pub(crate) fn schedule(presentations: &super::Presentations) -> (bool, Option<f64>) {
    use crate::motion::plan::Demand;
    let clocks = &presentations.clocks;
    let mut vsync = false;
    let mut due = None::<f64>;
    let mut wake = |next: f64| {
        if next.is_finite() {
            due = Some(due.map_or(next, |prior| prior.min(next)));
        }
    };
    for mount in &clocks.active {
        let Some(entry) = clocks.entries.get(mount) else {
            continue;
        };
        if let Some(next) = entry.due {
            if presentations
                .nodes
                .get(mount)
                .into_iter()
                .flat_map(|nodes| nodes.values())
                .any(|record| record.plan.wants_start())
            {
                wake(next);
            }
            continue;
        }
        let Some(phase) = entry.phase else {
            continue;
        };
        if phase.finished {
            continue;
        }
        for record in presentations.nodes.get(mount).into_iter().flat_map(|nodes| nodes.values()) {
            if record.plan.single_step_end() && !phase.alternate {
                if phase.repeat.is_finite() && phase.repeat.fract() == 0.0 {
                    wake(phase.origin + phase.repeat * phase.duration);
                }
                continue;
            }
            match record.plan.demand(phase.u, phase.reverse) {
                Demand::Still => {}
                Demand::Vsync => vsync = true,
                Demand::Boundary { at, changes } => {
                    let cycles = phase.iteration + if phase.reverse { 1.0 - at } else { at };
                    if cycles > phase.repeat || cycles == phase.repeat && !changes {
                        continue;
                    }
                    wake(phase.origin + cycles * phase.duration);
                }
            }
        }
    }
    (vsync, due)
}
pub(crate) fn forget(cx: &mut Cx<'_>, g: &mut G, mount: u64) {
    cx.w.presentations.clocks.active.remove(&mount);
    if let Some(entry) = cx.w.presentations.clocks.entries.remove(&mount) {
        cx.remove_node(g, entry.enabled);
        g.remove(entry.position);
    }
}

pub(super) fn snapshot(clocks: &Clocks, mount: u64) -> Option<crate::motion::timeline::Clock> {
    let phase = clocks.entries.get(&mount)?.phase?;
    Some(crate::motion::timeline::Clock {
        origin: phase.origin,
        duration: phase.duration,
        repeat: phase.repeat,
        alternate: phase.alternate,
    })
}

pub(super) fn frame_time(clocks: &Clocks) -> Option<f64> {
    clocks.frame_time
}

impl Clocks {
    #[cfg(test)]
    pub(in crate::runtime) fn oracle_snapshot<'a>(
        &'a self,
        o: &super::super::oracle::Observer<'a>,
    ) -> super::super::oracle::OracleValue {
        use super::super::oracle::{boolean, optional, real, record, sequence, uint};
        record([
            (
                "entries",
                sequence(self.entries.iter().map(|(&mount, e)| {
                    record([
                        ("mount", uint(mount)),
                        ("thing", o.thing_semantic(e.thing)),
                        ("active", boolean(e.active)),
                        ("start", optional(e.start, real)),
                        ("due", optional(e.due, real)),
                        ("position", o.stored(e.position)),
                        (
                            "phase",
                            optional(e.phase, |p| {
                                record([
                                    ("origin", real(p.origin)),
                                    ("duration", real(p.duration)),
                                    ("repeat", real(p.repeat)),
                                    ("iteration", real(p.iteration)),
                                    ("u", real(p.u)),
                                    ("reverse", boolean(p.reverse)),
                                    ("finished", boolean(p.finished)),
                                    ("alternate", boolean(p.alternate)),
                                ])
                            }),
                        ),
                    ])
                })),
            ),
            ("active", sequence(self.active.iter().map(|&v| uint(v)))),
            ("frame_time", optional(self.frame_time, real)),
            ("pending_reports", o.reported_things(self.reports.as_ref())),
        ])
    }
}
