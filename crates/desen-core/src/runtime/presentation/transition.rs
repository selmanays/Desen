//! Non-frame change transitions. Source commits arm a target; only an actual
//! frame timestamps it and samples the previous run before retargeting.
use super::super::scope::Cx;
use super::super::world::{G, NodeKind};
use super::super::{Reports, props, read_reports};
use crate::base::bytes::Count;
use crate::eval::{EvalError, EvalResult};
use crate::leaf;
use crate::reactive::NodeId;
use crate::schema::Leaf;
use crate::value::{Record, ThingRef, Value};
use std::collections::{BTreeMap, BTreeSet};

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Change,
    Enter,
}
struct Run {
    kind: Kind,
    from: Value,
    to: Value,
    start: f64,
    duration: f64,
    delay: f64,
    easing: Value,
    bounce: f64,
    velocity: f64,
}
struct Entry {
    ready: bool,
    enter_seen: bool,
    appear_pending: bool,
    thing: ThingRef,
    source: NodeId,
    output: NodeId,
    mark: u64,
    last: Value,
    pending: Option<Value>,
    pending_from: Option<Value>,
    from_animation: Option<super::animation::Snapshot>,
    run: Option<Run>,
    vsync: bool,
    due: Option<f64>,
}
#[derive(Default)]
pub(crate) struct Transitions {
    entries: BTreeMap<u64, BTreeMap<Leaf, Entry>>,
    active: BTreeSet<(u64, Leaf)>,
    reports: Option<Reports>,
    initial: BTreeSet<u64>,
    returns: BTreeMap<(u64, Leaf), Return>,
    prepared: BTreeSet<u64>,
    appeared: BTreeSet<u64>,
    remounts: BTreeMap<u64, BTreeMap<Leaf, Value>>,
}
impl Transitions {
    pub(super) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        use std::mem::size_of;
        let reports = self.reports.as_ref().map_or(0, |reports| {
            let places = reports.0.borrow();
            2 * size_of::<usize>()
                + size_of::<std::cell::RefCell<super::super::Places>>()
                + places.list.capacity() * 4
                + places.bits.capacity() * 8
        });
        let mut total =
            Count::Most.map(self.entries.len(), size_of::<u64>(), size_of::<BTreeMap<Leaf, Entry>>())
                + Count::Most.map(self.active.len(), size_of::<(u64, Leaf)>(), 0)
                + reports
                + Count::Most.map(self.initial.len(), size_of::<u64>(), 0)
                + Count::Most.set(self.prepared.len(), size_of::<u64>())
                + Count::Most.set(self.appeared.len(), size_of::<u64>())
                + Count::Most.map(self.remounts.len(), size_of::<u64>(), size_of::<BTreeMap<Leaf, Value>>())
                + self
                    .remounts
                    .values()
                    .map(|values| {
                        Count::Most.map(values.len(), size_of::<Leaf>(), size_of::<Value>())
                            + values.values().map(|value| value.heap_bytes(seen)).sum::<usize>()
                    })
                    .sum::<usize>()
                + Count::Most.map(self.returns.len(), size_of::<(u64, Leaf)>(), size_of::<Return>())
                + self
                    .returns
                    .values()
                    .map(|returned| returned.from.heap_bytes(seen) + returned.exit.heap_bytes(seen))
                    .sum::<usize>();
        for entries in self.entries.values() {
            total += Count::Most.map(entries.len(), size_of::<Leaf>(), size_of::<Entry>());
            for entry in entries.values() {
                total += entry.last.heap_bytes(seen)
                    + entry.pending.as_ref().map_or(0, |value| value.heap_bytes(seen))
                    + entry.from_animation.as_ref().map_or(0, |snapshot| snapshot.heap_bytes(seen))
                    + entry.pending_from.as_ref().map_or(0, |value| value.heap_bytes(seen));
                if let Some(run) = &entry.run {
                    total +=
                        run.from.heap_bytes(seen) + run.to.heap_bytes(seen) + run.easing.heap_bytes(seen);
                }
            }
        }
        total
    }
    pub(super) fn mounts(&self) -> impl Iterator<Item = u64> + '_ {
        self.active.iter().map(|(mount, _)| *mount)
    }
    pub(super) fn transform_in_motion(&self, mount: u64) -> bool {
        self.entries.get(&mount).is_some_and(|entries| {
            entries.keys().any(|leaf| {
                leaf.path().starts_with("geometry.transform.") && self.active.contains(&(mount, *leaf))
            })
        })
    }
    pub(super) fn physical_in_motion(&self, mount: u64) -> bool {
        self.entries.get(&mount).is_some_and(|entries| {
            entries.keys().any(|leaf| super::physical_leaf(*leaf) && self.active.contains(&(mount, *leaf)))
        })
    }
}
fn potential_world(w: &super::super::world::World, thing: ThingRef) -> bool {
    w.canvas.is_none()
        && w.thing(thing).and_then(|t| w.program.def(t.def)).is_some_and(|def| {
            [
                leaf!("motion.transition.duration"),
                leaf!("motion.transition.enter.from"),
                leaf!("motion.transition.exit.to"),
            ]
            .iter()
            .any(|leaf| !def.leaves.of(*leaf).is_empty())
        })
}
fn field(value: &Value, name: &str) -> Value {
    match value {
        Value::Record(record) => record.get(name).cloned().unwrap_or(Value::None),
        _ => Value::None,
    }
}
fn numeric(value: &Value) -> f64 {
    match value {
        Value::Number(value) | Value::Duration(value) => *value,
        _ => 0.0,
    }
}
fn enabled(value: &Value) -> bool {
    field(value, "covered") == Value::Boolean(true) && numeric(&field(value, "duration")) > 0.0
}
fn potential(cx: &Cx<'_>, thing: ThingRef) -> bool {
    potential_world(cx.w, thing)
}
pub(crate) fn source(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> EvalResult<Value> {
    let value = if super::frame::FIELDS.contains(&leaf) {
        super::frame::resolved(cx, g, thing, leaf)?
    } else {
        props::leaf(cx, g, thing, leaf)?
    };
    let properties = props::leaf(cx, g, thing, leaf!("motion.transition.properties"))?;
    let covered = match properties {
        Value::Symbol(name) if &*name == "all" => {
            !super::frame::FIELDS.contains(&leaf)
                && cx
                    .w
                    .thing(thing)
                    .and_then(|t| cx.w.program.def(t.def))
                    .is_some_and(|def| !def.leaves.of(leaf).is_empty())
        }
        Value::List(paths) => {
            let mut covered = false;
            for path in paths.iter() {
                let name = match path {
                    Value::Path(name) => Some(&**name),
                    _ => None,
                };
                let allowed = name.is_some_and(|path| {
                    crate::schema::entry(path).is_some_and(|entry| match entry.class {
                        crate::schema::Class::Leaf => true,
                        crate::schema::Class::Group | crate::schema::Class::Alias => {
                            entry.shorthand.is_some()
                        }
                        _ => false,
                    })
                });
                let targets = allowed.then(|| name.and_then(crate::schema::covered_leaves)).flatten().filter(
                    |leaves| {
                        leaves.iter().all(|leaf| {
                            !leaf.is_bind()
                                && leaf.entry().is_some_and(|entry| entry.animatable && !entry.is_static)
                        })
                    },
                );
                match targets {
                    Some(leaves) => covered |= leaves.contains(&leaf),
                    None => {
                        let origin = cx.w.thing_origin(thing);
                        cx.w.report(
                            "R7015",
                            "A transition property is not an animatable path.".into(),
                            origin,
                        );
                    }
                }
            }
            covered
        }
        _ => false,
    };
    let duration = props::leaf(cx, g, thing, leaf!("motion.transition.duration"))?;
    let delay = props::leaf(cx, g, thing, leaf!("motion.transition.delay"))?;
    let easing = props::leaf(cx, g, thing, leaf!("motion.transition.easing"))?;
    let bounce = props::leaf(cx, g, thing, leaf!("motion.spring.bounce"))?;
    let visible = props::effective(cx, g, thing, leaf!("existence.visible"))?;
    let enter_from = props::leaf(cx, g, thing, leaf!("motion.transition.enter.from"))?;
    let enter_duration = props::leaf(cx, g, thing, leaf!("motion.transition.enter.duration"))?;
    let enter_duration = if enter_duration.is_none() { duration.clone() } else { enter_duration };
    let enter_delay = props::leaf(cx, g, thing, leaf!("motion.transition.enter.delay"))?;
    let enter_delay = if enter_delay.is_none() { delay.clone() } else { enter_delay };
    let enter_easing = props::leaf(cx, g, thing, leaf!("motion.transition.enter.easing"))?;
    let enter_easing = if enter_easing.is_none() { easing.clone() } else { enter_easing };
    let mut fields = Record::with_capacity(11);
    for (key, value) in [
        ("visible", visible),
        ("enter_from", enter_from),
        ("enter_duration", enter_duration),
        ("enter_delay", enter_delay),
        ("enter_easing", enter_easing),
        ("value", value),
        ("covered", Value::Boolean(covered)),
        ("duration", duration),
        ("delay", delay),
        ("easing", easing),
        ("bounce", bounce),
    ] {
        fields.insert(key.into(), value);
    }
    Ok(Value::record(fields))
}
fn watch(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, mount: u64, leaf: Leaf) -> EvalResult<()> {
    // Geometry preparation can create the first watch before a paint read.
    // Subscribe before creating its source, through the existing broadcaster.
    if cx.w.presentations.transitions.reports.is_none() {
        let reports = Reports::new();
        read_reports::take_touched(cx.w, g, &reports);
        cx.w.presentations.transitions.reports = Some(reports);
    }

    if cx.w.presentations.transitions.entries.get(&mount).is_some_and(|entries| entries.contains_key(&leaf)) {
        return Ok(());
    }
    let ready =
        cx.w.presentations
            .transitions
            .entries
            .get(&mount)
            .and_then(|entries| entries.values().next())
            .map_or_else(|| cx.w.presentations.transitions.prepared.contains(&mount), |entry| entry.ready);
    let enter_seen = cx.w.presentations.transitions.appeared.contains(&mount)
        || !super::frame::FIELDS.contains(&leaf)
            && cx
                .w
                .presentations
                .transitions
                .entries
                .get(&mount)
                .and_then(|entries| entries.values().next())
                .is_some_and(|entry| entry.enter_seen);
    if !ready {
        cx.w.presentations.transitions.initial.insert(mount);
    }
    let source = cx.derived(g, NodeKind::TransitionSource { thing, leaf });
    g.set_owner(source, thing.index);
    let last = cx.read(g, source)?;
    let output = g.cell(field(&last, "value"));
    let mark = g.clock();
    cx.w.presentations.transitions.entries.entry(mount).or_default().insert(
        leaf,
        Entry {
            ready,
            enter_seen,
            appear_pending: false,
            thing,
            source,
            output,
            mark,
            last,
            pending: None,
            pending_from: None,
            from_animation: None,
            run: None,
            vsync: false,
            due: None,
        },
    );
    Ok(())
}
pub(crate) fn read(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    leaf: Leaf,
    resolved: Value,
) -> EvalResult<Value> {
    if !potential(cx, thing) {
        return Ok(resolved);
    }
    let mount =
        cx.w.thing(thing).ok_or_else(|| EvalError::new("R7011", "The thing is not mounted."))?.mount_seq;
    if !cx.w.presentations.transitions.entries.contains_key(&mount) {
        // Seed every potentially authored animatable source at this mount's
        // initial layout, including values not queried by its current paint.
        // The compiled source list includes both layers and every spread source.
        let leaves: Vec<_> =
            cx.w.thing(thing)
                .and_then(|t| cx.w.program.def(t.def))
                .into_iter()
                .flat_map(|def| {
                    def.leaves.leaves().iter().copied().filter(|leaf| {
                        crate::motion::progress::eligible(*leaf)
                            && !crate::motion::progress::frame_leaf(*leaf)
                            && !def.leaves.of(*leaf).is_empty()
                    })
                })
                .collect();
        for leaf in leaves {
            watch(cx, g, thing, mount, leaf)?;
        }
        seed_enter(cx, g, thing, mount)?;
    }
    watch(cx, g, thing, mount, leaf)?;
    let first = !super::frame::FIELDS.contains(&leaf)
        && cx
            .w
            .presentations
            .transitions
            .entries
            .get(&mount)
            .and_then(|entries| entries.get(&leaf))
            .is_some_and(|entry| entry.ready && !entry.enter_seen);
    if first {
        enter(cx, g, mount, leaf, false);
        if cx.w.presentations.transitions.active.contains(&(mount, leaf))
            && let Some(now) = super::clock::frame_time(&cx.w.presentations.clocks)
        {
            frame_one(cx, g, mount, leaf, now);
        }
    }
    let (source, output) = {
        let entry = &cx.w.presentations.transitions.entries[&mount][&leaf];
        (entry.source, entry.output)
    };
    cx.read(g, source)?;
    cx.read(g, output)
}
pub(crate) fn committed(cx: &mut Cx<'_>, g: &mut G) {
    let Some(reports) =
        cx.w.presentations.transitions.reports.as_ref().map(|reports| Reports(reports.0.clone()))
    else {
        return;
    };
    for owner in read_reports::take_touched(cx.w, g, &reports) {
        let Some(mount) =
            cx.w.things.get(owner as usize).and_then(|entry| entry.rec.as_ref()).map(|thing| thing.mount_seq)
        else {
            continue;
        };
        let Some((thing, was_visible)) =
            cx.w.presentations
                .transitions
                .entries
                .get(&mount)
                .filter(|entries| entries.values().any(|entry| !g.unchanged_since(entry.source, entry.mark)))
                .and_then(|entries| entries.values().next())
                .map(|entry| (entry.thing, field(&entry.last, "visible") == Value::Boolean(true)))
        else {
            continue;
        };
        let visible =
            props::effective(cx, g, thing, leaf!("existence.visible")).ok() == Some(Value::Boolean(true));
        let appeared = !was_visible && visible;
        if was_visible && !visible {
            super::exit::hidden(cx, g, thing);
        } else if appeared {
            super::exit::resumed(cx, thing);
        }
        if appeared && let Err(error) = seed_enter(cx, g, thing, mount) {
            let origin = cx.w.thing_origin(thing);
            cx.w.report(error.code, error.message, origin);
        }
        let watched: Vec<_> =
            cx.w.presentations
                .transitions
                .entries
                .get(&mount)
                .into_iter()
                .flat_map(|entries| entries.iter())
                .filter(|(_, entry)| appeared || !g.unchanged_since(entry.source, entry.mark))
                .map(|(leaf, entry)| {
                    (
                        *leaf,
                        entry.source,
                        entry.ready,
                        entry.run.as_ref().is_some_and(|run| run.kind == Kind::Enter),
                    )
                })
                .collect();
        for (leaf, source, ready, entering) in watched {
            let Ok(current) = cx.read(g, source) else {
                continue;
            };
            let mark = g.clock();
            let enter_config = if entering && visible {
                match enter_endpoint(cx, g, thing, leaf, &current) {
                    Ok(Some(_)) => Some(enter_fields(&current)),
                    _ => None,
                }
            } else {
                None
            };
            if let Some(entry) =
                cx.w.presentations
                    .transitions
                    .entries
                    .get_mut(&mount)
                    .and_then(|entries| entries.get_mut(&leaf))
            {
                if !ready {
                    entry.last = current;
                    entry.mark = mark;
                    entry.pending = None;
                    entry.pending_from = None;
                    entry.from_animation = None;
                    entry.run = None;
                    entry.vsync = false;
                    entry.due = None;
                    g.write(entry.output, field(&entry.last, "value"));
                    continue;
                }
                let changed = field(&entry.last, "value") != field(&current, "value");
                let stopped = enabled(&entry.last) && !enabled(&current);
                entry.last = current.clone();
                entry.mark = mark;
                if entering && (!visible || enter_config.is_none()) {
                    entry.run = None;
                    entry.pending = None;
                    entry.pending_from = None;
                    entry.from_animation = None;
                    entry.vsync = false;
                    entry.due = None;
                    g.write(entry.output, field(&current, "value"));
                    cx.w.presentations.transitions.active.remove(&(mount, leaf));
                } else if changed || stopped {
                    entry.pending = Some(enter_config.unwrap_or(current));
                    entry.pending_from = None;
                    cx.w.presentations.transitions.active.insert((mount, leaf));
                }
            }
            if appeared {
                if super::frame::FIELDS.contains(&leaf) {
                    if let Some(entry) =
                        cx.w.presentations
                            .transitions
                            .entries
                            .get_mut(&mount)
                            .and_then(|entries| entries.get_mut(&leaf))
                    {
                        entry.appear_pending = true;
                    }
                } else {
                    enter(cx, g, mount, leaf, true);
                }
            }
        }
    }
}
struct Sample {
    value: Value,
    velocity: f64,
    delta: f64,
    done: bool,
    vsync: bool,
    due: Option<f64>,
}
fn finite(value: f64) -> EvalResult<f64> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(EvalError::new("R7004", "Transition arithmetic produced a non-finite number."))
    }
}
fn sample(run: &Run, now: f64, leaf: Leaf) -> EvalResult<Sample> {
    let elapsed = finite(now - run.start - run.delay)?;
    let delta = crate::motion::value::delta(&run.from, &run.to)?;
    if elapsed < 0.0 {
        return Ok(Sample {
            value: run.from.clone(),
            velocity: 0.0,
            delta,
            done: false,
            vsync: false,
            due: Some(finite(run.start + run.delay)?),
        });
    }
    let shadows = leaf.entry().and_then(|entry| entry.ty) == Some("list<Shadow>");
    if delta == 0.0 || !crate::motion::value::can_interpolate(&run.from, &run.to, shadows) {
        return Ok(Sample {
            value: run.to.clone(),
            velocity: 0.0,
            delta,
            done: true,
            vsync: false,
            due: None,
        });
    }
    if run.duration <= 0.0 {
        return Ok(Sample {
            value: run.to.clone(),
            velocity: 0.0,
            delta,
            done: true,
            vsync: false,
            due: None,
        });
    }
    if run.duration / 1000.0 == 0.0 {
        return Err(EvalError::new("R7004", "Transition frequency is not representable."));
    }
    let spring = matches!(&run.easing,Value::Symbol(name) if &**name=="spring");
    let local = finite(elapsed / run.duration)?;
    let (p, velocity, done) = if spring {
        let sample =
            crate::motion::easing::spring(elapsed / 1000.0, run.duration / 1000.0, run.bounce, run.velocity);
        (sample.position, sample.velocity, sample.settled)
    } else {
        let u = local.clamp(0.0, 1.0);
        (
            crate::motion::easing::sample(&run.easing, u, run.bounce),
            crate::motion::easing::velocity(&run.easing, u, run.duration / 1000.0),
            local >= 1.0,
        )
    };
    finite(p)?;
    finite(velocity)?;
    let start_step = matches!(&run.easing,Value::Symbol(name) if &**name=="step-start");
    let end_step = matches!(&run.easing,Value::Symbol(name) if &**name=="step-end");
    let done = done || start_step && elapsed > 0.0;
    let value = if done {
        run.to.clone()
    } else {
        crate::motion::value::interpolate(&run.from, &run.to, p, true, shadows)?
    };
    Ok(Sample {
        value,
        velocity: if done { 0.0 } else { velocity },
        delta,
        done,
        vsync: !done && !end_step,
        due: if !done && end_step { Some(finite(run.start + run.delay + run.duration)?) } else { None },
    })
}
fn frame_one(cx: &mut Cx<'_>, g: &mut G, mount: u64, leaf: Leaf, now: f64) {
    let Some(mut entry) =
        cx.w.presentations.transitions.entries.get_mut(&mount).and_then(|entries| entries.remove(&leaf))
    else {
        return;
    };
    let outcome = (|| -> EvalResult<Sample> {
        if let Some(pending) = entry.pending.take() {
            let origin = entry.pending_from.take();
            let frozen = match entry.from_animation.take() {
                Some(snapshot) => snapshot.sample(now, leaf)?,
                None => None,
            };
            let current = if let Some(value) = origin {
                Sample { value, velocity: 0.0, delta: 0.0, done: false, vsync: false, due: None }
            } else if let Some(sample) = frozen {
                Sample {
                    value: sample.value,
                    velocity: sample.velocity,
                    delta: sample.delta,
                    done: false,
                    vsync: false,
                    due: None,
                }
            } else {
                match &entry.run {
                    Some(run) => sample(run, now, leaf)?,
                    None => Sample {
                        value: cx.read(g, entry.output)?,
                        velocity: 0.0,
                        delta: 0.0,
                        done: true,
                        vsync: false,
                        due: None,
                    },
                }
            };
            let target = field(&pending, "value");
            let kind = if matches!(field(&pending,"kind"),Value::Symbol(name) if &*name=="enter") {
                Kind::Enter
            } else {
                Kind::Change
            };
            if enabled(&pending) || kind == Kind::Enter {
                let delta = crate::motion::value::delta(&current.value, &target)?;
                let velocity =
                    if delta == 0.0 { 0.0 } else { finite(current.velocity * current.delta / delta)? };
                entry.run = Some(Run {
                    kind,
                    from: current.value,
                    to: target,
                    start: now,
                    duration: numeric(&field(&pending, "duration")),
                    delay: numeric(&field(&pending, "delay")),
                    easing: field(&pending, "easing"),
                    bounce: numeric(&field(&pending, "bounce")),
                    velocity,
                });
            } else {
                entry.run = None;
                return Ok(Sample {
                    value: target,
                    velocity: 0.0,
                    delta: 0.0,
                    done: true,
                    vsync: false,
                    due: None,
                });
            }
        }
        match &entry.run {
            Some(run) => sample(run, now, leaf),
            None => Ok(Sample {
                value: field(&entry.last, "value"),
                velocity: 0.0,
                delta: 0.0,
                done: true,
                vsync: false,
                due: None,
            }),
        }
    })();
    match outcome {
        Ok(sample) => {
            g.write(entry.output, sample.value);
            entry.vsync = sample.vsync;
            entry.due = sample.due;
            if sample.done {
                entry.run = None;
                cx.w.presentations.transitions.active.remove(&(mount, leaf));
            }
        }
        Err(error) => {
            let origin = cx.w.thing_origin(entry.thing);
            cx.w.report(error.code, error.message, origin);
            g.write(entry.output, field(&entry.last, "value"));
            entry.run = None;
            entry.vsync = false;
            entry.due = None;
            cx.w.presentations.transitions.active.remove(&(mount, leaf));
        }
    }
    cx.w.presentations.transitions.entries.entry(mount).or_default().insert(leaf, entry);
}
pub(crate) fn frame(cx: &mut Cx<'_>, g: &mut G, now: f64) {
    let active: Vec<_> = cx.w.presentations.transitions.active.iter().copied().collect();
    for (mount, leaf) in active {
        frame_one(cx, g, mount, leaf, now);
    }
}
pub(crate) fn schedule(transitions: &Transitions) -> (bool, Option<f64>) {
    let mut vsync = false;
    let mut due = None::<f64>;
    for (mount, leaf) in &transitions.active {
        if let Some(entry) = transitions.entries.get(mount).and_then(|entries| entries.get(leaf)) {
            vsync |= entry.vsync || entry.pending.is_some();
            if let Some(next) = entry.due {
                due = Some(due.map_or(next, |prior| prior.min(next)));
            }
        }
    }
    (vsync, due)
}
pub(crate) fn forget(cx: &mut Cx<'_>, g: &mut G, mount: u64) {
    cx.w.presentations.transitions.remounts.remove(&mount);
    cx.w.presentations.transitions.prepared.remove(&mount);
    cx.w.presentations.transitions.appeared.remove(&mount);
    cx.w.presentations.transitions.returns.retain(|(owner, _), _| *owner != mount);
    cx.w.presentations.transitions.initial.remove(&mount);
    if let Some(entries) = cx.w.presentations.transitions.entries.remove(&mount) {
        for (leaf, entry) in entries {
            cx.w.presentations.transitions.active.remove(&(mount, leaf));
            cx.remove_node(g, entry.source);
            g.remove(entry.output);
        }
    }
}

