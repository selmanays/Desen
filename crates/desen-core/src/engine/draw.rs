//! Paint (spec 07 §2.2 step 7): the laid-out things into the paint tree in
//! paint order, the Frame, and the hit list from the painted geometry
//! (06 §4.12).

use desen_frame::{Cursor, Frame, Rgba8, Size};

use crate::base::hash::WordMap;
use crate::layout::{self, Direction, PositionMode};
use crate::leaf;
use crate::paint::{
    Decoration, GlyphOutline, GlyphSource, Highlight, Node, NodeId as PaintId, Point64, Rect64, Scroll,
    ScrollbarAxis, Scrollbars, Text, TextRun, Window,
};
use crate::text::FontRegistry;
use crate::text::input::InputGeometry;
use crate::text::paragraph::{Affinity, DecorationLine, DecorationSpan, GlyphLine, TextBox};
use crate::value::Value;

use super::cursor::{CursorFacts, from_symbol};
use super::hit::{HitNode, HitShape};
use super::pipeline::{Pipeline, SceneLeaves, View};
use super::scene::{Geometry, Scene, ThingId};
use super::style::{Leaves, visuals};

#[cfg(test)]
std::thread_local! {
    static DRAW_PREPARES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Mounted entries examined by per-draw setup, excluding layout work.
#[cfg(test)]
pub(super) fn take_draw_prepares() -> usize {
    DRAW_PREPARES.with(|count| count.replace(0))
}

/// A focused text input's editing state, which the engine holds (schema/03
/// I1–I3, I9): the pipeline shows `display` instead of the input's value
/// and draws the selection, the caret and the preedit underline.
#[derive(Debug, Clone, PartialEq)]
pub struct Editing {
    pub thing: ThingId,
    /// The value with any preedit (NFC).
    pub display: String,
    /// The selected byte range of `display`; empty when only the caret shows.
    pub selection: (usize, usize),
    /// The caret's byte offset in `display`.
    pub caret: usize,
    /// The caret is lit in this frame (CARET_BLINK, 07 §17).
    pub caret_lit: bool,
    /// The focused touch editing session shows its selection handles.
    pub touch_handles: bool,
    /// A touch selection endpoint is held by the active drag claim.
    pub selection_handle_drag: bool,
    /// The preedit's byte range in `display` (I3).
    pub preedit: Option<(usize, usize)>,
    /// The input's own scroll offset (I9), in its content px.
    pub scroll: Point64,
}

/// What P3–P5 need about a painted thing, next to its hit node.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Painted {
    pub thing: ThingId,
    pub cursor: CursorFacts,
}

/// The leaf values one paint of a thing read, reused while the scene
/// reports none of its handles touched (`Scene::take_touched`).
pub(super) struct DrawRead {
    thing: ThingId,
    native: Option<std::rc::Rc<crate::runtime::native_values::NativeValues>>,
    native_text: Option<std::rc::Rc<super::text::CapturedText>>,
    vector_geometry: Option<std::rc::Rc<crate::paint::vectors::Geometry>>,
    canvas: Option<std::rc::Rc<super::canvas::Prepared>>,
    boolean_shape: Option<std::rc::Rc<crate::paint::booleans::Shape>>,
    /// The scene clock after the read, and the tracked leaves' handles.
    mark: Option<u64>,
    resolved: Option<crate::runtime::ResolvedReads>,
    tracked: Vec<crate::schema::Leaf>,
    values: Vec<(crate::schema::Leaf, Value)>,
    /// The scene reported its handles as touched since.
    pub(super) touched: bool,
    /// The reports' era it was last known current in (`Pipeline::draw_era`):
    /// reports of an earlier era may have gone elsewhere.
    era: u64,
    /// This paint used the retained values.
    pub(super) used: bool,
}

impl DrawRead {
    /// The boxed record, its owned buffers and the native Value byte bound.
    /// Handle ledger allocations are counted by their request owner.
    #[cfg(test)]
    pub(super) fn retained_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        use std::mem::size_of;
        let DrawRead {
            thing: _,
            native,
            native_text,
            vector_geometry,
            canvas,
            boolean_shape,
            mark: _,
            resolved,
            tracked,
            values,
            touched: _,
            era: _,
            used: _,
        } = self;
        size_of::<Self>()
            + canvas.as_ref().map_or(0, |canvas| super::canvas::Prepared::shared_heap(canvas, count, seen))
            + boolean_shape
                .as_ref()
                .map_or(0, |shape| crate::paint::booleans::Shape::shared_heap(shape, count, seen))
            + tracked.capacity() * size_of::<crate::schema::Leaf>()
            + values.capacity() * size_of::<(crate::schema::Leaf, Value)>()
            + resolved.as_ref().map_or(0, |read| read.retained_heap_bytes(count, seen))
            + values.iter().map(|(_, value)| value.bytes(seen, count)).sum::<usize>()
            + native.as_ref().map_or(0, |values| {
                crate::runtime::native_values::NativeValues::shared_heap(values, count, seen)
            })
            + vector_geometry
                .as_ref()
                .map_or(0, |value| crate::paint::vectors::Geometry::shared_heap(value, count, seen))
            + native_text
                .as_ref()
                .map_or(0, |value| super::text::CapturedText::shared_heap(value, count, seen))
    }
}

/// Compare a real retained record's native byte bound with its allocations.
/// Called after the existing dormant-cache assertion; not a new BASE-green test.
#[cfg(test)]
pub(super) fn assert_record_byte_bounds() {
    use crate::base::bytes::Count;
    use crate::base::hash::WordSet;
    use desen_counting_allocator::held;
    use std::rc::Rc;
    for len in [0_usize, 1, 32, 256] {
        let before = held();
        let values = (0..len)
            .map(|index| {
                let record = crate::value::Record::from_iter([
                    (Rc::from("title"), Value::Text(Rc::from(format!("paint {index}")))),
                    (Rc::from("nested"), Value::list(vec![Value::Number(index as f64)])),
                ]);
                (crate::leaf!("appearance.fill.color"), Value::record(record))
            })
            .collect();
        let read = Box::new(DrawRead {
            thing: 1,
            native: None,
            canvas: None,
            boolean_shape: None,
            vector_geometry: Some(crate::paint::vectors::Geometry::read(
                Rc::from(format!("M0 0 {}", "L1 1 ".repeat(len))),
                None,
            )),
            native_text: Some(Rc::new(super::text::CapturedText {
                display: Some(Rc::from(format!("captured {len}"))),
                kind: crate::text::paragraph::ParagraphKind::Text,
                placeholder: false,
                secure: false,
                shown: true,
            })),
            mark: None,
            resolved: None,
            tracked: vec![crate::leaf!("appearance.fill.color"); len],
            values,
            touched: false,
            era: 0,
            used: true,
        });
        let allocated = usize::try_from(held() - before).unwrap();
        let least = read.retained_heap_bytes(Count::Least, &mut WordSet::default());
        let most = read.retained_heap_bytes(Count::Most, &mut WordSet::default());
        assert!(least <= allocated && allocated <= most, "{len}: {least} <= {allocated} <= {most}");
        drop(read);
        assert_eq!(held(), before, "the record fixture leaked");
    }
}

