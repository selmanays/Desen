//! Paint (spec 07 §2.2 step 7): the laid-out things into the paint tree in
//! paint order, the Frame, and the hit list from the painted geometry
//! (06 §4.12).

use desen_frame::{Cursor, Frame, Rgba8, Size};

use crate::base::hash::WordMap;
use crate::layout::{self, Direction, PositionMode};
use crate::leaf;
use crate::paint::{
    Decoration, GlyphOutline, GlyphSource, Highlight, Node, NodeId as PaintId, Paint, Point64, Rect64,
    Scroll, ScrollbarAxis, Scrollbars, Text, TextRun, TextStroke, Window,
};
use crate::text::FontRegistry;
use crate::text::input::InputGeometry;
use crate::text::paragraph::{Affinity, DecorationLine, DecorationSpan, GlyphLine, TextBox};
use crate::value::Value;

use super::cursor::{CursorFacts, from_symbol};
use super::hit::{HitNode, HitShape};
use super::pipeline::{Pipeline, SceneLeaves, View};
use super::scene::{Geometry, Scene, ThingId};
use super::style::{Leaves, color, solid_paint, visuals};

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
        let DrawRead { thing: _, mark: _, resolved, tracked, values, touched: _, era: _, used: _ } = self;
        size_of::<Self>()
            + tracked.capacity() * size_of::<crate::schema::Leaf>()
            + values.capacity() * size_of::<(crate::schema::Leaf, Value)>()
            + resolved.as_ref().map_or(0, |read| read.retained_heap_bytes(count, seen))
            + values.iter().map(|(_, value)| value.bytes(seen, count)).sum::<usize>()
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
}

impl Leaves for PaintLeaves<'_, '_, '_> {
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
                return value.clone();
            }
            self.missed = true;
        }
        #[cfg(test)]
        PAINT_READS.with(|reads| reads.set(reads.get() + 1));
        let value = self.scene.leaf(leaf);
        if self.replay.is_none() {
            self.record.push((leaf, value.clone()));
        }
        value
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

fn length_px(value: &Value, default: f64) -> f64 {
    match value {
        Value::Number(px) if px.is_finite() => *px,
        _ => default,
    }
}