/// Called only when the layout owner has no dirty inputs. Initial geometry
/// feedback updates baselines, then the same remaining-pass loop validates
/// any changed presentation. No extra task, pass budget or scene scan.
pub(crate) fn layout_settled(cx: &mut Cx<'_>, g: &mut G) -> bool {
    let initial = std::mem::take(&mut cx.w.presentations.transitions.initial);
    let mut changed = false;
    for mount in initial {
        if let Some(thing) =
            cx.w.presentations
                .transitions
                .entries
                .get(&mount)
                .and_then(|entries| entries.values().next())
                .map(|entry| entry.thing)
            && let Err(error) = seed_enter(cx, g, thing, mount)
        {
            let origin = cx.w.thing_origin(thing);
            cx.w.report(error.code, error.message, origin);
        }
        let watched: Vec<_> =
            cx.w.presentations
                .transitions
                .entries
                .get(&mount)
                .into_iter()
                .flat_map(|entries| entries.iter())
                .map(|(leaf, entry)| (*leaf, entry.source, entry.output))
                .collect();
        let mut mount_changed = false;
        for (leaf, source, output) in watched {
            let Ok(value) = cx.read(g, source) else {
                continue;
            };
            let mark = g.clock();
            mount_changed |= g.write(output, field(&value, "value"));
            if let Some(entry) =
                cx.w.presentations
                    .transitions
                    .entries
                    .get_mut(&mount)
                    .and_then(|entries| entries.get_mut(&leaf))
            {
                entry.last = value;
                entry.mark = mark;
            }
        }
        if mount_changed {
            cx.w.presentations.transitions.initial.insert(mount);
        } else {
            let leaves: Vec<_> =
                cx.w.presentations
                    .transitions
                    .entries
                    .get(&mount)
                    .into_iter()
                    .flat_map(|entries| entries.keys().copied())
                    .collect();
            if let Some(entries) = cx.w.presentations.transitions.entries.get_mut(&mount) {
                for entry in entries.values_mut() {
                    entry.ready = true;
                }
            }
            let outputs: Vec<_> = leaves
                .iter()
                .filter_map(|leaf| {
                    cx.w.presentations
                        .transitions
                        .entries
                        .get(&mount)
                        .and_then(|entries| entries.get(leaf))
                        .map(|entry| entry.output)
                })
                .collect();
            let before: Vec<_> =
                outputs.into_iter().map(|output| (output, cx.read(g, output).ok())).collect();
            for leaf in leaves {
                enter(cx, g, mount, leaf, false);
            }
            if let Some(now) = super::clock::frame_time(&cx.w.presentations.clocks) {
                let leaves: Vec<_> =
                    cx.w.presentations
                        .transitions
                        .entries
                        .get(&mount)
                        .into_iter()
                        .flat_map(|entries| entries.keys().copied())
                        .collect();
                for leaf in leaves {
                    if cx.w.presentations.transitions.active.contains(&(mount, leaf)) {
                        frame_one(cx, g, mount, leaf, now);
                    }
                }
            }
            for (output, old) in before {
                changed |= cx.read(g, output).ok() != old;
            }
        }
        changed |= mount_changed;
    }
    changed
}

