//! The laid-out things as the interaction components see them: the
//! `PointerTree`, `FocusTree` and `ScrollTree` of the top layer, over the
//! pipeline's entries of the last layout pass and their facts.

use std::collections::BTreeMap;

use desen_frame::{Point, Rect};

use crate::interaction::focus::{FocusScope, FocusTree};
use crate::interaction::pointer::{ClaimOffer, PointerTree};
use crate::interaction::scroll::{ScrollAxis, ScrollTree, Scroller, pan_target};
use crate::layout::{self, Direction};

use super::facts::ScrollSources;
use super::pipeline::{Entry, Pipeline};
use super::scene::ThingId;

/// The top layer's things, read-only.
#[derive(Clone, Copy)]
pub struct Tree<'a> {
    pub pipeline: &'a Pipeline,
}

impl<'a> Tree<'a> {
    pub fn new(pipeline: &'a Pipeline) -> Self {
        Tree { pipeline }
    }

    fn entry(&self, id: ThingId) -> Option<&'a Entry> {
        self.pipeline
            .index_of(id)
            .filter(|&index| self.pipeline.input_allowed(index))
            .and_then(|index| self.pipeline.entries.get(index))
    }

    /// The thing's painted border box in viewport px, if it was laid out.
    pub fn bounds_of(&self, id: ThingId) -> Option<Rect> {
        let r = self.viewport_bounds(id)?;
        Some(Rect::new(r.x as f32, r.y as f32, r.width as f32, r.height as f32))
    }

    /// [`Tree::bounds_of`] in f64 px, as layout computes it (L14).
    pub fn viewport_bounds(&self, id: ThingId) -> Option<layout::Rect> {
        let node = self.entry(id)?.node;
        self.pipeline.painted_bounds(id, node).ok()
    }

    /// A point in viewport px converted to the thing's local px.
    pub fn to_local(&self, id: ThingId, point: Point) -> Option<Point> {
        let p = layout::Point::new(f64::from(point.x), f64::from(point.y));
        let q = self.local_point(id, p)?;
        Some(Point { x: q.x as f32, y: q.y as f32 })
    }

    /// [`Tree::to_local`] in f64 px.
    pub fn local_point(&self, id: ThingId, point: layout::Point) -> Option<layout::Point> {
        self.pipeline
            .geometry()
            .painted_point(id, point, super::scene::Space::Viewport, super::scene::Space::Local)
            .ok()
    }

    /// The layer root: the first listed thing.
    pub fn root_thing(&self) -> Option<ThingId> {
        self.pipeline.input_root.or_else(|| self.pipeline.entries.first().map(|e| e.thing))
    }

    /// Whether the thing is listed and every ancestor resolves to visible.
    pub fn shown(&self, id: ThingId) -> bool {
        self.entry(id).is_some_and(|e| e.facts.shown)
    }

    /// Effective `existence.enabled`.
    pub fn active(&self, id: ThingId) -> bool {
        self.entry(id).is_some_and(|e| e.facts.active)
    }

    /// The ancestors-or-self of a thing, innermost first.
    pub fn chain(&self, id: ThingId) -> impl Iterator<Item = ThingId> + '_ {
        std::iter::successors(Some(id).filter(|&t| self.entry(t).is_some()), move |&t| {
            PointerTree::parent(self, t)
        })
    }
}

impl PointerTree for Tree<'_> {
    type Id = ThingId;

    fn parent(&self, id: ThingId) -> Option<ThingId> {
        let parent = self.entry(id)?.parent?;
        self.pipeline.entries.get(parent).map(|e| e.thing)
    }

    fn mounted(&self, id: ThingId) -> bool {
        self.entry(id).is_some()
    }

    fn enabled(&self, id: ThingId) -> bool {
        self.active(id)
    }

    fn can_receive(&self, id: ThingId) -> bool {
        self.entry(id).is_some_and(|e| e.facts.shown && e.facts.active)
    }

    fn claims(&self, id: ThingId) -> ClaimOffer {
        let Some(entry) = self.entry(id) else { return ClaimOffer::default() };
        let facts = &entry.facts;
        let text_input = facts.input.as_ref().is_some_and(|i| i.editable);
        let selectable = facts.selectable && entry.text.is_some_and(|s| !s.kind.is_input());
        ClaimOffer {
            movable: facts.editable_subtree && facts.movable.is_some(),
            movable_axes: match facts.movable {
                Some(ScrollAxis::Horizontal) => (true, false),
                Some(ScrollAxis::Vertical) => (false, true),
                Some(ScrollAxis::Both) => (true, true),
                None => (false, false),
            },
            resizable: facts.editable_subtree && facts.resizable.is_some(),
            draggable: facts.draggable,
            reorder_child: facts.editable_subtree
                && entry.position.in_flow()
                && entry.parent.and_then(|parent| self.pipeline.entries.get(parent)).is_some_and(|parent| {
                    parent.facts.reorderable
                        && self.pipeline.tree.style(parent.node).is_some_and(|style| {
                            matches!(
                                style.flow,
                                layout::Flow::Horizontal
                                    | layout::Flow::Vertical
                                    | layout::Flow::Wrap { .. }
                                    | layout::Flow::Grid { .. }
                            )
                        })
                }),
            text_selection: text_input || selectable,
            pan: facts.scroll.map(|s| s.pan).unwrap_or_default(),
        }
    }

    fn touch_pan(&self, from: ThingId, direction: Point) -> Option<ThingId> {
        pan_target(layout::Point::new(f64::from(direction.x), f64::from(direction.y)), Some(from), self)
    }
}

