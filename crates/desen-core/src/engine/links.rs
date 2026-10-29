//! Link ranges share paragraph geometry with text paint and selection (TX12).

use super::pipeline::Pipeline;
use super::scene::ThingId;
use super::tree::Tree;
use crate::layout;
use crate::value::Value;
use desen_frame::Point;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub(super) struct Link {
    pub index: usize,
    pub start: usize,
    pub end: usize,
    pub url: Rc<str>,
}

pub(super) fn read(value: &Value, count: usize) -> Vec<Link> {
    let Value::List(runs) = value else { return Vec::new() };
    let mut out = Vec::new();
    for (index, run) in runs.iter().enumerate() {
        let Value::Record(run) = run else { continue };
        let Some(Value::Text(url)) = run.get("link") else { continue };
        let offset = |key| match run.get(key) {
            Some(Value::Number(n)) if n.is_finite() => Some(n.max(0.0).min(count as f64).floor() as usize),
            _ => None,
        };
        let (Some(start), Some(end)) = (offset("start"), offset("end")) else { continue };
        if start < end {
            out.push(Link { index, start, end, url: Rc::clone(url) });
        }
    }
    out.sort_by_key(|link| (link.start, link.end, link.index));
    out
}

pub(super) fn visible(pipeline: &Pipeline, thing: ThingId) -> impl Iterator<Item = &Link> {
    let entry = pipeline.entry_of(thing);
    let paragraph = entry.and_then(|e| pipeline.measurer.as_ref()?.paragraph(e.node));
    let shown = entry.is_some_and(|e| e.facts.shown && e.text.is_some_and(|s| !s.kind.is_input()));
    pipeline
        .links
        .get(&thing)
        .into_iter()
        .flatten()
        .filter(move |link| shown && paragraph.is_some_and(|p| p.range_visible(link.start, link.end)))
}

pub(super) fn at(pipeline: &Pipeline, thing: ThingId, point: Point) -> Option<Link> {
    let entry = pipeline.entry_of(thing)?;
    if !entry.facts.shown || !entry.facts.active || entry.text.is_none_or(|s| s.kind.is_input()) {
        return None;
    }
    let laid = pipeline.layout.node(entry.node)?;
    let local =
        Tree::new(pipeline).local_point(thing, layout::Point::new(f64::from(point.x), f64::from(point.y)))?;
    let point = layout::Point::new(local.x - laid.content_box.x, local.y - laid.content_box.y);
    let paragraph = pipeline.measurer.as_ref()?.paragraph(entry.node)?;
    let links = pipeline.links.get(&thing)?;
    let mut rects = Vec::new();
    links
        .iter()
        .filter(|link| {
            rects.clear();
            paragraph.range_rects(link.start, link.end, &mut rects);
            rects.iter().any(|r| {
                point.x >= r.x && point.x < r.x + r.width && point.y >= r.y && point.y < r.y + r.height
            })
        })
        .max_by_key(|link| link.index)
        .cloned()
}

pub(super) fn bounds(pipeline: &Pipeline, thing: ThingId, link: &Link) -> Option<layout::Rect> {
    let entry = pipeline.entry_of(thing)?;
    let content = pipeline.layout.node(entry.node)?.content_box;
    let paragraph = pipeline.measurer.as_ref()?.paragraph(entry.node)?;
    let mut rects = Vec::new();
    paragraph.range_rects(link.start, link.end, &mut rects);
    let mut bounds: Option<layout::Rect> = None;
    for r in rects {
        let r = pipeline
            .geometry()
            .painted_rect(
                thing,
                layout::Rect::new(r.x + content.x, r.y + content.y, r.width, r.height),
                super::scene::Space::Local,
                super::scene::Space::Viewport,
            )
            .ok()?;
        bounds = Some(match bounds {
            None => r,
            Some(b) => {
                let x = b.x.min(r.x);
                let y = b.y.min(r.y);
                layout::Rect::new(
                    x,
                    y,
                    (b.x + b.width).max(r.x + r.width) - x,
                    (b.y + b.height).max(r.y + r.height) - y,
                )
            }
        });
    }
    bounds
}