pub(super) fn animation_stopped(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    leaf: Leaf,
    snapshot: super::animation::Snapshot,
) {
    let Some(mount) = cx.w.thing(thing).map(|t| t.mount_seq) else {
        return;
    };
    let Some((source, ready)) =
        cx.w.presentations
            .transitions
            .entries
            .get(&mount)
            .and_then(|entries| entries.get(&leaf))
            .map(|entry| (entry.source, entry.ready))
    else {
        return;
    };
    if !ready {
        return;
    }
    let Ok(current) = cx.read(g, source) else {
        return;
    };
    if !enabled(&current) {
        return;
    }
    if let Some(entry) =
        cx.w.presentations.transitions.entries.get_mut(&mount).and_then(|entries| entries.get_mut(&leaf))
    {
        entry.pending = Some(current);
        entry.from_animation = Some(snapshot);
        cx.w.presentations.transitions.active.insert((mount, leaf));
    }
}

/// Frame targets are measured after actual layout, including flow/anchors.
pub(super) fn settled_frame(cx: &mut Cx<'_>, g: &mut G, mount: u64, now: f64, settled: bool, jump: bool) {
    for leaf in super::frame::FIELDS {
        let Some((source, mark, ready, thing, entering)) =
            cx.w.presentations.transitions.entries.get(&mount).and_then(|entries| entries.get(&leaf)).map(
                |entry| {
                    (
                        entry.source,
                        entry.mark,
                        entry.ready,
                        entry.thing,
                        entry.run.as_ref().is_some_and(|run| run.kind == Kind::Enter),
                    )
                },
            )
        else {
            continue;
        };
        if !ready || jump || !g.unchanged_since(source, mark) {
            let Ok(current) = cx.read(g, source) else {
                continue;
            };
            let mark = g.clock();
            let enter_config = if entering {
                match enter_endpoint(cx, g, thing, leaf, &current) {
                    Ok(Some(_)) => Some(enter_fields(&current)),
                    _ => None,
                }
            } else {
                None
            };
            if let Some(entry) =
                cx.w.presentations
                    .transitions
                    .entries
                    .get_mut(&mount)
                    .and_then(|entries| entries.get_mut(&leaf))
            {
                if !ready || jump {
                    entry.last = current;
                    entry.mark = mark;
                    entry.pending = None;
                    entry.pending_from = None;
                    entry.from_animation = None;
                    entry.run = None;
                    entry.vsync = false;
                    entry.due = None;
                    entry.ready = settled;
                    if jump {
                        entry.enter_seen = true;
                        entry.appear_pending = false;
                    }
                    g.write(entry.output, field(&entry.last, "value"));
                    cx.w.presentations.transitions.active.remove(&(mount, leaf));
                } else {
                    let changed = field(&entry.last, "value") != field(&current, "value");
                    let stopped = enabled(&entry.last) && !enabled(&current);
                    entry.last = current.clone();
                    entry.mark = mark;
                    if changed || stopped {
                        entry.pending = Some(enter_config.unwrap_or(current));
                        entry.pending_from = None;
                        cx.w.presentations.transitions.active.insert((mount, leaf));
                    }
                }
            }
        }
        if settled && !jump && cx.w.presentations.transitions.returns.contains_key(&(mount, leaf)) {
            arm_return(cx, g, mount, leaf);
        }
        if settled && !jump {
            let force =
                cx.w.presentations
                    .transitions
                    .entries
                    .get_mut(&mount)
                    .and_then(|entries| entries.get_mut(&leaf))
                    .is_some_and(|entry| {
                        let force = entry.appear_pending;
                        entry.appear_pending = false;
                        force
                    });
            enter(cx, g, mount, leaf, force);
        }
        if cx.w.presentations.transitions.active.contains(&(mount, leaf)) {
            frame_one(cx, g, mount, leaf, now);
        }
    }
}

