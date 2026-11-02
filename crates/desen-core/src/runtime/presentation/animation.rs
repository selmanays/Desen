//! The last actual animation trajectory survives its source stop edge. It
//! is frozen data owned by the real presented leaf, never a source override.
use super::super::scope::Cx;
use super::super::world::{G, NodeKind, World};
use super::super::{Reports, props, read_reports};
use crate::eval::EvalResult;
use crate::leaf;
use crate::schema::Leaf;
use crate::value::{ThingRef, Value};
#[derive(Clone, Copy)]
enum Driver {
    Progress(f64),
    Clock(crate::motion::timeline::Clock),
}
#[derive(Clone)]
pub(crate) struct Snapshot {
    prepared: Value,
    driver: Driver,
}
impl Snapshot {
    pub(super) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        self.prepared.heap_bytes(seen)
    }
    pub(super) fn sample(
        &self,
        now: f64,
        leaf: Leaf,
    ) -> EvalResult<Option<crate::motion::progress::FrozenSample>> {
        let (u, rate) = match self.driver {
            Driver::Progress(u) => (u, 0.0),
            Driver::Clock(clock) => {
                let Some(position) = clock.position(now)? else {
                    return Ok(None);
                };
                (position.u, position.rate)
            }
        };
        crate::motion::progress::sample_frozen(&self.prepared, leaf, u, rate)
    }
}
#[derive(Default)]
pub(crate) struct Animations {
    reports: Option<Reports>,
}
impl Animations {
    pub(super) fn heap_bytes(&self) -> usize {
        use std::mem::size_of;
        self.reports.as_ref().map_or(0, |reports| {
            let places = reports.0.borrow();
            2 * size_of::<usize>()
                + size_of::<std::cell::RefCell<super::super::Places>>()
                + places.list.capacity() * size_of::<u32>()
                + places.bits.capacity() * size_of::<u64>()
        })
    }
}
pub(super) fn potential(w: &World, thing: ThingRef) -> bool {
    w.canvas.is_none()
        && w.thing(thing).and_then(|t| w.program.def(t.def)).is_some_and(|def| {
            [leaf!("motion.animation.from"), leaf!("motion.animation.to"), leaf!("motion.keyframes")]
                .iter()
                .any(|leaf| !def.leaves.of(*leaf).is_empty())
        })
}
pub(super) fn register(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> EvalResult<()> {
    if !potential(cx.w, thing) {
        return Ok(());
    }
    let Some(mount) = cx.w.thing(thing).map(|t| t.mount_seq) else {
        return Ok(());
    };
    if cx
        .w
        .presentations
        .nodes
        .get(&mount)
        .and_then(|nodes| nodes.get(&leaf))
        .is_some_and(|record| record.gate.is_some())
    {
        return Ok(());
    }
    if cx.w.presentations.animations.reports.is_none() {
        let reports = Reports::new();
        read_reports::take_touched(cx.w, g, &reports);
        cx.w.presentations.animations.reports = Some(reports);
    }
    let gate = cx.derived(g, NodeKind::AnimationGate { thing, leaf });
    g.set_owner(gate, thing.index);
    let active = cx.read(g, gate)? == Value::Boolean(true);
    let mark = g.clock();
    if let Some(record) = cx.w.presentations.nodes.get_mut(&mount).and_then(|nodes| nodes.get_mut(&leaf)) {
        record.gate = Some(gate);
        record.gate_active = active;
        record.gate_mark = mark;
    }
    Ok(())
}
pub(crate) fn gate(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> EvalResult<Value> {
    let prepared = super::prepared(cx, g, thing, leaf)?;
    let mut reader = super::Reader { cx, g, thing };
    crate::motion::progress::source_active(&mut reader, &prepared).map(Value::Boolean)
}
pub(super) fn capture(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    leaf: Leaf,
    prepared: &Value,
    produced: bool,
) -> EvalResult<()> {
    let Some(mount) = cx.w.thing(thing).map(|t| t.mount_seq) else {
        return Ok(());
    };
    let snapshot = if !produced {
        None
    } else {
        let progress = matches!(props::leaf(cx,g,thing,leaf!("motion.timeline"))?,Value::Symbol(name) if &*name=="progress");
        let driver = if progress {
            let u = match props::leaf(cx, g, thing, leaf!("motion.timeline.progress.value"))? {
                Value::Number(u) => u.clamp(0.0, 1.0),
                _ => 0.0,
            };
            Some(Driver::Progress(u))
        } else {
            super::clock::snapshot(&cx.w.presentations.clocks, mount).map(Driver::Clock)
        };
        driver.map(|driver| Snapshot { prepared: prepared.clone(), driver })
    };
    if let Some(record) = cx.w.presentations.nodes.get_mut(&mount).and_then(|nodes| nodes.get_mut(&leaf)) {
        record.snapshot = snapshot;
    }
    Ok(())
}
/// Successful commits call this before clock running edges discard old state.
pub(crate) fn committed(cx: &mut Cx<'_>, g: &mut G) {
    let Some(reports) =
        cx.w.presentations.animations.reports.as_ref().map(|reports| Reports(reports.0.clone()))
    else {
        return;
    };
    for owner in read_reports::take_touched(cx.w, g, &reports) {
        let Some((thing, mount)) = cx.w.things.get(owner as usize).and_then(|entry| {
            entry
                .rec
                .as_ref()
                .map(|thing| (ThingRef { index: owner, generation: entry.generation }, thing.mount_seq))
        }) else {
            continue;
        };
        let gates: Vec<_> =
            cx.w.presentations
                .nodes
                .get(&mount)
                .into_iter()
                .flat_map(|nodes| nodes.iter())
                .filter_map(|(leaf, record)| {
                    let gate = record.gate?;
                    (!g.unchanged_since(gate, record.gate_mark)).then_some((*leaf, gate, record.gate_active))
                })
                .collect();
        for (leaf, gate, was) in gates {
            let active = cx.read(g, gate).ok() == Some(Value::Boolean(true));
            let mark = g.clock();
            let mut stopped = None;
            if let Some(record) =
                cx.w.presentations.nodes.get_mut(&mount).and_then(|nodes| nodes.get_mut(&leaf))
            {
                record.gate_active = active;
                record.gate_mark = mark;
                if was && !active {
                    stopped = record.snapshot.clone();
                }
            }
            if let Some(snapshot) = stopped {
                super::transition::animation_stopped(cx, g, thing, leaf, snapshot);
            }
        }
    }
}

impl Snapshot {
    #[cfg(test)]
    pub(in crate::runtime) fn oracle_snapshot<'a>(
        &'a self,
        o: &super::super::oracle::Observer<'a>,
    ) -> super::super::oracle::OracleValue {
        use super::super::oracle::{boolean, real, record, text};
        let driver = match self.driver {
            Driver::Progress(u) => record([("kind", text("progress")), ("u", real(u))]),
            Driver::Clock(clock) => record([
                ("kind", text("clock")),
                ("origin", real(clock.origin)),
                ("duration", real(clock.duration)),
                ("repeat", real(clock.repeat)),
                ("alternate", boolean(clock.alternate)),
            ]),
        };
        record([("prepared", o.value(&self.prepared)), ("driver", driver)])
    }
}

impl Animations {
    #[cfg(test)]
    pub(super) fn oracle_reports(&self) -> Option<&Reports> {
        self.reports.as_ref()
    }
}
