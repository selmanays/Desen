//! Reactive native TX13 ranges share the runtime's real readout-cell owner.
use super::scope::Cx;
use super::world::{G, NodeKind};
use crate::eval::EvalResult;
use crate::reactive::NodeId;
use crate::text::selection::{End, Range};
use crate::value::{Record, ThingRef, Value};

pub(super) const PATH: &str = "content.text.selection.range";
// This private cell key is never schema/authoring input or a public readout.
pub(super) const SIGNAL: &str = "engine.window-text-selection.signal";

pub(super) fn cells(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) -> Option<(NodeId, NodeId)> {
    if let Some(&signal) = cx.w.thing(thing)?.readouts.get(SIGNAL) {
        let output = *cx.w.thing(thing)?.readouts.get(PATH)?;
        return Some((signal, output));
    }
    let signal = g.cell(Value::None);
    let output = cx.derived(g, NodeKind::WindowTextRange { thing, signal });
    let owner = cx.w.thing_mut(thing)?;
    owner.readouts.insert(SIGNAL, signal);
    owner.readouts.insert(PATH, output);
    Some((signal, output))
}

pub(super) fn set(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, range: Option<Range>) -> bool {
    let Some((signal, _)) = cells(cx, g, thing) else { return false };
    let value = match range {
        None => Value::None,
        Some(range) => {
            let end = match range.end {
                End::Grapheme(end) => Value::Number(end as f64),
                End::TextEnd => Value::None,
            };
            Value::record(
                [
                    ("start".into(), Value::Number(range.start as f64)),
                    ("end".into(), end),
                    (
                        "handles".into(),
                        Value::Number(f64::from(u8::from(range.handles[0]) + 2 * u8::from(range.handles[1]))),
                    ),
                ]
                .into_iter()
                .collect::<Record>(),
            )
        }
    };
    super::transaction::write_kept(cx.w, g, signal, value)
}

pub(super) fn value(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, signal: NodeId) -> EvalResult<Value> {
    let Some(range) = resolved(cx, g, thing, signal)? else { return Ok(Value::None) };
    if range.start == range.end {
        return Ok(Value::None);
    }
    Ok(Value::record(
        [
            ("start".into(), Value::Number(f64::from(range.start))),
            ("end".into(), Value::Number(f64::from(range.end))),
        ]
        .into_iter()
        .collect::<Record>(),
    ))
}

/// An empty endpoint part still owns its actual handle when a selection crosses
/// from its text end into another thing. The public empty range remains none.
pub(super) fn paint(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
) -> Option<crate::text::selection::PaintRange> {
    let &signal = cx.w.thing(thing)?.readouts.get(SIGNAL)?;
    resolved(cx, g, thing, signal).ok().flatten()
}

fn resolved(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    signal: NodeId,
) -> EvalResult<Option<crate::text::selection::PaintRange>> {
    let Value::Record(raw) = cx.read(g, signal)? else { return Ok(None) };
    if super::props::leaf(cx, g, thing, crate::leaf!("content.text.selection.enabled"))?
        != Value::Boolean(true)
        || super::props::leaf(cx, g, thing, crate::leaf!("existence.visible"))? == Value::Boolean(false)
    {
        return Ok(None);
    }
    let Value::Text(text) = super::props::leaf(cx, g, thing, crate::leaf!("content.text.value"))? else {
        return Ok(None);
    };
    let count = crate::unicode::grapheme_count(&text);
    let Some(Value::Number(start)) = raw.get("start") else { return Ok(None) };
    let start = (*start as usize).min(count);
    let end = match raw.get("end") {
        Some(Value::Number(end)) => (*end as usize).min(count),
        Some(Value::None) => count,
        _ => return Ok(None),
    };
    let bits = match raw.get("handles") {
        Some(Value::Number(bits)) => *bits as u8,
        _ => 0,
    };
    let handles = [bits & 1 != 0, bits & 2 != 0];
    if start > end || start == end && !handles.iter().any(|shown| *shown) {
        return Ok(None);
    }
    Ok(Some(crate::text::selection::PaintRange { start: start as u32, end: end as u32, handles }))
}