fn enter_fields(current: &Value) -> Value {
    let mut fields = Record::with_capacity(7);
    for (key, value) in [
        ("value", field(current, "value")),
        ("covered", Value::Boolean(true)),
        ("duration", field(current, "enter_duration")),
        ("delay", field(current, "enter_delay")),
        ("easing", field(current, "enter_easing")),
        ("bounce", field(current, "bounce")),
        ("kind", Value::symbol("enter")),
    ] {
        fields.insert(key.into(), value);
    }
    Value::record(fields)
}
fn seed_enter(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, mount: u64) -> EvalResult<()> {
    let map = props::leaf(cx, g, thing, leaf!("motion.transition.enter.from"))?;
    let Value::Record(map) = map else {
        return Ok(());
    };
    let mut leaves = BTreeSet::new();
    for (key, _) in map.iter() {
        if let Some(targets) = crate::schema::covered_leaves(key) {
            leaves.extend(targets.into_iter().filter(|leaf| {
                crate::motion::progress::eligible(*leaf) && !crate::motion::progress::frame_leaf(*leaf)
            }));
        }
    }
    for leaf in leaves {
        watch(cx, g, thing, mount, leaf)?;
    }
    Ok(())
}
/// Returns a real typed enter endpoint only for an actual appearing key.
fn enter_endpoint(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    leaf: Leaf,
    current: &Value,
) -> EvalResult<Option<Value>> {
    let map = field(current, "enter_from");
    let mut reader = super::Reader { cx, g, thing };
    crate::motion::progress::map_value(&mut reader, leaf, &map)
}
fn enter(cx: &mut Cx<'_>, g: &mut G, mount: u64, leaf: Leaf, force: bool) {
    let Some((thing, current, seen)) =
        cx.w.presentations
            .transitions
            .entries
            .get(&mount)
            .and_then(|entries| entries.get(&leaf))
            .map(|entry| (entry.thing, entry.last.clone(), entry.enter_seen))
    else {
        return;
    };
    if seen && !force {
        return;
    }
    if let Some(entry) =
        cx.w.presentations.transitions.entries.get_mut(&mount).and_then(|entries| entries.get_mut(&leaf))
    {
        entry.enter_seen = true;
    }
    // This is the actual running destination root, including a package's
    // initial entry. Overlay roots are separate mountings, not this root.
    if cx.w.root == Some(thing) || field(&current, "visible") != Value::Boolean(true) {
        return;
    }
    let from = match enter_endpoint(cx, g, thing, leaf, &current) {
        Ok(Some(value)) => value,
        Ok(None) => return,
        Err(error) => {
            let origin = cx.w.thing_origin(thing);
            cx.w.report(error.code, error.message, origin);
            return;
        }
    };
    let handoff =
        cx.w.presentations.transitions.remounts.get_mut(&mount).and_then(|values| values.remove(&leaf));
    if cx.w.presentations.transitions.remounts.get(&mount).is_some_and(BTreeMap::is_empty) {
        cx.w.presentations.transitions.remounts.remove(&mount);
    }
    let from = handoff.unwrap_or(from);
    let pending = enter_fields(&current);
    if let Some(entry) =
        cx.w.presentations.transitions.entries.get_mut(&mount).and_then(|entries| entries.get_mut(&leaf))
    {
        entry.pending = Some(pending);
        entry.pending_from = Some(from);
        entry.from_animation = None;
        cx.w.presentations.transitions.active.insert((mount, leaf));
    }
}