/// A paint's leaves: the values of the thing's last paint while they read
/// the same, else the scene's, recorded for the next paint.
struct PaintLeaves<'p, 's, 'g> {
    scene: SceneLeaves<'s, 'g>,
    replay: Option<&'p [(crate::schema::Leaf, Value)]>,
    /// Where the next leaf of a replay is, when this paint reads the leaves
    /// in the last paint's order.
    next: usize,
    /// A fresh read's values, in the order read.
    record: Vec<(crate::schema::Leaf, Value)>,
    /// A leaf the last paint did not read: this paint keeps no record.
    missed: bool,
    native_bindings: Option<Vec<(crate::schema::Leaf, Option<Value>)>>,
}

impl Leaves for PaintLeaves<'_, '_, '_> {
    fn shaping_error(&mut self, error: crate::text::FontError) {
        self.scene.shaping_error(error);
    }

    fn canvas_picture(
        &mut self,
        source: &Value,
        density: f64,
    ) -> crate::eval::EvalResult<Option<crate::raster::Resolved>> {
        self.scene.canvas_picture(source, density)
    }

    fn text_selection_range(&mut self) -> Option<crate::text::selection::PaintRange> {
        self.scene.text_selection_range()
    }
    fn vector_document(
        &mut self,
        source: &Value,
    ) -> crate::eval::EvalResult<Option<std::rc::Rc<crate::paint::svg::Document>>> {
        self.scene.vector_document(source)
    }

    fn leaf(&mut self, leaf: crate::schema::Leaf) -> Value {
        if let Some(values) = self.replay {
            let at = match values.get(self.next) {
                Some((read, _)) if *read == leaf => Some(self.next),
                _ => values.iter().position(|(read, _)| *read == leaf),
            };
            if let Some(at) = at
                && let Some((_, value)) = values.get(at)
            {
                self.next = at + 1;
                if let Some(bindings) = &mut self.native_bindings {
                    bindings.push((leaf, Some(value.clone())));
                }
                return value.clone();
            }
            self.missed = true;
        }
        #[cfg(test)]
        PAINT_READS.with(|reads| reads.set(reads.get() + 1));
        let value = self.scene.leaf(leaf);
        if let Some(bindings) = &mut self.native_bindings {
            bindings.push((leaf, Some(value.clone())));
        }
        // A replay miss is a real read too. Keep just those new values;
        // an unchanged complete replay still clones no record payload.
        self.record.push((leaf, value.clone()));
        value
    }

    fn consumes(&mut self, leaf: crate::schema::Leaf) {
        if let Some(bindings) = &mut self.native_bindings {
            bindings.push((leaf, None));
        }
    }

    fn thing_id(&self, thing: crate::value::ThingRef) -> Option<ThingId> {
        self.scene.thing_id(thing)
    }

    fn bind_source(&mut self, leaf: crate::schema::Leaf) -> crate::runtime::BindSource {
        self.scene.bind_source(leaf)
    }
}