/// Where each listed thing went in this paint.
#[derive(Debug, Clone, Copy, Default)]
struct Placed {
    paint: Option<PaintId>,
    hit: Option<usize>,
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
        // Starts and sibling order change only with topology, fixed mode
        // or z. They are prepared when layout input is applied.
        let starts = self.paint_starts.clone();
        let mut stack = Vec::new();
        for start in starts {
            stack.push(start);
            while let Some(index) = stack.pop() {
                self.draw_one(scene, index, &mut placed, now, editing);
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
        let window = Window { size: device_size(view), density: view.density };
        match self.measurer.as_ref() {
            Some(measurer) => {
                let mut fonts: &FontRegistry = measurer.fonts();
                self.builder.build(&self.paint, window, &mut fonts)
            }
            None => self.builder.build(&self.paint, window, &mut NoGlyphs),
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
        let visible = entry.facts.shown;
        let fixed = entry.position == PositionMode::Fixed;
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
        let Some(laid) = self.layout.node(entry.node).filter(|n| n.seen && !n.culled) else { return };
        let frame = laid.frame;
        let content = laid.content_box;
        let scroll_state = laid.scroll;
        let parent_scroller = entry.parent.and_then(|p| self.entries.get(p)).is_some_and(|p| p.scroller);
        let rtl = entry.direction == Direction::Rtl;
        let thing = entry.thing;
        let shown = entry.text;
        let node_id = entry.node;
        let is_root = entry.parent.is_none();

        let geometry = Geometry::new(&self.tree, &self.layout, &self.nodes, &self.parents, self.live);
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
        let mut leaves = PaintLeaves {
            scene: SceneLeaves { scene: &mut *scene, geometry: &geometry, thing, read: Some(&mut tracked) },
            replay: last.as_ref().filter(|_| current).map(|read| read.values.as_slice()),
            next: 0,
            record: Vec::new(),
            missed: false,
        };
        let v = visuals(&mut leaves, rtl, frame.width, frame.height);
        let radii = fit_radii(frame.width, frame.height, v.radii);
        let mut node = Node::new(thing, Rect64::new(frame.x, frame.y, frame.width, frame.height));
        node.transform = (!laid.transform.is_identity()).then_some(laid.transform.0);
        node.unscrolled = parent_scroller && entry.position == PositionMode::Absolute;
        node.fill_color = v.fill_color;
        node.radii = radii;
        node.border = v.border;
        node.clipping = v.clipping;
        node.opacity = v.opacity;
        if let Some(s) = scroll_state {
            node.scroll = Some(Scroll { offset: Point64::new(s.offset.x, s.offset.y), zoom: s.zoom });
            let hold = self.scroll.entry(thing).or_default();
            node.scrollbars = scrollbars(&mut leaves, &s, frame, hold.fade.opacity(now), rtl);
        }

        // Text: the paragraph laid out in the content box; an input's text
        // scrolls under it and is clipped to it (I9).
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
        if let (Some(shown), Some(measurer)) = (shown, self.measurer.as_mut())
            && let Some(paragraph) =
                measurer.place(node_id, TextBox::new(Some(content.width), Some(content.height)))
        {
            let fill = leaves.leaf(leaf!("content.text.fill"));
            ink = color(&fill).unwrap_or(ink);
            let run_paint = if shown.placeholder {
                match color(&leaves.leaf(leaf!("input.placeholder-fill"))) {
                    Some(c) => Paint::Solid(c),
                    // `none`: the text fill at 50% alpha.
                    None => Paint::Solid(Rgba8 { a: ink.a / 2, ..ink }),
                }
            } else {
                solid_paint(&fill).unwrap_or(Paint::Solid(ink))
            };
            if let Some(c) = color(&leaves.leaf(leaf!("content.text.selection.color"))) {
                selection_color = c;
            }
            let origin = Point64::new(content.x, content.y);
            let mine = editing.filter(|e| e.thing == thing);
            let scroll = mine.map_or(Point64::default(), |e| e.scroll);
            let caret_width = length_px(&leaves.leaf(leaf!("input.caret.width")), 2.0).max(0.0);
            let input = InputGeometry::new(paragraph, origin, scroll, caret_width);
            text_origin = input.text_origin();
            paragraph.write_glyphs(text_origin, &mut glyphs, &mut lines);
            let base_decoration = match symbol(&leaves.leaf(leaf!("content.text.decoration.line"))) {
                Some("underline") => Some(DecorationLine::Underline),
                Some("strikethrough") => Some(DecorationLine::Strikethrough),
                Some("overline") => Some(DecorationLine::Overline),
                _ => None,
            };
            let decoration_color = color(&leaves.leaf(leaf!("content.text.decoration.color")));
            let decoration_thickness =
                super::style::length(&leaves.leaf(leaf!("content.text.decoration.thickness")))
                    .map(|l| l.px.max(0.0));
            let stroke_width = length_px(&leaves.leaf(leaf!("content.text.stroke.width")), 0.0).max(0.0);
            if stroke_width > 0.0 {
                stroke = Some(TextStroke {
                    width: stroke_width,
                    paint: solid_paint(&leaves.leaf(leaf!("content.text.stroke.color")))
                        .unwrap_or(Paint::Solid(Rgba8::new(0, 0, 0, 255))),
                });
            }
            for line in &lines {
                let range = line.span.and_then(|i| paragraph.spans().get(i));
                let fill = range.and_then(|s| s.fill.as_ref()).cloned().unwrap_or_else(|| run_paint.clone());
                let fill_color = match &fill {
                    Paint::Solid(c) => *c,
                    Paint::Gradient(g) => g.stops.first().map_or(ink, |s| s.color),
                };
                let mut decorations = Vec::new();
                if let Some(kind) = range.and_then(|s| s.decoration).or(base_decoration) {
                    let mut geometry = Vec::new();
                    paragraph.glyph_decorations(line, kind, &mut geometry);
                    for span in geometry {
                        decorations.push(Decoration {
                            x: span.x + text_origin.x,
                            width: span.width,
                            offset: span.offset,
                            thickness: decoration_thickness.unwrap_or(span.thickness),
                            color: decoration_color.unwrap_or(fill_color),
                        });
                    }
                }
                if let Some(color) = range.and_then(|s| s.background) {
                    let mut rect = line.bounds;
                    rect.x += text_origin.x;
                    rect.y += text_origin.y;
                    backgrounds.push(Highlight { rect, color });
                }
                line_paints.push(fill);
                underlines.push(decorations);
            }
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
                self.live.caret = Some((thing, layout::Rect::new(rect.x, rect.y, rect.width, rect.height)));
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
                    let caret_color = color(&leaves.leaf(leaf!("input.caret.color"))).unwrap_or(ink);
                    caret = Some(Highlight { rect, color: caret_color });
                }
                if let Some((start, end)) = e.preedit {
                    paragraph.decorations(start, end, DecorationLine::Underline, &mut spans);
                }
            }
            cursor_text = !shown.kind.is_input()
                && !paragraph.text().is_empty()
                && boolean(&leaves.leaf(leaf!("content.text.selection.enabled")));
        }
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
        let PaintLeaves { record, missed, replay, .. } = leaves;
        let replayed = replay.is_some();
        let read = match last {
            // Every value came from the last paint: its handles stay.
            Some(mut last) if replayed && !missed => {
                last.touched = false;
                last.era = era;
                last.used = true;
                Some(last)
            }
            // A fresh read; a partly replayed one is not kept.
            _ if !replayed => {
                scene.retain_read_leaves(thing, &mut tracked);
                tracked.sort_unstable();
                tracked.dedup();
                let mark = scene.mark();
                let resolved = scene.resolve_read_leaves(thing, &tracked);
                Some(Box::new(DrawRead {
                    thing,
                    mark,
                    resolved,
                    tracked,
                    values: record,
                    touched: false,
                    era,
                    used: true,
                }))
            }
            _ => None,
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
        let Ok(matrix) = self.layout.local_to_viewport(&self.tree, node_id) else { return };
        let Some(bounds) = matrix.apply_rect(&local) else { return };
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
            hittable: true,
            passthrough,
            clip: v.clipping.then_some((bounds, scaled)),
            fixed,
        };
        let hit_index = self.hits.len();
        self.hits.push(hit);

        let mut handles = [None; 2];
        let mut touch_handles = [None; 2];
        let mut touch_carets = [None; 2];
        if let Some(clip) = text_clip {
            for (i, endpoint) in handle_carets.into_iter().enumerate() {
                if editing.is_some_and(|e| e.selection.0 == e.selection.1) {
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
        if handles.iter().any(Option::is_some) {
            self.live.text_handles = handles;
        }
        self.painted.push(Painted { thing, cursor });
        placed.insert(index, Placed { paint: Some(paint_id), hit: Some(hit_index) });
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
    Some(Scrollbars {
        vertical: vertical.then(|| axis(scroll.content_size.height, frame.height, scroll.offset.y)),
        horizontal: horizontal.then(|| axis(scroll.content_size.width, frame.width, scroll.offset.x)),
        thickness: length_px(&leaves.leaf(leaf!("scroll.scrollbar.thickness")), 6.0).max(0.0),
        color: color(&leaves.leaf(leaf!("scroll.scrollbar.color")))
            .unwrap_or(Rgba8::new(0x80, 0x80, 0x80, 0x99)),
        vertical_on_left: rtl,
    })
}