struct Return {
    from: Value,
    exit: Value,
}
/// The physical owner's real current value returns through the existing
/// source/target/output transition cells. No source leaf is overwritten.
pub(crate) fn restore(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    from: Vec<(Leaf, Value)>,
    exit: &crate::motion::exit::Exit,
) {
    let Some(mount) = cx.w.thing(thing).map(|thing| thing.mount_seq) else {
        return;
    };
    if !exit.hidden {
        let potential =
            cx.w.thing(thing)
                .and_then(|thing| cx.w.program.def(thing.def))
                .is_some_and(|def| !def.leaves.of(leaf!("motion.transition.enter.from")).is_empty());
        if potential {
            cx.w.presentations.transitions.remounts.insert(mount, from.into_iter().collect());
        }
        return;
    }
    if props::effective(cx, g, thing, leaf!("existence.visible")).ok() != Some(Value::Boolean(true)) {
        return;
    }
    let mut fields = Record::with_capacity(7);
    fields.insert("duration".into(), Value::Duration(exit.duration));
    fields.insert("delay".into(), Value::Duration(exit.delay));
    fields.insert("easing".into(), exit.easing.clone());
    fields.insert("bounce".into(), Value::Number(exit.bounce));
    fields.insert("covered".into(), Value::Boolean(true));
    fields.insert("kind".into(), Value::symbol("enter"));
    fields.insert("reversed".into(), Value::Boolean(exit.reversed));
    let fallback = Value::record(fields);
    for (leaf, from) in from {
        if let Err(error) = watch(cx, g, thing, mount, leaf) {
            let origin = cx.w.thing_origin(thing);
            cx.w.report(error.code, error.message, origin);
            continue;
        }
        cx.w.presentations.transitions.returns.insert((mount, leaf), Return { from, exit: fallback.clone() });
        if !super::frame::FIELDS.contains(&leaf) {
            arm_return(cx, g, mount, leaf);
            if let Some(now) = super::clock::frame_time(&cx.w.presentations.clocks) {
                frame_one(cx, g, mount, leaf, now);
            }
        }
    }
}
fn arm_return(cx: &mut Cx<'_>, g: &mut G, mount: u64, leaf: Leaf) {
    let Some((thing, source)) =
        cx.w.presentations
            .transitions
            .entries
            .get(&mount)
            .and_then(|entries| entries.get(&leaf))
            .map(|entry| (entry.thing, entry.source))
    else {
        return;
    };
    let Some(returned) = cx.w.presentations.transitions.returns.remove(&(mount, leaf)) else {
        return;
    };
    let current = match cx.read(g, source) {
        Ok(value) => value,
        Err(error) => {
            let origin = cx.w.thing_origin(thing);
            cx.w.report(error.code, error.message, origin);
            return;
        }
    };
    let pending = match enter_endpoint(cx, g, thing, leaf, &current) {
        Ok(Some(_)) => enter_fields(&current),
        Ok(None) => {
            if field(&returned.exit, "reversed") == Value::Boolean(true) {
                let origin = cx.w.thing_origin(thing);
                cx.w.report(
                    "R7403",
                    "Reusing a reversed exit curve without enter timing is not implemented.".into(),
                    origin,
                );
                return;
            }
            let Value::Record(fields) = returned.exit else {
                return;
            };
            let mut fields = fields.as_ref().clone();
            fields.insert("value".into(), field(&current, "value"));
            Value::record(fields)
        }
        Err(error) => {
            let origin = cx.w.thing_origin(thing);
            cx.w.report(error.code, error.message, origin);
            return;
        }
    };
    if let Some(entry) =
        cx.w.presentations.transitions.entries.get_mut(&mount).and_then(|entries| entries.get_mut(&leaf))
    {
        entry.ready = true;
        entry.enter_seen = true;
        entry.appear_pending = false;
        entry.last = current;
        entry.mark = g.clock();
        entry.pending = Some(pending);
        entry.pending_from = Some(returned.from);
        entry.from_animation = None;
        entry.run = None;
        cx.w.presentations.transitions.active.insert((mount, leaf));
    }
}