#[cfg(test)]
std::thread_local! {
    static DRAW_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static PAINT_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Actual entries entered by the paint walk, including rejected entries.
#[cfg(test)]
pub(super) fn take_draw_visits() -> usize {
    DRAW_VISITS.with(|visits| visits.replace(0))
}

/// The leaves paints read from the scene since the last call.
#[cfg(test)]
pub(super) fn take_paint_reads() -> usize {
    PAINT_READS.with(|reads| reads.replace(0))
}

/// Glyph outlines when the fonts did not load: nothing to draw.
struct NoGlyphs;

impl GlyphSource for NoGlyphs {
    fn outline(&mut self, _face: u32, _glyph: u32) -> GlyphOutline {
        GlyphOutline::default()
    }
}

/// The frame size in device px for a view.
pub fn device_size(view: &View) -> Size {
    let side = |logical: f64| {
        let px = (logical * view.density).round();
        if px.is_finite() && px > 0.0 { px.min(f64::from(u32::MAX)) as u32 } else { 0 }
    };
    Size { width: side(view.viewport.width), height: side(view.viewport.height) }
}

/// PA1: radii longer than their side shrink together.
fn fit_radii(width: f64, height: f64, radii: [f64; 4]) -> [f64; 4] {
    let [tl, tr, br, bl] = radii;
    let mut factor: f64 = 1.0;
    for (side, sum) in [(width, tl + tr), (height, tr + br), (width, br + bl), (height, bl + tl)] {
        if sum > side && sum > 0.0 {
            factor = factor.min(side.max(0.0) / sum);
        }
    }
    if factor < 1.0 { radii.map(|r| r * factor) } else { radii }
}

fn boolean(value: &Value) -> bool {
    matches!(value, Value::Boolean(true))
}

fn symbol(value: &Value) -> Option<&str> {
    match value {
        Value::Symbol(name) => Some(name),
        _ => None,
    }
}

/// Where each listed thing went in this paint.
#[derive(Debug, Clone, Copy, Default)]
struct Placed {
    frozen: bool,
    in_motion: bool,
    paint: Option<PaintId>,
    hit: Option<usize>,
}

pub(super) struct PreparedPaint {
    placed: WordMap<usize, Placed>,
}

impl Pipeline {
    /// Fills the paint tree and the hit list from the last layout, and
    /// builds the Frame. `None` when nothing changed (09 §3.2 item 14).
    pub fn draw(
        &mut self,
        scene: &mut dyn Scene,
        view: &View,
        now: f64,
        editing: Option<&Editing>,
    ) -> Option<Frame> {
        self.draw_frames(scene, view, now, editing, std::iter::empty())
    }

    pub(super) fn was_painted(&self, thing: ThingId) -> bool {
        self.nodes
            .get(&thing)
            .and_then(|node| self.draws.get(*node as usize))
            .and_then(Option::as_ref)
            .is_some_and(|read| read.thing == thing && read.used)
    }

    pub(super) fn draw_frames<'a>(
        &mut self,
        scene: &mut dyn Scene,
        view: &View,
        now: f64,
        editing: Option<&Editing>,
        frames: impl IntoIterator<Item = (ThingId, &'a crate::paint::FrameSnapshot)>,
    ) -> Option<Frame> {
        let prepared = self.prepare_draw(scene, now, editing);
        self.finish_draw(scene, view, prepared, frames)
    }

    pub(super) fn prepare_draw(
        &mut self,
        scene: &mut dyn Scene,
        now: f64,
        editing: Option<&Editing>,
    ) -> PreparedPaint {
        self.prepare_paint_frontier();
        self.prepare_ghost_order(now);
        // Only materialized records participate in cache maintenance. A
        // mounted but unpainted subtree keeps no leaf-value allocation.
        let draws = &mut self.draws;
        self.draw_nodes.retain(|&node| {
            let Some(read) = draws.get_mut(node as usize).and_then(Option::as_mut) else {
                return false;
            };
            read.used = false;
            true
        });
        self.paint.clear();
        self.hits.clear();
        self.painted.clear();
        self.painted_boxes.clear();
        self.live.caret = None;
        self.live.text_handles = [None; 2];
        self.live.text_caret = None;
        // A paint reuses the leaf values of a thing the scene does not
        // report since its last paint (`DrawRead`).
        let tracker = scene.take_touched(&self.draw_reports, &mut self.touched);
        self.draw_tracked = super::scene::same_tracker(tracker.as_ref(), self.draw_tracker.as_ref());
        if !self.draw_tracked {
            self.draw_era += 1;
        }
        self.draw_tracker = tracker;
        for thing in &self.touched {
            if let Some(read) = self.nodes.get(thing).and_then(|&node| self.draws.get_mut(node as usize))
                && let Some(read) = read.as_mut()
            {
                read.touched = true;
            }
        }
        // Effective visibility is already folded into the current Facts.
        // Placement records are needed only for this paint's visited nodes.
        let mut placed = WordMap::default();
        // Retained starts and children preserve paint order while leaving
        // culled mounted siblings outside this frame's traversal.
        let starts = self.paint_frontier_starts.clone();
        let mut stack = Vec::new();
        for start in starts {
            stack.push(start);
            while let Some(index) = stack.pop() {
                self.draw_one(scene, index, &mut placed, now, editing);
                if placed.get(&index).is_some_and(|slot| slot.frozen) {
                    continue;
                }
                if placed.get(&index).is_none_or(|slot| slot.paint.is_none()) {
                    continue;
                }
                stack.extend(self.paint_children_of(index).iter().rev().copied());
            }
        }
        let draws = &mut self.draws;
        self.draw_nodes.retain(|&node| {
            let Some(slot) = draws.get_mut(node as usize) else { return false };
            if slot.as_ref().is_some_and(|read| read.used) {
                true
            } else {
                *slot = None;
                false
            }
        });
        self.resolve_vector_booleans(scene, &placed);
        PreparedPaint { placed }
    }

    /// Only this frame's materialized vector owners and their real operands.
    /// Runtime child order, including a fixed overlay, is distinct from z order.
    fn resolve_vector_booleans(&mut self, scene: &mut dyn Scene, placed: &WordMap<usize, Placed>) {
        use crate::paint::booleans::Shape;
        let mut owners: Vec<_> = placed
            .iter()
            .filter_map(|(&index, slot)| {
                let node = slot.paint.and_then(|id| self.paint.node(id.index()))?;
                node.boolean.as_ref().map(|_| index)
            })
            .collect();
        if owners.is_empty() {
            return;
        }
        owners.sort_by_key(|&index| std::cmp::Reverse(self.entries[index].depth));
        let owner_set: crate::base::hash::WordSet<_> = owners.iter().copied().collect();
        for &index in &owners {
            let Some(slot) = placed.get(&index) else { continue };
            if slot.frozen {
                continue;
            }
            let Some(owner) = slot.paint else { continue };
            let Some(matrix) = self.boolean_painted_matrix(index, placed).and_then(|matrix| matrix.inverse())
            else {
                scene.motion_error("R7403", "A vector boolean owner has no invertible actual painted matrix");
                continue;
            };
            let operation = match self.paint.node(owner.index()).and_then(|node| node.boolean.as_ref()) {
                Some(paint) => paint.operation,
                None => continue,
            };
            let mut children = Vec::new();
            for &child in self.children_of(index) {
                let Some(slot) = placed.get(&child) else { continue };
                let Some(node) = slot.paint.and_then(|id| self.paint.node(id.index())) else { continue };
                let Some(child_matrix) = self.boolean_painted_matrix(child, placed) else { continue };
                let relative = matrix.then_apply(&child_matrix);
                if let Some(shape) = Shape::node(node, crate::paint::Point64::default(), relative.0) {
                    children.push(shape);
                }
            }
            let shape = Shape::Boolean { operation, children };
            let previous = self
                .draws
                .get(self.entries[index].node as usize)
                .and_then(Option::as_ref)
                .and_then(|read| read.boolean_shape.as_ref());
            let shape = match previous {
                Some(previous) if **previous == shape => previous.clone(),
                _ => std::rc::Rc::new(shape),
            };
            if let Some(paint) = self.paint.node_mut(owner.index()).and_then(|node| node.boolean.as_mut()) {
                paint.shape = Some(shape.clone());
            }
            if let Some(read) = self.draws.get_mut(self.entries[index].node as usize).and_then(Option::as_mut)
            {
                read.boolean_shape = Some(shape);
            }
        }
        for (&index, slot) in placed {
            let mut parent = self.entries[index].parent;
            let mut suppressed = false;
            while let Some(index) = parent {
                if owner_set.contains(&index) {
                    suppressed = true;
                    break;
                }
                parent = self.entries[index].parent;
            }
            if suppressed {
                if let Some(node) = slot.paint.and_then(|id| self.paint.node_mut(id.index())) {
                    node.boolean_suppressed = true;
                }
                if let Some(hit) = slot.hit.and_then(|hit| self.hits.get_mut(hit)) {
                    hit.hittable = false;
                }
            }
        }
    }
    fn boolean_painted_matrix(
        &self,
        index: usize,
        placed: &WordMap<usize, Placed>,
    ) -> Option<layout::Matrix> {
        let slot = placed.get(&index)?;
        if let Some(matrix) = slot
            .hit
            .and_then(|hit| self.hits.get(hit))
            .and_then(|hit| hit.shape)
            .and_then(|shape| shape.inverse.inverse())
        {
            return Some(matrix);
        }
        // Retained exits have no live hit owner. Their current native paint
        // records still carry the real projected rect/transform/scroll chain.
        let node = slot.paint?;
        self.paint.local_to_root(node.index()).map(layout::Matrix)
    }

    pub(super) fn source_frame_context(
        &self,
        prepared: &PreparedPaint,
        thing: ThingId,
    ) -> Option<crate::paint::FrameContext> {
        let index = self.index_of(thing)?;
        let placed = prepared.placed.get(&index)?;
        placed.paint?;
        let entry = self.entries.get(index)?;
        let laid = self.layout.node(entry.node)?;
        // This is the same current presentation chain used by hit testing.
        let matrix = match self.painted_boxes.get(&entry.node) {
            Some(painted) => painted.matrix,
            None => self.layout.local_to_viewport(&self.tree, entry.node).ok()?,
        };
        let content = layout::Matrix::translate(laid.content_box.x, laid.content_box.y);
        Some(crate::paint::FrameContext { matrix: matrix.then_apply(&content).0, snap: !placed.in_motion })
    }

    pub(super) fn finish_draw<'a>(
        &mut self,
        scene: &mut dyn Scene,
        view: &View,
        prepared: PreparedPaint,
        frames: impl IntoIterator<Item = (ThingId, &'a crate::paint::FrameSnapshot)>,
    ) -> Option<Frame> {
        let PreparedPaint { placed } = prepared;
        let mut frame_errors = Vec::new();
        for (thing, frame) in frames {
            let Some(index) = self.index_of(thing) else { continue };
            let Some(paint) = placed.get(&index).and_then(|slot| slot.paint) else { continue };
            let Some(laid) = self.entries.get(index).and_then(|entry| self.layout.node(entry.node)) else {
                continue;
            };
            let content = laid.content_box;
            let frame = crate::paint::FrameContent {
                frame: frame.clone(),
                rect: Rect64::new(content.x, content.y, content.width, content.height),
            };
            if self.paint.set_frame(paint, frame).is_err() {
                frame_errors.push((thing, crate::paint::CaptureError::Owner));
            }
        }
        let frame = self.build_prepared(view);
        for (_, message) in self.builder.take_vector_errors() {
            scene.motion_error("R7403", &message);
        }
        for (thing, error) in frame_errors {
            self.builder.frame_error(thing, error);
        }
        scene.finish_image_paint(&self.painted.iter().map(|painted| painted.thing).collect::<Vec<_>>());
        frame
    }

    pub(super) fn recontextualize_frames<'a>(
        &mut self,
        view: &View,
        frames: impl IntoIterator<Item = (ThingId, &'a crate::paint::FrameSnapshot)>,
    ) -> Option<Frame> {
        self.paint.refresh_frames(frames);
        self.build_prepared(view)
    }

    pub(in crate::engine) fn drag_input_basis(&self, density: f64) -> Option<desen_frame::Transform> {
        self.builder.drag_input_basis(density)
    }

    pub(in crate::engine) fn take_prepared_projection(&mut self) -> Option<Box<desen_frame::Layer>> {
        self.builder.take_prepared_projection()
    }

    pub(in crate::engine) fn drag_export_image(
        &self,
        view: &View,
        position: desen_frame::Point,
    ) -> Option<desen_frame::DragImage> {
        self.builder.drag_image(position, view.density)
    }

    fn build_prepared(&mut self, view: &View) -> Option<Frame> {
        let drag = self.drag_preview();
        let window = Window { size: device_size(view), density: view.density };
        match self.measurer.as_ref() {
            Some(measurer) => {
                let mut fonts: &FontRegistry = measurer.fonts();
                self.builder.build_with_drag(&self.paint, window, &mut fonts, drag)
            }
            None => self.builder.build_with_drag(&self.paint, window, &mut NoGlyphs, drag),
        }
    }

    fn draw_one(
        &mut self,
        scene: &mut dyn Scene,
        index: usize,
        placed: &mut WordMap<usize, Placed>,
        now: f64,
        editing: Option<&Editing>,
    ) {
        #[cfg(test)]
        DRAW_VISITS.with(|visits| visits.set(visits.get() + 1));
        let Some(entry) = self.entries.get(index) else { return };
        let parent = entry.parent.and_then(|p| placed.get(&p).copied());
        let ghost = self.ghosts.contains(entry.thing);
        let visible = entry.facts.shown || ghost;
        let fixed = entry.position == PositionMode::Fixed;
        if !fixed && parent.is_some_and(|parent| parent.frozen) {
            return;
        }
        // A thing paints when it is visible, laid out and not a culled
        // virtual item, and its parent painted (a `fixed` thing only needs
        // its logical ancestors visible).
        let paint_parent = if fixed || entry.parent.is_none() {
            None
        } else {
            let Some(id) = parent.and_then(|p| p.paint) else { return };
            Some(id)
        };
        if !visible {
            return;
        }
        if ghost {
            let thing = entry.thing;
            let root = self.paint_ghost(scene, thing, paint_parent, now);
            placed.insert(
                index,
                Placed {
                    frozen: true,
                    in_motion: parent.is_some_and(|parent| parent.in_motion),
                    paint: root,
                    hit: None,
                },
            );
            return;
        }
        let Some(laid) = self.layout.node(entry.node).filter(|n| n.seen && !n.culled) else { return };
        let settled_frame = laid.frame;
        let content = laid.content_box;
        let Some(style) = self.tree.style(entry.node) else { return };
        let padding = layout::physical_pads(style, entry.direction);
        let scroll_state = laid.scroll;
        let parent_scroller = entry.parent.and_then(|p| self.entries.get(p)).is_some_and(|p| p.scroller);
        let rtl = entry.direction == Direction::Rtl;
        let thing = entry.thing;
        let mut shown = entry.text;
        let node_id = entry.node;
        let is_root = entry.parent.is_none();

        let geometry = Geometry::new(&self.tree, &self.layout, &self.nodes, &self.parents, self.live);
        if scene.navigation_covered(thing) && !scene.navigation_visible(&geometry, thing) {
            return;
        }
        let reference = if fixed || is_root {
            self.layout.environment().viewport
        } else {
            let Some(parent) = entry
                .parent
                .and_then(|parent| self.entries.get(parent))
                .and_then(|parent| self.layout.node(parent.node))
            else {
                return;
            };
            let bounds =
                if entry.position == PositionMode::Absolute { parent.frame } else { parent.content_box };
            layout::Size::new(bounds.width, bounds.height)
        };
        let frame = scene.painted_frame(
            &geometry,
            thing,
            settled_frame,
            super::scene::FrameContext {
                reference,
                environment: self.layout.environment(),
                time: now,
                settled: !self.needs_layout(),
            },
        );
        let (frame, navigation_opacity) =
            if is_root || fixed { scene.navigation_projection(thing, frame, rtl, now) } else { (frame, 1.0) };
        let physical_motion = scene.physical_in_motion(thing) || frame != settled_frame;
        let chain_motion = physical_motion || (!fixed && parent.is_some_and(|parent| parent.in_motion));
        let retained = self.draws.get(node_id as usize).is_some_and(Option::is_some);
        let last =
            self.draws.get_mut(node_id as usize).and_then(Option::take).filter(|read| read.thing == thing);
        let era = self.draw_era;
        let current = last.as_ref().is_some_and(|read| {
            (self.draw_tracked && read.era == era && !read.touched && read.resolved.is_some())
                || read.mark.is_some_and(|mark| match &read.resolved {
                    Some(reads) => scene.resolved_reads_unchanged_since(thing, reads, mark),
                    None => scene.unchanged_leaves_since(thing, &read.tracked, mark),
                })
        });
        let mut tracked = Vec::new();
        let native_values_enabled = scene.native_values_enabled(thing)
            || (is_root || fixed) && scene.navigation_snapshot_owner(thing);
        let mut leaves = PaintLeaves {
            scene: SceneLeaves { scene: &mut *scene, geometry: &geometry, thing, read: Some(&mut tracked) },
            replay: last.as_ref().filter(|_| current).map(|read| read.values.as_slice()),
            next: 0,
            record: Vec::new(),
            missed: false,
            native_bindings: native_values_enabled.then(Vec::new),
        };
        if native_values_enabled {
            for leaf in super::style::CONTROL_INPUTS {
                leaves.consumes(leaf);
            }
            for leaf in super::style::TRANSFORM_INPUTS {
                leaves.consumes(leaf);
            }
            for leaf in super::style::IMAGE_INPUTS {
                leaves.consumes(leaf);
            }
            if leaves.scene.scene.has_video(thing) {
                for leaf in super::style::VIDEO_INPUTS {
                    leaves.consumes(leaf);
                }
            }
            leaves.consumes(leaf!("geometry.position.z"));
        }
        let v = visuals(&mut leaves, rtl, frame.width, frame.height);
        let radii = fit_radii(frame.width, frame.height, v.radii);
        let mut node = Node::new(thing, Rect64::new(frame.x, frame.y, frame.width, frame.height));
        let transform_motion = physical_motion && leaves.scene.scene.transform_in_motion(thing);
        node.transform = (transform_motion || !laid.transform.is_identity()).then_some(laid.transform.0);
        node.transform_in_motion = transform_motion;
        node.unscrolled = parent_scroller && entry.position == PositionMode::Absolute;
        node.fill_color = v.fill_color;
        node.fill_gradient = v.fill_gradient;
        node.shadows = &v.shadows;
        node.filters = &v.filters;
        node.blend = v.blend;
        node.blur = v.blur;
        node.backdrop = v.backdrop;
        node.radii = radii;
        node.border = v.border;
        node.clipping = v.clipping;
        node.opacity = v.opacity * navigation_opacity;
        let fill_source = leaves.leaf(leaf!("appearance.fill.image.source"));
        let density = self.layout.environment().density;
        if let Ok(Some(image)) =
            leaves.scene.scene.image(thing, leaf!("appearance.fill.image.source"), &fill_source, density)
        {
            node.fill_image = super::style::fill_image(
                &mut leaves,
                &image,
                Rect64::new(0.0, 0.0, frame.width, frame.height),
                rtl,
            )
            .ok()
            .flatten();
        }
        let source = leaves.leaf(leaf!("content.image.source"));
        if let Ok(Some(image)) =
            leaves.scene.scene.image(thing, leaf!("content.image.source"), &source, density)
        {
            node.image = super::style::content_image(
                &mut leaves,
                &image,
                Rect64::new(content.x, content.y, content.width, content.height),
                rtl,
            );
        }

        if let Some(media) = leaves.scene.scene.video(thing) {
            node.video = super::style::content_video(
                &mut leaves,
                media,
                Rect64::new(content.x, content.y, content.width, content.height),
                rtl,
            );
        }

        let vector = super::vector::read(
            &mut leaves,
            Rect64::new(content.x, content.y, content.width, content.height),
            last.as_ref().and_then(|read| read.vector_geometry.as_ref()),
        );
        let (vector_geometry, vector_error) = match vector {
            Ok(vector) => {
                node.vector = vector.paint;
                node.svg = vector.svg;
                node.boolean = vector.boolean;
                (vector.geometry, None)
            }
            Err(error) => (None, Some(error)),
        };

        let canvas = super::canvas::read(
            &mut leaves,
            self.measurer.as_ref().map(|m| m.fonts()),
            entry.direction,
            density,
            Rect64::new(content.x, content.y, content.width, content.height),
            last.as_ref().and_then(|read| read.canvas.as_ref()),
        );
        let (canvas, canvas_error) = match canvas {
            Ok(Some(canvas)) => {
                node.canvas = Some(canvas.drawing.clone());
                (Some(canvas), None)
            }
            Ok(None) => (None, None),
            Err(error) => (None, Some(error)),
        };
        let boolean_shape =
            node.boolean.as_ref().and_then(|_| last.as_ref().and_then(|read| read.boolean_shape.clone()));

        if let Some(s) = scroll_state {
            let hold = self.scroll.entry(thing).or_default();
            node.scroll = Some(Scroll {
                offset: Point64::new(
                    s.offset.x + hold.overscroll.x / s.zoom,
                    s.offset.y + hold.overscroll.y / s.zoom,
                ),
                zoom: s.zoom,
            });
            node.scrollbars = scrollbars(&mut leaves, &s, frame, hold.fade.opacity(now), rtl);
        }

        // Text: the paragraph laid out in the content box; an input's text
        // scrolls under it and is clipped to it (I9).
        if leaves.scene.scene.navigation_covered(thing) {
            let kind = super::text::paragraph_kind(&mut leaves);
            let (text, placeholder) = if kind.is_input() {
                let value = super::pipeline::text_of(leaves.leaf(leaf!("input.value")));
                if value.is_empty() {
                    (super::pipeline::text_of(leaves.leaf(leaf!("input.placeholder"))), true)
                } else {
                    (value, false)
                }
            } else {
                (super::pipeline::text_of(leaves.leaf(leaf!("content.text.value"))), false)
            };
            shown =
                (kind.is_input() || !text.is_empty()).then_some(super::pipeline::Shown { kind, placeholder });
            if let Some(measurer) = self.measurer.as_mut() {
                let resolved = super::text::text_style(&mut leaves, entry.direction, measurer.fonts())
                    .and_then(|mut style| {
                        style.secure = !placeholder
                            && matches!(leaves.leaf(leaf!("input.secure-entry")), Value::Boolean(true));
                        let spans = super::text::text_spans(&mut leaves, &style, &text, measurer.fonts())?;
                        Ok((style, spans))
                    });
                match resolved {
                    Ok((style, spans)) => {
                        measurer.set_spans(node_id, &text, &style, kind, &spans);
                    }
                    Err(error) => {
                        leaves.scene.scene.motion_error(error.code, &error.message);
                        measurer.remove(node_id);
                        shown = None;
                    }
                }
            }
        }
        let mut glyphs = Vec::new();
        let mut lines: Vec<GlyphLine> = Vec::new();
        let mut selection = Vec::new();
        let mut spans: Vec<DecorationSpan> = Vec::new();
        let mut backgrounds = Vec::new();
        let mut underlines: Vec<Vec<Decoration>> = Vec::new();
        let mut line_paints = Vec::new();
        let mut stroke = None;
        let mut caret = None;
        let mut text_clip = None;
        let mut ink = Rgba8::new(0, 0, 0, 255);
        let mut text_origin = Point64::default();
        let mut selection_color = Rgba8::new(13, 153, 255, 64);
        let mut cursor_text = false;
        let mut handle_carets = [None; 2];
        let mut handle_clip = None;
        if let (Some(shown), Some(measurer)) = (shown, self.measurer.as_mut())
            && let Some(paragraph) =
                measurer.place(node_id, TextBox::new(Some(content.width), Some(content.height)))
        {
            if let Some(error) = paragraph.error() {
                let error = super::text::shaping_failure(error.clone());
                leaves.scene.scene.motion_error(error.code, &error.message);
            } else {
                let text_style = super::text::TextPaintStyle::read(&mut leaves, shown.placeholder);
                ink = text_style.ink;
                selection_color = text_style.selection_color;
                let origin = Point64::new(content.x, content.y);
                let mine = editing.filter(|e| e.thing == thing);
                let scroll = mine.map_or(Point64::default(), |e| e.scroll);
                let caret_width = super::text::caret_width(&mut leaves);
                let input = InputGeometry::new(paragraph, origin, scroll, caret_width);
                text_origin = input.text_origin();
                let paint = super::text::paint_glyphs(paragraph, text_origin, &text_style);
                glyphs = paint.glyphs;
                lines = paint.lines;
                backgrounds = paint.backgrounds;
                underlines = paint.decorations;
                line_paints = paint.paints;
                stroke = paint.stroke;
                if shown.kind.is_input() || paragraph.clips() {
                    text_clip = Some(Rect64::new(content.x, content.y, content.width, content.height));
                }
                if let Some(e) = mine {
                    let (start, end) = e.selection;
                    paragraph.selection_rects(start, end, &mut selection);
                    for r in &mut selection {
                        r.x += text_origin.x;
                        r.y += text_origin.y;
                    }
                    let rect = input.caret_bounds(e.caret, Affinity::Downstream);
                    self.live.caret =
                        Some((thing, layout::Rect::new(rect.x, rect.y, rect.width, rect.height)));
                    if e.touch_handles {
                        handle_carets = if start == end {
                            [None, Some((true, rect))]
                        } else {
                            [
                                Some((false, input.caret_bounds(start, Affinity::Downstream))),
                                Some((true, input.caret_bounds(end, Affinity::Upstream))),
                            ]
                        };
                    }
                    if e.caret_lit && start == end && !e.selection_handle_drag {
                        let caret_color = super::text::caret_color(&mut leaves);
                        caret = Some(Highlight { rect, color: caret_color });
                    }
                    if let Some((start, end)) = e.preedit {
                        paragraph.decorations(start, end, DecorationLine::Underline, &mut spans);
                    }
                }
                cursor_text = !shown.kind.is_input()
                    && !paragraph.text().is_empty()
                    && boolean(&leaves.leaf(leaf!("content.text.selection.enabled")));
                if cursor_text && let Some(range) = leaves.text_selection_range() {
                    let start = paragraph.grapheme_offset(range.start as usize);
                    let end = paragraph.grapheme_offset(range.end as usize);
                    paragraph.selection_rects(start, end, &mut selection);
                    if range.handles.iter().any(|shown| *shown) {
                        let a = input.caret_bounds(start, Affinity::Downstream);
                        let b = input.caret_bounds(end, Affinity::Upstream);
                        handle_carets =
                            [range.handles[0].then_some((false, a)), range.handles[1].then_some((true, b))];
                        // This is the actual displayed paragraph envelope, not an
                        // authored content-box clip imposed on visible overflow.
                        let mut left = content.x;
                        let mut top = content.y;
                        let mut right = content.x + content.width;
                        let mut bottom = content.y + content.height;
                        for line in paragraph.lines().filter(|line| line.visible) {
                            left = left.min(text_origin.x + line.x);
                            top = top.min(text_origin.y + line.top);
                            right = right.max(text_origin.x + line.x + line.width);
                            bottom = bottom.max(text_origin.y + line.top + line.height);
                        }
                        for caret in [a, b] {
                            left = left.min(caret.x);
                            top = top.min(caret.y);
                            right = right.max(caret.right());
                            bottom = bottom.max(caret.bottom());
                        }
                        handle_clip =
                            Some(text_clip.unwrap_or(Rect64::new(left, top, right - left, bottom - top)));
                    }
                    for rect in &mut selection {
                        rect.x += text_origin.x;
                        rect.y += text_origin.y;
                    }
                }
            }
        }
        let native_text = if native_values_enabled {
            let display = self.measurer.as_ref().and_then(|measurer| measurer.native_display(node_id));
            let kind = shown.map_or_else(|| super::text::paragraph_kind(&mut leaves), |shown| shown.kind);
            let secure = display.as_ref().is_some_and(|(_, _, secure)| *secure);
            let captured = std::rc::Rc::new(super::text::CapturedText {
                display: display.as_ref().map(|(text, _, _)| text.clone()),
                kind,
                placeholder: shown.is_some_and(|shown| shown.placeholder),
                secure,
                shown: shown.is_some(),
            });
            let value = leaves.leaf(leaf!("content.text.value"));
            let text = display.as_ref().map(|(text, _, _)| text.as_ref()).or_else(|| match &value {
                Value::Text(text) => Some(text.as_ref()),
                _ => None,
            });
            if let Some(measurer) = self.measurer.as_ref() {
                let prepared = super::text::text_style(&mut leaves, entry.direction, measurer.fonts())
                    .and_then(|style| match text {
                        Some(text) => {
                            super::text::text_spans(&mut leaves, &style, text, measurer.fonts()).map(|_| ())
                        }
                        None => Ok(()),
                    });
                if let Err(error) = prepared {
                    leaves.scene.scene.motion_error(error.code, &error.message);
                }
            }
            if shown.is_none() {
                let _ = super::text::TextPaintStyle::read(&mut leaves, false);
            }
            Some(captured)
        } else {
            None
        };
        let editable_input =
            shown.is_some_and(|s| s.kind.is_input()) && boolean(&leaves.leaf(leaf!("input.editable")));
        let cursor = CursorFacts {
            written: symbol(&leaves.leaf(leaf!("interaction.cursor")))
                .and_then(from_symbol)
                .unwrap_or(Cursor::Auto),
            selectable_text: cursor_text,
            editable_input,
            layer_root: is_root,
        };
        let passthrough = boolean(&leaves.leaf(leaf!("interaction.pointer.passthrough")));
        let PaintLeaves { record, missed, replay, native_bindings, .. } = leaves;
        let replayed = replay.is_some();
        if let Some(error) = canvas_error {
            scene.motion_error(error.code, &error.message);
        }
        if let Some(error) = vector_error {
            scene.motion_error(error.code, &error.message);
        }
        let read = match last {
            // A complete replay keeps its record; a partial one adds its actual misses.
            Some(mut last) if replayed => {
                if missed {
                    // The previous handles were validated before this draw;
                    // only newly consumed leaves were read from this scene.
                    last.values.extend(record);
                    last.tracked.extend(tracked);
                    scene.retain_presented_reads(thing, &mut last.tracked);
                    last.tracked.sort_unstable();
                    last.tracked.dedup();
                    last.mark = scene.mark();
                    last.resolved = scene.resolve_presented_reads(thing, &last.tracked);
                }
                last.vector_geometry = vector_geometry;
                last.canvas = canvas;
                last.boolean_shape = boolean_shape;
                last.touched = false;
                last.era = era;
                last.used = true;
                Some(last)
            }
            // A fresh read records the actual current branch.
            _ => {
                scene.retain_presented_reads(thing, &mut tracked);
                tracked.sort_unstable();
                tracked.dedup();
                let mark = scene.mark();
                let resolved = scene.resolve_presented_reads(thing, &tracked);
                Some(Box::new(DrawRead {
                    thing,
                    native: None,
                    native_text: None,
                    canvas,
                    vector_geometry,
                    boolean_shape,
                    mark,
                    resolved,
                    tracked,
                    values: record,
                    touched: false,
                    era,
                    used: true,
                }))
            }
        };
        if self.draws.len() <= node_id as usize && read.is_some() {
            self.draws.resize_with(node_id as usize + 1, || None);
        }
        if read.is_some() && !retained {
            self.draw_nodes.push(node_id);
        }
        if let Some(slot) = self.draws.get_mut(node_id as usize) {
            *slot = read;
        }

        // The preedit underline (I3) is a decoration of its line's run, so
        // it moves with the run's snapped baseline.
        for span in &spans {
            if let Some(run) = lines.iter().position(|l| l.line == span.line)
                && let Some(list) = underlines.get_mut(run)
            {
                list.push(Decoration {
                    x: span.x + text_origin.x,
                    width: span.width,
                    offset: span.offset,
                    thickness: span.thickness,
                    color: ink,
                });
            }
        }
        let runs: Vec<TextRun<'_>> = lines
            .iter()
            .zip(&underlines)
            .zip(&line_paints)
            .map(|((line, underline), paint)| TextRun {
                size: line.size,
                baseline: line.baseline,
                paint: paint.clone(),
                stroke: stroke.clone(),
                glyphs: glyphs.get(line.glyphs.clone()).unwrap_or_default(),
                decorations: underline,
            })
            .collect();
        // The hit node: the painted border box in viewport px.
        let local = layout::Rect::new(0.0, 0.0, frame.width, frame.height);
        let parent_matrix = if fixed {
            None
        } else {
            entry
                .parent
                .and_then(|parent| self.entries.get(parent))
                .and_then(|parent| self.painted_boxes.get(&parent.node))
                .map(|painted| painted.matrix)
        };
        let shifted = frame.x != settled_frame.x || frame.y != settled_frame.y || parent_matrix.is_some();
        let matrix = if !shifted {
            let Ok(matrix) = self.layout.local_to_viewport(&self.tree, node_id) else {
                return;
            };
            matrix
        } else {
            let mut base = if fixed || is_root {
                layout::Matrix::IDENTITY
            } else {
                match parent_matrix {
                    Some(matrix) => matrix,
                    None => {
                        let Some(parent) = entry.parent.and_then(|parent| self.entries.get(parent)) else {
                            return;
                        };
                        let Ok(matrix) = self.layout.local_to_viewport(&self.tree, parent.node) else {
                            return;
                        };
                        matrix
                    }
                }
            };
            if !fixed
                && matches!(entry.position, PositionMode::Relative | PositionMode::Sticky)
                && let Some(scroll) =
                    entry.parent.and_then(|parent| self.entries.get(parent)).and_then(|parent| {
                        self.painted_boxes.get(&parent.node).and_then(|painted| painted.scroll).or_else(
                            || {
                                self.layout.node(parent.node).and_then(|parent| parent.scroll).map(|scroll| {
                                    Scroll {
                                        offset: Point64::new(scroll.offset.x, scroll.offset.y),
                                        zoom: scroll.zoom,
                                    }
                                })
                            },
                        )
                    })
            {
                base = base
                    .then_apply(&layout::Matrix::scale(scroll.zoom, scroll.zoom))
                    .then_apply(&layout::Matrix::translate(-scroll.offset.x, -scroll.offset.y));
            }
            base.then_apply(&layout::Matrix::translate(frame.x, frame.y)).then_apply(&laid.transform)
        };
        let Some(bounds) = matrix.apply_rect(&local) else { return };
        if self.scroll.get(&thing).is_some_and(|hold| hold.overscroll != layout::Point::new(0.0, 0.0))
            || frame != settled_frame
            || (shifted && self.layout.local_to_viewport(&self.tree, node_id).ok() != Some(matrix))
        {
            self.painted_boxes
                .insert(node_id, super::scene::PaintedBox { matrix, local, bounds, scroll: node.scroll });
        }
        let scale = if frame.width > 0.0 { bounds.width / frame.width } else { 1.0 };
        let scaled = radii.map(|r| r * scale);
        // A `fixed` thing keeps its logical parent for the event path
        // (06 §4.3); `fixed` makes hit-testing skip that parent's clips.
        let parent_hit = parent.and_then(|p| p.hit);
        let shape = matrix.inverse().map(|inverse| HitShape { inverse, rect: local, radii });
        let hit = HitNode {
            id: thing,
            parent: parent_hit,
            rect: bounds,
            shape,
            radii: scaled,
            hittable: self.input_allowed(index) && !self.drag_lifted(thing),
            passthrough,
            clip: v.clipping.then_some((bounds, scaled)),
            fixed,
        };
        let hit_index = self.hits.len();
        self.hits.push(hit);

        let mut handles = [None; 2];
        let mut touch_handles = [None; 2];
        let mut touch_carets = [None; 2];
        if let Some(clip) = handle_clip.or(text_clip) {
            for (i, endpoint) in handle_carets.into_iter().enumerate() {
                if editing.is_some_and(|e| e.thing == thing && e.selection.0 == e.selection.1) {
                    if let Some((_, caret)) = endpoint {
                        self.live.text_caret =
                            super::text_handles::TextCaret::new(thing, caret, matrix, clip, hit_index);
                        if editing.is_some_and(|e| e.thing == thing && e.selection_handle_drag) {
                            touch_carets[i] =
                                Some(Highlight { rect: caret, color: Rgba8 { a: 255, ..selection_color } });
                        }
                    }
                    continue;
                }
                if let Some((end, caret)) = endpoint
                    && let Some(mut handle) = super::text_handles::TextHandle::new(
                        thing,
                        end,
                        caret,
                        matrix,
                        self.layout.environment().density,
                        clip,
                    )
                {
                    handle.hit_index = hit_index;
                    handle.text_origin = layout::Point::new(text_origin.x, text_origin.y);
                    if handle.survives_clips(&self.hits, handle.caret) {
                        let bounds = handle.bounds;
                        touch_handles[i] = Some(Highlight {
                            rect: Rect64::new(bounds.x, bounds.y, bounds.width, bounds.height),
                            color: Rgba8 { a: 255, ..selection_color },
                        });
                        touch_carets[i] =
                            Some(Highlight { rect: caret, color: Rgba8 { a: 255, ..selection_color } });
                        handles[i] = Some(handle);
                    }
                }
            }
        }
        if shown.is_some() {
            node.text = Some(Text {
                clip: text_clip,
                backgrounds: &backgrounds,
                selection: &selection,
                selection_color,
                runs: &runs,
                caret,
                touch_handles,
                touch_carets,
            });
        }
        let Ok(paint_id) = self.paint.push(paint_parent, node) else {
            self.hits.pop();
            return;
        };
        for (slot, handle) in self.live.text_handles.iter_mut().zip(handles) {
            if handle.is_some() {
                *slot = handle;
            }
        }
        self.painted.push(Painted { thing, cursor });
        let previous_native = self
            .draws
            .get(node_id as usize)
            .and_then(Option::as_ref)
            .filter(|_| current && replayed)
            .and_then(|read| read.native.clone());
        let extended_native = native_bindings.as_ref().is_some_and(|bindings| {
            previous_native.as_ref().is_none_or(|previous| !previous.contains_inputs(bindings))
        });
        if let Some(bindings) = native_bindings
            && let Some(native) = scene.capture_native_values(
                &self.geometry(),
                thing,
                &bindings,
                previous_native.as_deref(),
                crate::runtime::native_values::NativeGeometry {
                    frame: frame.size(),
                    content,
                    density,
                    padding,
                    direction: entry.direction,
                },
            )
        {
            #[cfg(test)]
            PAINT_READS.with(|reads| reads.set(reads.get() + native.pulls));
            if let Some(read) = self.draws.get_mut(node_id as usize).and_then(Option::as_mut) {
                if extended_native {
                    // Capture can evaluate conditional leaves not consumed by live
                    // paint. Seal their handles after those actual reads exist.
                    read.tracked.extend(bindings.iter().map(|(leaf, _)| *leaf));
                    scene.retain_presented_reads(thing, &mut read.tracked);
                    read.tracked.sort_unstable();
                    read.tracked.dedup();
                    read.mark = scene.mark();
                    read.resolved = scene.resolve_presented_reads(thing, &read.tracked);
                }
                read.native = Some(native);
                read.native_text = native_text;
            }
        }
        scene.appearance_painted(thing);
        placed.insert(
            index,
            Placed { frozen: false, in_motion: chain_motion, paint: Some(paint_id), hit: Some(hit_index) },
        );
    }
}

/// The scrollbars of a scroller (S12): an axis shows while it scrolls with
/// bounded panning and `visibility` is not `hidden`.
fn scrollbars(
    leaves: &mut dyn Leaves,
    scroll: &layout::ScrollState,
    frame: layout::Rect,
    fade: f64,
    rtl: bool,
) -> Option<Scrollbars> {
    let visibility = leaves.leaf(leaf!("scroll.scrollbar.visibility"));
    let opacity = match symbol(&visibility) {
        Some("hidden") => return None,
        Some("visible") => 1.0,
        _ => fade,
    };
    if symbol(&leaves.leaf(leaf!("scroll.pan.bounds"))) == Some("unbounded") {
        return None;
    }
    let (horizontal, vertical) = match symbol(&leaves.leaf(leaf!("scroll.axis"))) {
        Some("horizontal") => (true, false),
        Some("both") => (true, true),
        _ => (false, true),
    };
    let zoom = if scroll.zoom > 0.0 { scroll.zoom } else { 1.0 };
    let axis = |content: f64, box_len: f64, offset: f64| ScrollbarAxis {
        content,
        visible: box_len / zoom,
        offset,
        opacity,
    };
    let paint = super::style::scrollbar_paint(leaves);
    Some(Scrollbars {
        vertical: vertical.then(|| axis(scroll.content_size.height, frame.height, scroll.offset.y)),
        horizontal: horizontal.then(|| axis(scroll.content_size.width, frame.width, scroll.offset.x)),
        thickness: paint.thickness,
        color: paint.color,
        vertical_on_left: rtl,
    })
}

impl DrawRead {
    pub(super) fn frozen_native(
        &self,
        thing: ThingId,
    ) -> Option<std::rc::Rc<crate::runtime::native_values::NativeValues>> {
        (self.thing == thing).then(|| self.native.clone()).flatten()
    }
    pub(super) fn frozen_text(&self, thing: ThingId) -> Option<std::rc::Rc<super::text::CapturedText>> {
        (self.thing == thing).then(|| self.native_text.clone()).flatten()
    }
}
