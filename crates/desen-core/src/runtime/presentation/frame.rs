//! Settled layout facts feed frame motion without writing authored leaves.
use super::super::props;
use super::super::scope::Cx;
use super::super::world::{G, World};
use crate::base::bytes::Count;
use crate::compile::{LayerKind, Source};
use crate::eval::{EvalError, EvalResult};
use crate::leaf;
use crate::reactive::NodeId;
use crate::schema::Leaf;
use crate::value::{Record, ThingRef, Value};
use std::collections::{BTreeMap, BTreeSet};
pub(super) const FIELDS: [Leaf; 4] = [
    leaf!("geometry.position.x"),
    leaf!("geometry.position.y"),
    leaf!("geometry.size.width"),
    leaf!("geometry.size.height"),
];
#[derive(Clone, Copy)]
pub(crate) struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Environment {
    pub width: f64,
    pub height: f64,
    pub density: f64,
    pub rtl: bool,
}
#[derive(Clone, Copy)]
pub(crate) struct Context {
    pub reference: (f64, f64),
    pub environment: Environment,
    pub time: f64,
    pub settled: bool,
}
struct Entry {
    values: [NodeId; 4],
    context: NodeId,
    override_cell: NodeId,
    environment: Environment,
    release: bool,
}
#[derive(Default)]
pub(crate) struct Frames {
    entries: BTreeMap<u64, Entry>,
    overridden: BTreeSet<u64>,
}
impl Frames {
    pub(super) fn heap_bytes(&self) -> usize {
        use std::mem::size_of;
        Count::Most.map(self.entries.len(), size_of::<u64>(), size_of::<Entry>())
            + Count::Most.map(self.overridden.len(), size_of::<u64>(), 0)
    }
    pub(super) fn mounts(&self) -> impl Iterator<Item = u64> + '_ {
        self.overridden.iter().copied()
    }
}
fn frame_map(value: &Value) -> bool {
    match value {
        Value::Record(map) => map.iter().any(|(key, _)| {
            crate::schema::covered_leaves(key)
                .is_some_and(|leaves| leaves.iter().any(|leaf| FIELDS.contains(leaf)))
        }),
        _ => false,
    }
}
pub(super) fn potential(w: &World, thing: ThingRef) -> bool {
    if w.canvas.is_some() {
        return false;
    }
    let Some(t) = w.thing(thing) else {
        return false;
    };
    let Some(def) = w.program.def(t.def) else {
        return false;
    };
    for leaf in [
        leaf!("motion.transition.properties"),
        leaf!("motion.animation.from"),
        leaf!("motion.animation.to"),
        leaf!("motion.keyframes"),
        leaf!("motion.transition.enter.from"),
        leaf!("motion.transition.exit.to"),
    ] {
        for source in def.leaves.of(leaf) {
            let value = match *source {
                Source::Spread(_) => return true,
                Source::Line(layer, index) => {
                    let owner = if layer == LayerKind::Own { t.def } else { t.template.unwrap_or(t.def) };
                    let Some(line) = w.program.def(owner).and_then(|def| def.layer.props.get(index)) else {
                        continue;
                    };
                    &line.value
                }
            };
            if !value.is_plain() {
                return true;
            }
            if leaf == leaf!("motion.transition.properties") {
                if let Value::List(paths) = value
                    && paths.iter().any(|value| match value {
                        Value::Path(path) | Value::Symbol(path) | Value::Text(path) => {
                            crate::schema::covered_leaves(path)
                                .is_some_and(|leaves| leaves.iter().any(|leaf| FIELDS.contains(leaf)))
                        }
                        _ => true,
                    })
                {
                    return true;
                }
            } else if leaf == leaf!("motion.keyframes") {
                if let Value::List(frames) = value
                    && frames.iter().any(|frame| match frame {
                        Value::Record(frame) => frame.get("values").is_some_and(frame_map),
                        _ => false,
                    })
                {
                    return true;
                }
            } else if frame_map(value) {
                return true;
            }
        }
    }
    false
}
fn index(leaf: Leaf) -> EvalResult<usize> {
    FIELDS
        .iter()
        .position(|field| *field == leaf)
        .ok_or_else(|| EvalError::new("R7005", "The leaf is not a frame field."))
}
pub(super) fn resolved(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> EvalResult<Value> {
    let mount =
        cx.w.thing(thing)
            .map(|t| t.mount_seq)
            .ok_or_else(|| EvalError::new("R7011", "The thing is not mounted."))?;
    let slot = index(leaf)?;
    let cell =
        cx.w.presentations
            .frames
            .entries
            .get(&mount)
            .map(|entry| entry.values[slot])
            .ok_or_else(|| EvalError::new("R7011", "No settled frame is available."))?;
    cx.read(g, cell)
}
fn length(value: &Value, reference: f64) -> Option<f64> {
    match value {
        Value::Number(value) => Some(*value),
        Value::Length { px, pct } => Some(px + pct / 100.0 * reference),
        _ => None,
    }
}
pub(super) fn convert(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    leaf: Leaf,
    value: Value,
) -> EvalResult<Value> {
    let slot = index(leaf)?;
    let mount =
        cx.w.thing(thing)
            .map(|t| t.mount_seq)
            .ok_or_else(|| EvalError::new("R7011", "The thing is not mounted."))?;
    let context =
        cx.w.presentations
            .frames
            .entries
            .get(&mount)
            .map(|entry| entry.context)
            .ok_or_else(|| EvalError::new("R7011", "No settled containing box is available."))?;
    let context = cx.read(g, context)?;
    let Value::Record(context) = context else {
        return Err(EvalError::new("R7005", "The frame context is invalid."));
    };
    let field = |key| match context.get(key) {
        Some(Value::Number(value)) => Ok(*value),
        _ => Err(EvalError::new("R7005", "The containing frame dimension is missing.")),
    };
    let reference = if slot == 0 || slot == 2 { field("width")? } else { field("height")? };
    let source = context
        .get(["source_x", "source_y", "source_width", "source_height"][slot])
        .cloned()
        .ok_or_else(|| EvalError::new("R7005", "The actual settled source frame field is missing."))?;
    if let Value::Symbol(mode) = &value
        && matches!(&**mode, "fill" | "fit")
    {
        if value == source {
            return resolved(cx, g, thing, leaf);
        }
        return Err(EvalError::not_implemented(
            "Resolving a changed fill/fit motion endpoint through the containing layout",
        ));
    }
    let mut number = length(&value, reference)
        .ok_or_else(|| EvalError::new("R7015", "The frame endpoint is not a resolved length."))?;
    if slot < 2 {
        let anchor = props::leaf(cx, g, thing, leaf!("geometry.position.anchor.to"))?;
        if !anchor.is_none() {
            return resolved(cx, g, thing, leaf);
        }
        let mode = props::leaf(cx, g, thing, leaf!("geometry.position"))?;
        if matches!(mode,Value::Symbol(name) if &*name=="sticky")
            && length(&value, reference) != length(&source, reference)
        {
            return Err(EvalError::not_implemented(
                "Resolving a changed sticky motion endpoint through the containing layout",
            ));
        }
        let origin = field(if slot == 0 { "origin_x" } else { "origin_y" })?;
        number += origin;
    } else {
        let (min, max) = if slot == 2 {
            (leaf!("geometry.size.min.width"), leaf!("geometry.size.max.width"))
        } else {
            (leaf!("geometry.size.min.height"), leaf!("geometry.size.max.height"))
        };
        let minimum = props::leaf(cx, g, thing, min)?;
        let maximum = props::leaf(cx, g, thing, max)?;
        number = number.max(0.0);
        if let Some(maximum) = length(&maximum, reference) {
            number = number.min(maximum);
        }
        if let Some(minimum) = length(&minimum, reference) {
            number = number.max(minimum);
        }
    }
    if !number.is_finite() {
        return Err(EvalError::new("R7004", "Frame endpoint arithmetic is not finite."));
    }
    Ok(Value::Number(number))
}
pub(super) fn suppressed(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) -> EvalResult<bool> {
    let Some(mount) = cx.w.thing(thing).map(|t| t.mount_seq) else {
        return Ok(false);
    };
    let Some(cell) = cx.w.presentations.frames.entries.get(&mount).map(|entry| entry.override_cell) else {
        return Ok(false);
    };
    Ok(cx.read(g, cell)? == Value::Boolean(true))
}
pub(in crate::runtime) fn begin(frames: &mut Frames) {
    for mount in &frames.overridden {
        if let Some(entry) = frames.entries.get_mut(mount) {
            entry.release = true;
        }
    }
}
pub(super) fn release(cx: &mut Cx<'_>, g: &mut G) {
    let ready: Vec<_> =
        cx.w.presentations
            .frames
            .overridden
            .iter()
            .copied()
            .filter(|mount| cx.w.presentations.frames.entries.get(mount).is_some_and(|entry| entry.release))
            .collect();
    for mount in ready {
        if let Some(entry) = cx.w.presentations.frames.entries.get_mut(&mount) {
            g.write(entry.override_cell, Value::Boolean(false));
            entry.release = false;
        }
        cx.w.presentations.frames.overridden.remove(&mount);
    }
}
pub(super) fn schedule(w: &World) -> bool {
    w.presentations.frames.overridden.iter().any(|mount| {
        w.presentations.nodes.get(mount).is_some_and(|nodes| {
            nodes.iter().any(|(leaf, record)| FIELDS.contains(leaf) && record.gate_active)
        })
    })
}
pub(crate) fn painted(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    rect: Rect,
    context: Context,
) -> EvalResult<Rect> {
    let Context { reference, environment, time: now, settled } = context;
    if !potential(cx.w, thing) {
        return Ok(rect);
    }
    let mount =
        cx.w.thing(thing)
            .map(|t| t.mount_seq)
            .ok_or_else(|| EvalError::new("R7011", "The thing is not mounted."))?;
    let values = [rect.x, rect.y, rect.width, rect.height];
    let mut context = Record::with_capacity(8);
    context.insert("width".into(), Value::Number(reference.0));
    context.insert("height".into(), Value::Number(reference.1));
    for (slot, leaf) in FIELDS.into_iter().enumerate() {
        let source = props::leaf(cx, g, thing, leaf)?;
        if slot < 2 {
            let reference = if slot == 0 { reference.0 } else { reference.1 };
            let offset = length(&source, reference).ok_or_else(|| {
                EvalError::new("R7005", "The actual settled source offset is not a length.")
            })?;
            context.insert(
                (if slot == 0 { "origin_x" } else { "origin_y" }).into(),
                Value::Number(values[slot] - offset),
            );
        }
        context.insert(["source_x", "source_y", "source_width", "source_height"][slot].into(), source);
    }
    let context = Value::record(context);
    let changed_environment = if let Some(entry) = cx.w.presentations.frames.entries.get_mut(&mount) {
        let changed = entry.environment != environment;
        entry.environment = environment;
        for (cell, value) in entry.values.iter().zip(values) {
            g.write(*cell, Value::Number(value));
        }
        g.write(entry.context, context);
        changed
    } else {
        let entry = Entry {
            values: values.map(|value| g.cell(Value::Number(value))),
            context: g.cell(context),
            override_cell: g.cell(Value::Boolean(false)),
            environment,
            release: false,
        };
        cx.w.presentations.frames.entries.insert(mount, entry);
        false
    };
    for leaf in FIELDS {
        let value = resolved(cx, g, thing, leaf)?;
        super::transition::read(cx, g, thing, leaf, value)?;
    }
    super::transition::settled_frame(cx, g, mount, now, settled, changed_environment);
    if changed_environment {
        if let Some(entry) = cx.w.presentations.frames.entries.get_mut(&mount) {
            g.write(entry.override_cell, Value::Boolean(true));
            entry.release = false;
        }
        cx.w.presentations.frames.overridden.insert(mount);
    }
    let mut painted = [0.0; 4];
    for (slot, leaf) in FIELDS.into_iter().enumerate() {
        painted[slot] = match super::read(cx, g, thing, leaf)? {
            Value::Number(value) => value,
            _ => return Err(EvalError::new("R7005", "The presented frame field is not numeric.")),
        };
    }
    Ok(Rect { x: painted[0], y: painted[1], width: painted[2].max(0.0), height: painted[3].max(0.0) })
}
pub(super) fn forget(cx: &mut Cx<'_>, g: &mut G, mount: u64) {
    cx.w.presentations.frames.overridden.remove(&mount);
    if let Some(entry) = cx.w.presentations.frames.entries.remove(&mount) {
        for cell in entry.values.into_iter().chain([entry.context, entry.override_cell]) {
            g.remove(cell);
        }
    }
}

impl Frames {
    #[cfg(test)]
    pub(in crate::runtime) fn oracle_snapshot<'a>(
        &'a self,
        o: &super::super::oracle::Observer<'a>,
    ) -> super::super::oracle::OracleValue {
        use super::super::oracle::{boolean, real, record, sequence, uint};
        record([
            ("overridden", sequence(self.overridden.iter().map(|&v| uint(v)))),
            (
                "entries",
                sequence(
                    self.entries
                        .iter()
                        .filter(|(mount, e)| e.release || self.overridden.contains(mount))
                        .map(|(&mount, e)| {
                            record([
                                ("mount", uint(mount)),
                                ("values", sequence(e.values.iter().map(|&n| o.stored(n)))),
                                ("context", o.stored(e.context)),
                                ("override", o.stored(e.override_cell)),
                                ("release", boolean(e.release)),
                                (
                                    "environment",
                                    record([
                                        ("width", real(e.environment.width)),
                                        ("height", real(e.environment.height)),
                                        ("density", real(e.environment.density)),
                                        ("rtl", boolean(e.environment.rtl)),
                                    ]),
                                ),
                            ])
                        }),
                ),
            ),
        ])
    }
}