impl FocusTree for Tree<'_> {
    type Id = ThingId;

    fn root(&self) -> ThingId {
        self.root_thing().unwrap_or_default()
    }

    fn parent(&self, id: ThingId) -> Option<ThingId> {
        PointerTree::parent(self, id)
    }

    fn child_count(&self, id: ThingId) -> usize {
        self.pipeline.index_of(id).map_or(0, |i| self.pipeline.children_of(i).len())
    }

    fn child(&self, id: ThingId, index: usize) -> Option<ThingId> {
        let i = self.pipeline.index_of(id)?;
        let child = *self.pipeline.children_of(i).get(index)?;
        self.pipeline.entries.get(child).map(|e| e.thing)
    }

    fn focusable(&self, id: ThingId) -> bool {
        self.entry(id).is_some_and(|e| e.facts.can_focus())
    }

    fn focus_order(&self, id: ThingId) -> f64 {
        self.entry(id).map_or(0.0, |e| e.facts.focus_order)
    }

    fn scope(&self, id: ThingId) -> Option<FocusScope<ThingId>> {
        self.entry(id).filter(|e| e.facts.shown).and_then(|e| e.facts.focus_scope)
    }

    fn link_stops(&self, id: ThingId) -> u32 {
        if self.active(id) {
            super::links::visible(self.pipeline, id).count().min(u32::MAX as usize) as u32
        } else {
            0
        }
    }

    fn selected(&self, id: ThingId) -> bool {
        self.entry(id).is_some_and(|entry| entry.facts.item_selected)
    }

    fn bounds(&self, id: ThingId) -> Rect {
        self.bounds_of(id).unwrap_or_default()
    }

    fn rtl(&self, id: ThingId) -> bool {
        self.entry(id).is_some_and(|e| e.direction == Direction::Rtl)
    }
}

impl ScrollTree for Tree<'_> {
    type Id = ThingId;

    fn parent(&self, id: ThingId) -> Option<ThingId> {
        PointerTree::parent(self, id)
    }

    fn scroller(&self, id: ThingId) -> Option<Scroller> {
        let entry = self.entry(id)?;
        let facts = entry.facts.scroll?;
        if !(entry.facts.shown && entry.facts.active) {
            return None;
        }
        let state = self.pipeline.layout.node(entry.node)?.scroll?;
        let viewport = self.viewport_bounds(id)?;
        Some(Scroller {
            axis: facts.axis,
            viewport,
            content: layout::Point::new(state.content_size.width, state.content_size.height),
            offset: state.offset,
            zoom: state.zoom,
            zoom_min: facts.zoom_min,
            zoom_max: facts.zoom_max,
            zoom_origin_center: facts.zoom_origin_center,
            unbounded: facts.unbounded,
            chain: facts.chain,
            offset_one_way: facts.sources.offset_one_way(),
            zoom_one_way: facts.sources.zoom_one_way(),
            rtl: entry.direction == Direction::Rtl,
        })
    }
}

/// The scrollers as a built-in that runs after its input's dispatch routes
/// on them: the handlers ran first and what they wrote shows at once (07
/// §4.1 item 1, S8 item 2), so a scroller in `sources` takes the sources
/// its `scroll.offset` and `scroll.zoom.value` have now over those the last
/// layout pass read.
pub struct Sourced<'a> {
    pub tree: Tree<'a>,
    pub sources: BTreeMap<ThingId, ScrollSources>,
}

impl ScrollTree for Sourced<'_> {
    type Id = ThingId;

    fn parent(&self, id: ThingId) -> Option<ThingId> {
        ScrollTree::parent(&self.tree, id)
    }

    fn scroller(&self, id: ThingId) -> Option<Scroller> {
        let mut scroller = self.tree.scroller(id)?;
        if let Some(sources) = self.sources.get(&id) {
            scroller.offset_one_way = sources.offset_one_way();
            scroller.zoom_one_way = sources.zoom_one_way();
        }
        Some(scroller)
    }
}