/// The pipeline supplies only its actual visible/layout window after source
/// geometry converges. A never-consumed hidden or culled actor is not scanned.
pub(crate) fn prepare_appearances(cx: &mut Cx<'_>, g: &mut G, things: &[ThingRef]) {
    for &thing in things {
        if !potential(cx, thing) {
            continue;
        }
        let Some(mount) = cx.w.thing(thing).map(|thing| thing.mount_seq) else {
            continue;
        };
        if cx.w.presentations.transitions.prepared.contains(&mount) {
            continue;
        }
        let result = (|| -> EvalResult<()> {
            let duration = props::leaf(cx, g, thing, leaf!("motion.transition.duration"))?;
            if numeric(&duration) > 0.0 {
                let leaves: Vec<_> =
                    cx.w.thing(thing)
                        .and_then(|thing| cx.w.program.def(thing.def))
                        .into_iter()
                        .flat_map(|def| {
                            def.leaves.leaves().iter().copied().filter(|leaf| {
                                crate::motion::progress::eligible(*leaf)
                                    && !super::frame::FIELDS.contains(leaf)
                                    && !def.leaves.of(*leaf).is_empty()
                            })
                        })
                        .collect();
                for leaf in leaves {
                    watch(cx, g, thing, mount, leaf)?;
                }
            }
            seed_enter(cx, g, thing, mount)
        })();
        match result {
            Ok(()) => {
                cx.w.presentations.transitions.prepared.insert(mount);
            }
            Err(error) => {
                let origin = cx.w.thing_origin(thing);
                cx.w.report(error.code, error.message, origin);
            }
        }
    }
}
pub(crate) fn appeared(w: &mut super::super::world::World, thing: ThingRef) {
    if let Some(mount) = w.thing(thing).map(|thing| thing.mount_seq) {
        w.presentations.transitions.remounts.remove(&mount);
        if potential_world(w, thing) {
            w.presentations.transitions.appeared.insert(mount);
        }
    }
}

impl Transitions {
    #[cfg(test)]
    pub(in crate::runtime) fn oracle_snapshot<'a>(
        &'a self,
        o: &super::super::oracle::Observer<'a>,
    ) -> super::super::oracle::OracleValue {
        use super::super::oracle::{boolean, optional, real, record, sequence, text, uint};
        let key =
            |&(mount, leaf): &(u64, Leaf)| record([("mount", uint(mount)), ("leaf", text(leaf.path()))]);
        record([
            (
                "entries",
                sequence(self.entries.iter().flat_map(|(&mount, entries)| {
                    entries.iter().map(move |(leaf, e)| {
                        record([
                            ("mount", uint(mount)),
                            ("leaf", text(leaf.path())),
                            ("thing", o.thing_semantic(e.thing)),
                            ("ready", boolean(e.ready)),
                            ("enter_seen", boolean(e.enter_seen)),
                            ("appear_pending", boolean(e.appear_pending)),
                            ("last", o.value(&e.last)),
                            ("pending", optional(e.pending.as_ref(), |v| o.value(v))),
                            ("pending_from", optional(e.pending_from.as_ref(), |v| o.value(v))),
                            ("from_animation", optional(e.from_animation.as_ref(), |v| v.oracle_snapshot(o))),
                            (
                                "run",
                                optional(e.run.as_ref(), |run| {
                                    record([
                                        (
                                            "kind",
                                            text(match run.kind {
                                                Kind::Change => "change",
                                                Kind::Enter => "enter",
                                            }),
                                        ),
                                        ("from", o.value(&run.from)),
                                        ("to", o.value(&run.to)),
                                        ("start", real(run.start)),
                                        ("duration", real(run.duration)),
                                        ("delay", real(run.delay)),
                                        ("easing", o.value(&run.easing)),
                                        ("bounce", real(run.bounce)),
                                        ("velocity", real(run.velocity)),
                                    ])
                                }),
                            ),
                            ("vsync", boolean(e.vsync)),
                            ("due", optional(e.due, real)),
                        ])
                    })
                })),
            ),
            ("active", sequence(self.active.iter().map(key))),
            ("initial", sequence(self.initial.iter().map(|&v| uint(v)))),
            ("prepared", sequence(self.prepared.iter().map(|&v| uint(v)))),
            ("appeared", sequence(self.appeared.iter().map(|&v| uint(v)))),
            (
                "returns",
                sequence(self.returns.iter().map(|(k, v)| {
                    record([("key", key(k)), ("from", o.value(&v.from)), ("exit", o.value(&v.exit))])
                })),
            ),
            (
                "remounts",
                sequence(self.remounts.iter().map(|(&mount, values)| {
                    record([
                        ("mount", uint(mount)),
                        (
                            "values",
                            sequence(values.iter().map(|(leaf, v)| {
                                record([("leaf", text(leaf.path())), ("value", o.value(v))])
                            })),
                        ),
                    ])
                })),
            ),
            ("pending_reports", o.reported_things(self.reports.as_ref())),
        ])
    }
}
