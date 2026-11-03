//! The layout phase of a frame (spec 07 §7): the scene's things become a
//! layout tree, text is measured with paragraphs, layout runs in passes,
//! and the layout readouts go back to the scene.
//!
//! The layout tree is kept from frame to frame: every thing keeps its node
//! id while it stays mounted, so layout's per-node state (virtual item
//! sizes, caches) survives, and each pass only changes the styles, texts
//! and structure that differ.

mod drag;
mod frontier;
pub(super) use drag::{DragKind, DragProjection};

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::interaction::scroll::ScrollbarFade;
use crate::layout::{
    self, Direction, Layout, LayoutTree, Length, MAX_NODE_ID, Matrix, NoText, NodeId, PositionMode, Rect,
    Size, SizeValue, Style,
};
use crate::leaf;
use crate::paint::{FrameBuilder, PaintTree};
use crate::runtime::{BindSource, THING_DEPTH};
use crate::schema::Leaf;
use crate::text::paragraph::{ParagraphKind, TextBox, TextMetrics};
use crate::text::{FontRegistry, TextMeasurer};
use crate::value::{Record, Value};

use super::draw::{Editing, Painted};
use super::facts::{self, Facts, ScrollSources};
use super::hit::HitNode;
use super::scene::{Geometry, Live, Reports, Scene, SceneThing, ThingId, same_tracker};
use super::style::{Leaves, ScrollState, layout_style};
use super::text::{paragraph_kind, text_spans, text_style};

#[cfg(test)]
std::thread_local! {
    static PAINT_ORDER_WORK: std::cell::Cell<[usize; 4]> = const { std::cell::Cell::new([0; 4]) };
}

/// Entry scans, parent buckets, child references and order comparisons.
#[cfg(test)]
pub(super) fn take_paint_order_work() -> [usize; 4] {
    PAINT_ORDER_WORK.with(|work| work.replace([0; 4]))
}

// Actual visits in the six compute/readout owners. This observation is
// identical on BASE and GREEN; it never replaces or predicts a visit.
#[cfg(test)]
std::thread_local! {
    static FRONTIER_WORK: std::cell::Cell<[usize; 8]> = const { std::cell::Cell::new([0; 8]) };
    static FORCE_FULL_FRONTIER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
#[cfg(test)]
fn frontier_visit(owner: usize) {
    FRONTIER_WORK.with(|work| {
        let mut next = work.get();
        next[owner] += 1;
        work.set(next);
    });
}
#[cfg(test)]
fn take_frontier_work() -> [usize; 8] {
    FRONTIER_WORK.with(|work| work.replace([0; 8]))
}

/// LAYOUT_PASSES (07 §17): layout passes per frame.
pub const LAYOUT_PASSES: usize = 3;

// The pipeline lists no thing deeper than THING_DEPTH (07 §8.7), so every
// listed thing has a place in the layout tree.
const _: () = assert!(THING_DEPTH == layout::MAX_DEPTH as usize);

/// What the pipeline needs from the environment.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// The viewport in logical px.
    pub viewport: Size,
    /// Device px per logical px.
    pub density: f64,
    /// `responsive.preference.direction`.
    pub direction: Direction,
}

#[derive(Debug, Clone, Copy)]
struct Reveal {
    thing: ThingId,
    range: Option<(usize, usize)>,
    t: f64,
}

#[derive(Debug, Clone, Copy, Default)]
struct Visibility {
    shown: bool,
    laid_out: bool,
    clip: Rect,
}

/// What a thing shows as text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Shown {
    pub kind: ParagraphKind,
    /// An input shows its placeholder: its value is empty (schema/03 I1).
    pub placeholder: bool,
}

/// One listed thing in the current pass.
#[derive(Debug, Clone)]
pub(super) struct Entry {
    pub thing: ThingId,
    /// The parent's index in the entries.
    pub parent: Option<usize>,
    /// The depth in the thing tree: 0 for the layer root (07 §8.7).
    pub(super) depth: usize,
    pub node: NodeId,
    /// The resolved `existence.visible`.
    pub visible: bool,
    pub position: PositionMode,
    /// The effective `layout.direction` (L2).
    pub direction: Direction,
    pub scroller: bool,
    /// `geometry.position.z`: the order among siblings (G4).
    pub z: f64,
    pub text: Option<Shown>,
    /// What input routing reads.
    pub facts: Facts,
}

impl Entry {
    /// What its children's reads take from it.
    fn passed_down(&self) -> (Direction, bool, bool, bool) {
        (self.direction, self.facts.shown, self.facts.active, self.facts.editable_subtree)
    }
}

/// What reading the things of a pass changed.
#[derive(Debug, Default)]
struct RowFlags {
    structure_changed: bool,
    focus_changed: bool,
    /// A text measurement changed.
    changed: bool,
}

/// What a full read of a thing gave, kept to reuse while the scene says its
/// leaves have kept the values read here (`Scene::unchanged_since`).
#[derive(Debug, Clone)]
struct Read {
    #[cfg(test)]
    _copies: ReadCopies,
    /// The scene clock after this read, independent of later readers.
    mark: Option<u64>,
    /// Resolved leaves this input actually read, independent of paint and semantics.
    leaves: Vec<Leaf>,
    resolved: Option<crate::runtime::ResolvedReads>,
    /// The direction it inherited then (its own `layout.direction` may be
    /// unset).
    inherited: Direction,
    visual_deferred: bool,
    visible: bool,
    position: PositionMode,
    direction: Direction,
    scroller: bool,
    z: f64,
    text: Option<Shown>,
    /// The facts before the ancestors were folded in.
    facts: Facts,
    style: Style,
}

#[cfg(test)]
std::thread_local! {
    static TOPOLOGY_MAP_WORK: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static FORCE_TOPOLOGY_REBUILD: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static READ_COPIES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static ROW_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
#[derive(Debug, Default)]
struct ReadCopies;

#[cfg(test)]
impl Clone for ReadCopies {
    fn clone(&self) -> Self {
        READ_COPIES.with(|copies| copies.set(copies.get() + 1));
        ReadCopies
    }
}

#[cfg(test)]
pub(super) fn take_read_copies() -> usize {
    READ_COPIES.with(|copies| copies.replace(0))
}

#[cfg(test)]
pub(super) fn take_topology_map_work() -> usize {
    TOPOLOGY_MAP_WORK.with(|work| work.replace(0))
}

#[cfg(test)]
pub(super) fn force_topology_rebuild(force: bool) {
    FORCE_TOPOLOGY_REBUILD.with(|value| value.set(force));
}

/// The layout readouts last written for a thing (07 §7.2), so only changes
/// reach the scene.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Written {
    extent: (f64, f64),
    metrics: TextMetrics,
    truncated: bool,
    stuck: bool,
    overflow: (bool, bool),
    container: (f64, f64),
}

impl Written {
    /// The schema defaults: a thing's readouts before its first layout.
    const DEFAULTS: Written = Written {
        extent: (0.0, 0.0),
        metrics: TextMetrics { lines: 0, width: 0.0, height: 0.0, baseline: 0.0 },
        truncated: false,
        stuck: false,
        overflow: (false, false),
        container: (0.0, 0.0),
    };
}

/// Sizes closer than this count as equal for `appearance.overflow`: layout
/// adds and subtracts padding, which can move an edge by a few ulps.
const OVERFLOW_EPSILON: f64 = 1e-6;

/// Whether `inner` reaches beyond `outer` on each axis. Something without
/// area covers nothing, so it never overflows.
fn beyond(inner: Rect, outer: Rect) -> (bool, bool) {
    if !(inner.width > 0.0 && inner.height > 0.0) {
        return (false, false);
    }
    (
        inner.x < outer.x - OVERFLOW_EPSILON || inner.right() > outer.right() + OVERFLOW_EPSILON,
        inner.y < outer.y - OVERFLOW_EPSILON || inner.bottom() > outer.bottom() + OVERFLOW_EPSILON,
    )
}

/// The accepted topology of one entry in an ordered scene listing.
#[derive(Debug, Clone, Copy)]
struct Listed {
    parent: Option<usize>,
    depth: usize,
    node: NodeId,
}

/// A layout node's slot.
#[derive(Debug, Clone)]
struct Slot {
    thing: Option<ThingId>,
    read: Option<Box<Read>>,
    /// The pass that listed the thing last.
    pass: u64,
    /// Its index in the entries of that pass.
    index: usize,
    text: bool,
    written: Written,
    /// The scene reported that its read may read differently
    /// (`Scene::take_touched`).
    touched: bool,
    covered: bool,
}

impl Slot {
    const FREE: Slot = Slot {
        thing: None,
        read: None,
        pass: 0,
        index: 0,
        text: false,
        written: Written::DEFAULTS,
        touched: false,
        covered: false,
    };
}

/// What a layout readout reader could see of a node: when any of it
/// changes, the scene hears that geometry changed.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    frame: Rect,
    content: Rect,
    transform: Matrix,
    scroll: Option<layout::ScrollState>,
    culled: bool,
}

/// The engine-held state of a scroller (schema/00 §9 bind leaves; S4, S6,
/// S12, S13): the offset and zoom it lays out with and its scrollbar fade.
/// After each layout pass the offset and zoom are the effective ones, after
/// the clamps and anchoring, unless their leaf is one-way.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct ScrollHold {
    pub offset: Option<layout::Point>,
    pub zoom: Option<f64>,
    /// Transient painted camera displacement in viewport px; never a bind value.
    pub overscroll: layout::Point,
    rebound: Option<ScrollRebound>,
    pub fade: ScrollbarFade,
    /// The pointer is over its scrollbar hit strip.
    pub strip: bool,
    /// The `scroll.offset` and `scroll.zoom.value` leaves as last seen: a
    /// change of either is applied (schema/00 §9.2).
    seen_offset: Option<Value>,
    seen_zoom: Option<Value>,
    /// Actual authored camera writes, excluding built-in sync and anchoring.
    source_epoch: u64,
    /// Where the two leaves came from when last seen.
    sources: Option<ScrollSources>,
    /// The effective offset and the effective zoom it goes with, whatever
    /// the offset's source: the last layout's, after its clamps and
    /// anchoring, or what a built-in scroll, a design's write or a zoom's
    /// correction made of them since. S6's correction starts from them,
    /// as the view shows them before the zoom changes.
    effective: Option<(layout::Point, f64)>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct ScrollRebound {
    from: layout::Point,
    at: f64,
}

/// A real scroll gesture's transient painted camera, separate from S4 offset.
#[derive(Debug, Clone, Copy)]
pub(super) struct Overscrolled {
    pub thing: ThingId,
    pub displacement: layout::Point,
    /// Actual release time, or a real unphased wheel sequence's gap boundary.
    pub release: Option<f64>,
}

impl ScrollHold {
    fn source_changed(&self, offset: &Value, zoom: &Value) -> bool {
        let offset_changed = self.seen_offset.as_ref() != Some(offset)
            && point_of(offset) != self.effective.map(|(offset, _)| offset);
        let zoom_changed = self.seen_zoom.as_ref() != Some(zoom)
            && matches!(zoom, Value::Number(value) if Some(*value) != self.effective.map(|(_, zoom)| zoom));
        offset_changed || zoom_changed
    }

    /// Applies the leaves as read; returns whether the design wrote the
    /// offset: its leaf reads a new value, and not the effective offset,
    /// which is what the engine's own writes (a built-in scroll, the sync
    /// step) give it.
    fn sync(&mut self, offset: Value, zoom: Value, sources: ScrollSources) -> bool {
        if self.source_changed(&offset, &zoom) {
            self.source_epoch = self.source_epoch.wrapping_add(1);
        }
        // A one-way leaf whose line stops assigning it goes on from its
        // last effective value, which the engine now holds as its own
        // (schema/00 §9.3 item 5); the sync step writes it to the leaf.
        if let (Some(before), Some((effective_offset, effective_zoom))) = (self.sources, self.effective) {
            if before.offset_one_way() && !sources.offset_one_way() {
                self.offset = Some(effective_offset);
            }
            if before.zoom_one_way() && !sources.zoom_one_way() {
                self.zoom = Some(effective_zoom);
            }
        }
        self.sources = Some(sources);
        let read = self.seen_offset.as_ref() != Some(&offset);
        let written = read && point_of(&offset) != self.effective.map(|(offset, _)| offset);
        if read {
            // Before any change the engine keeps no offset for an
            // uncontrolled scroller, so an `rtl` one starts at its end (S4);
            // a written offset, or a controlled one, applies.
            let start = self.seen_offset.is_none() && sources.offset == BindSource::Uncontrolled;
            if !start || offset != point_value(0.0, 0.0) {
                self.offset = point_of(&offset);
            }
            self.seen_offset = Some(offset);
        }
        if self.seen_zoom.as_ref() != Some(&zoom) {
            if let Value::Number(z) = zoom {
                self.zoom = Some(z);
            }
            self.seen_zoom = Some(zoom);
        }
        written
    }

    /// S6: a change of the effective zoom that no gesture made (the design
    /// wrote `scroll.zoom.value`, a one-way zoom's expression changed, or
    /// `min` or `max` clamp it anew) keeps the world point under the
    /// centre of the viewport, a box of `size`, in place. The offset is
    /// corrected from the effective one, for a one-way offset too, whose
    /// expression may lie outside its range. An offset the design wrote
    /// (`offset_written`) applies as written, with the zoom it wrote
    /// alongside it, if any, so a design sets an exact view in one handler.
    /// A gesture's zoom comes with its offset already corrected about its
    /// own point (`Pipeline::scrolled`). Either way the result is the view
    /// the next change starts from, until a layout gives its effective one.
    fn follow_zoom(&mut self, scroll: &mut layout::Scroll, size: Size, offset_written: bool) {
        let zoom = layout::clamp_zoom(scroll);
        let Some((effective, from)) = self.effective else { return };
        if offset_written {
            self.effective = Some((self.offset.unwrap_or(effective), zoom));
        } else if from != zoom {
            let centre = layout::Point::new(size.width / 2.0, size.height / 2.0);
            let corrected = layout::zoom_about(effective, from, zoom, centre);
            self.offset = Some(corrected);
            scroll.offset = Some(corrected);
            self.effective = Some((corrected, zoom));
        }
    }
}

/// A thing's leaves read through the scene.
pub(super) struct SceneLeaves<'s, 'g> {
    pub scene: &'s mut dyn Scene,
    pub geometry: &'g Geometry<'g>,
    pub thing: ThingId,
    pub read: Option<&'s mut Vec<Leaf>>,
}

impl Leaves for SceneLeaves<'_, '_> {
    fn shaping_error(&mut self, error: crate::text::FontError) {
        let error = super::text::shaping_failure(error);
        self.scene.motion_error(error.code, &error.message);
    }

    fn canvas_picture(
        &mut self,
        source: &Value,
        density: f64,
    ) -> crate::eval::EvalResult<Option<crate::raster::Resolved>> {
        self.scene.canvas_picture(source, density).map_err(|_| {
            crate::eval::EvalError::new("R7403", "The actual canvas picture bytes could not be decoded.")
        })
    }

    fn vector_document(
        &mut self,
        source: &Value,
    ) -> crate::eval::EvalResult<Option<Rc<crate::paint::svg::Document>>> {
        self.scene.vector_document(source)
    }

    fn text_selection_range(&mut self) -> Option<crate::text::selection::PaintRange> {
        let range = self.scene.text_selection_range(self.geometry, self.thing);
        if let Some(read) = self.read.as_mut() {
            read.push(leaf!("content.text.selection.enabled"));
        }
        range
    }

    fn selected(&mut self) -> bool {
        let selected = self.scene.selected(self.geometry, self.thing);
        if let Some(read) = self.read.as_mut() {
            // Native retainers resolve this real capability to its selected node.
            read.push(leaf!("manipulation.selectable"));
        }
        selected
    }

    fn leaf(&mut self, leaf: Leaf) -> Value {
        let (value, tracked) = self.scene.read_presented_leaf(self.geometry, self.thing, leaf);
        if tracked && let Some(read) = self.read.as_mut() {
            read.push(leaf);
        }
        value
    }

    fn thing_id(&self, thing: crate::value::ThingRef) -> Option<ThingId> {
        self.scene.thing_id(thing)
    }

    /// Where one of the thing's bind leaves takes its value from.
    fn bind_source(&mut self, leaf: Leaf) -> BindSource {
        self.scene.bind_source(self.geometry, self.thing, leaf)
    }
}

/// A task's built-in scroll (S4, S6): a scroller's new offset, and its zoom
/// when that changed too.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Scrolled {
    pub thing: ThingId,
    pub offset: layout::Point,
    pub zoom: Option<f64>,
    /// The offset was one-way when the built-in ran, after the handlers
    /// before it (07 §4.1 item 1): the user's scroll is dropped (S4).
    pub offset_one_way: bool,
}

fn paint_order_visit(kind: usize) {
    #[cfg(test)]
    PAINT_ORDER_WORK.with(|work| {
        let mut counts = work.get();
        counts[kind] += 1;
        work.set(counts);
    });
    #[cfg(not(test))]
    let _ = kind;
}

/// How one layout phase ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PhaseReport {
    /// Passes that ran layout.
    pub passes: usize,
    /// Feedback was still dirty after a full LAYOUT_PASSES attempt (R7205).
    pub overflowed: bool,
}

/// The layout task's reason: feedback after a pass, or settled geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LayoutTask {
    Feedback,
    Completed,
}

/// The layout and paint state of one engine instance.
pub struct Pipeline {
    frontier: frontier::Frontier,
    pub(super) measurer: Option<TextMeasurer>,
    pub(super) tree: LayoutTree,
    pub(super) layout: Layout,
    pub(super) nodes: BTreeMap<ThingId, NodeId>,
    /// The parent of every listed thing, for readouts of things not laid
    /// out yet.
    pub(super) parents: BTreeMap<ThingId, ThingId>,
    pub(super) links: BTreeMap<ThingId, Vec<super::links::Link>>,
    /// The engine's pointer and caret for their readouts.
    pub(super) live: Live,
    slots: Vec<Slot>,
    free: Vec<NodeId>,
    pass: u64,
    list: Vec<SceneThing>,
    listed: Vec<SceneThing>,
    /// Accepted node, parent index and depth while the full listing is identical.
    /// Invalid listings and allocation failures leave this unset.
    listing: Option<Vec<Listed>>,
    /// The scene's mark before the last listing (`Scene::structure_unchanged_since`).
    listed_mark: Option<u64>,
    /// Every listed thing's node was in the tree after the last pass.
    complete: bool,
    /// The view of the last pass: its roots inherit its direction.
    read_view: Option<View>,
    /// The entries read every pass, in order (`read_every_pass`).
    volatile: Vec<usize>,
    /// By layout node: the leaf values of each thing's last paint.
    pub(super) draws: Vec<Option<Box<super::draw::DrawRead>>>,
    /// The nodes with materialized paint records; independent of the
    /// number of mounted things.
    pub(super) draw_nodes: Vec<NodeId>,
    /// Ordinary roots, then fixed overlays in z and mount order.
    pub(super) paint_starts: Vec<usize>,
    /// Non-fixed children grouped by parent, in stable paint order.
    paint_children: Vec<usize>,
    paint_ranges: Vec<(u32, u32)>,
    /// Paintable starts and children for the current layout, in retained
    /// paint order. Culled subtrees never enter a later paint walk.
    pub(super) paint_frontier_starts: Vec<usize>,
    paint_frontier_children: Vec<usize>,
    paint_frontier_ranges: BTreeMap<usize, (u32, u32)>,
    /// The fixed overlay suffix within the filtered starts.
    paint_frontier_overlay_start: usize,
    paint_frontier_dirty: bool,
    paint_order_dirty: bool,
    /// Local z changes leave other parents' retained order untouched.
    paint_resort: BTreeSet<usize>,
    paint_overlays_dirty: bool,
    /// Ordinary roots precede the fixed overlay suffix.
    paint_overlay_start: usize,
    paint_layered: bool,
    /// The paint's touched reports and the handles they are about.
    pub(super) draw_reports: Reports,
    pub(super) draw_tracker: Option<Rc<()>>,
    pub(super) draw_tracked: bool,
    /// Counts the changes of `draw_tracker`.
    pub(super) draw_era: u64,
    /// This pipeline's touched reports (`Scene::take_touched`) and the
    /// handles they are about.
    reports: Reports,
    tracker: Option<Rc<()>>,
    pub(super) touched: Vec<ThingId>,
    pub(super) entries: Vec<Entry>,
    pub(super) input_root: Option<ThingId>,
    pub(super) input_overlay: bool,
    input_range: Option<(usize, usize)>,
    /// The layout input this pass read, by entry index in increasing order,
    /// moved into the tree when the pass applies it. An entry whose input
    /// is the tree's already has none.
    styles: Vec<(usize, Style)>,
    children: Vec<(usize, NodeId)>,
    /// Entry indices grouped by parent in child order, and per entry the
    /// range of its children there.
    kids: Vec<usize>,
    kid_range: Vec<(u32, u32)>,
    pub(super) scroll: BTreeMap<ThingId, ScrollHold>,
    scroll_bounces: BTreeSet<ThingId>,
    /// The things the last pass left out for being deeper than THING_DEPTH
    /// (07 §8.7), with their subtrees.
    too_deep: BTreeSet<ThingId>,
    /// The things left out for the first time, not reported yet.
    refused: Vec<ThingId>,
    /// The sync step's writes after the last layout pass (07 §7.4).
    sync: Vec<(ThingId, Leaf, Value)>,
    /// The thing a focus move went to, which the next layout shows (06
    /// §7.8), and the time of that frame.
    reveal: Option<Reveal>,
    /// Scrollers whose camera a direct manipulation keeps for this phase.
    anchoring_skips: BTreeSet<ThingId>,
    /// Live interaction owners whose geometry is needed outside a window.
    retained_layout: BTreeSet<ThingId>,
    seen: Vec<Option<Seen>>,
    on_screen: Vec<ThingId>,
    next_on_screen: Vec<ThingId>,
    visibility: Vec<Visibility>,
    /// By layout node: the viewport bounds the last visibility update
    /// computed, with the number of that update (`viewport_bounds`). A read
    /// that changes the tree counts as an update that computed none.
    viewport: Vec<(u64, Rect)>,
    visibility_updates: u64,
    /// Applied layout input that no layout has computed yet.
    pending: bool,
    /// The scene's version after the last layout phase.
    version: Option<u64>,
    /// The engine-owned text source used by the last layout phase.
    layout_editing: Option<ThingId>,
    /// Changes to the tree or effective facts focus observation needs.
    focus_revision: u64,
    pub(super) paint: PaintTree,
    pub(super) builder: FrameBuilder,
    /// The painted things in paint order, as hit-testing sees them.
    pub(super) hits: Vec<HitNode<ThingId>>,
    /// Beside each hit node: what cursor resolution needs.
    pub(super) painted: Vec<Painted>,
    pub(super) painted_boxes: BTreeMap<NodeId, super::scene::PaintedBox>,
    drag: Option<Box<drag::DragLayout>>,
    pub(super) ghosts: super::ghost::Ghosts,
}

#[cfg(test)]
fn facts_heap_bytes(
    value: &Facts,
    count: crate::base::bytes::Count,
    seen: &mut crate::base::hash::WordSet<usize>,
) -> usize {
    let Facts {
        enabled: _,
        focusable: _,
        focus_order: _,
        autofocus: _,
        focused: _,
        focus_scope: _,
        selectable: _,
        item_selected: _,
        input,
        scroll: _,
        movable: _,
        resizable: _,
        draggable: _,
        reorderable: _,
        resize_hit_size: _,
        rotatable: _,
        rotate_hit_size: _,
        rotate_hit_offset: _,
        shown: _,
        active: _,
        editable_subtree: _,
    } = value;
    let Some(input) = input else { return 0 };
    let facts::InputFacts {
        kind: _,
        editable: _,
        readonly: _,
        manipulation_editable: _,
        secure: _,
        case: _,
        max_length: _,
        keyboard_type,
        autocomplete,
        caret_width: _,
    } = input;
    count.text(keyboard_type, seen) + autocomplete.as_ref().map_or(0, |text| count.text(text, seen))
}

fn layer_paint_order(entries: &[Entry], a: usize, b: usize) -> std::cmp::Ordering {
    let root = |mut index: usize| {
        while let Some(parent) = entries.get(index).and_then(|entry| entry.parent) {
            #[cfg(test)]
            PAINT_ORDER_WORK.with(|work| {
                let mut counts = work.get();
                counts[0] += 1;
                work.set(counts);
            });
            index = parent;
        }
        index
    };
    let (ar, br) = (root(a), root(b));
    ar.cmp(&br)
        .then_with(|| (a != ar).cmp(&(b != br)))
        .then_with(|| entries[a].z.total_cmp(&entries[b].z))
        .then_with(|| entries[a].thing.cmp(&entries[b].thing))
}

impl Default for Pipeline {
    fn default() -> Self {
        Pipeline::new()
    }
}

impl Pipeline {
    /// Intermediate tables and retained reads only. Text/font, paint tree,
    /// frame builder, layout tree and layout are separate owners/subtotals.
    #[cfg(test)]
    pub(super) fn intermediate_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        use std::mem::size_of;
        let Pipeline {
            frontier,
            measurer: _,
            tree: _,
            layout: _,
            nodes,
            parents,
            links,
            live: _,
            slots,
            free,
            pass: _,
            list,
            listed,
            listing,
            listed_mark: _,
            complete: _,
            read_view: _,
            volatile,
            draws,
            draw_nodes,
            paint_starts,
            paint_children,
            paint_ranges,
            paint_frontier_starts,
            paint_frontier_children,
            paint_frontier_ranges,
            paint_frontier_overlay_start: _,
            paint_frontier_dirty: _,
            paint_order_dirty: _,
            paint_resort,
            paint_overlays_dirty: _,
            paint_overlay_start: _,
            paint_layered: _,
            draw_reports,
            draw_tracker,
            draw_tracked: _,
            draw_era: _,
            reports,
            tracker,
            touched,
            entries,
            input_root: _,
            input_overlay: _,
            input_range: _,
            styles,
            children,
            kids,
            kid_range,
            scroll,
            scroll_bounces,
            too_deep,
            refused,
            sync,
            reveal: _,
            anchoring_skips,
            retained_layout,
            seen: geometry_seen,
            on_screen,
            next_on_screen,
            visibility,
            viewport,
            visibility_updates: _,
            pending: _,
            version: _,
            layout_editing: _,
            focus_revision: _,
            paint: _,
            builder: _,
            hits,
            painted,
            painted_boxes,
            ghosts,
            drag,
        } = self;
        let mut bytes = frontier.heap_bytes(count)
            + drag.as_ref().map_or(0, |drag| drag.heap_bytes())
            + slots.capacity() * size_of::<Slot>()
            + free.capacity() * size_of::<NodeId>()
            + list.capacity() * size_of::<SceneThing>()
            + listed.capacity() * size_of::<SceneThing>()
            + volatile.capacity() * size_of::<usize>()
            + draws.capacity() * size_of::<Option<Box<super::draw::DrawRead>>>()
            + draw_nodes.capacity() * size_of::<NodeId>()
            + paint_starts.capacity() * size_of::<usize>()
            + paint_children.capacity() * size_of::<usize>()
            + paint_ranges.capacity() * size_of::<(u32, u32)>()
            + paint_frontier_starts.capacity() * size_of::<usize>()
            + paint_frontier_children.capacity() * size_of::<usize>()
            + count.map(paint_frontier_ranges.len(), size_of::<usize>(), size_of::<(u32, u32)>())
            + touched.capacity() * size_of::<ThingId>()
            + entries.capacity() * size_of::<Entry>()
            + styles.capacity() * size_of::<(usize, Style)>()
            + children.capacity() * size_of::<(usize, NodeId)>()
            + kids.capacity() * size_of::<usize>()
            + kid_range.capacity() * size_of::<(u32, u32)>()
            + refused.capacity() * size_of::<ThingId>()
            + sync.capacity() * size_of::<(ThingId, Leaf, Value)>()
            + geometry_seen.capacity() * size_of::<Option<Seen>>()
            + on_screen.capacity() * size_of::<ThingId>()
            + next_on_screen.capacity() * size_of::<ThingId>()
            + visibility.capacity() * size_of::<Visibility>()
            + viewport.capacity() * size_of::<(u64, Rect)>()
            + hits.capacity() * size_of::<HitNode<ThingId>>()
            + painted.capacity() * size_of::<Painted>()
            + count.map(painted_boxes.len(), size_of::<NodeId>(), size_of::<super::scene::PaintedBox>())
            + count.map(nodes.len(), size_of::<ThingId>(), size_of::<NodeId>())
            + count.map(parents.len(), size_of::<ThingId>(), size_of::<ThingId>())
            + count.map(links.len(), size_of::<ThingId>(), size_of::<Vec<super::links::Link>>())
            + count.map(scroll.len(), size_of::<ThingId>(), size_of::<ScrollHold>())
            + count.set(scroll_bounces.len(), size_of::<ThingId>())
            + count.set(too_deep.len(), size_of::<ThingId>())
            + count.set(anchoring_skips.len(), size_of::<ThingId>())
            + count.set(retained_layout.len(), size_of::<ThingId>())
            + count.set(paint_resort.len(), size_of::<usize>())
            + listing.as_ref().map_or(0, |list| list.capacity() * size_of::<Listed>())
            + ghosts.heap_bytes(count, seen)
            + draw_reports.retained_heap_bytes(count, seen)
            + reports.retained_heap_bytes(count, seen);
        for tracker in [tracker, draw_tracker].into_iter().flatten() {
            bytes += count
                .shared(Rc::as_ptr(tracker) as usize, Rc::strong_count(tracker), 2 * size_of::<usize>(), seen)
                .unwrap_or(0);
        }
        for links in links.values() {
            bytes += links.capacity() * size_of::<super::links::Link>();
            for link in links {
                let super::links::Link { index: _, start: _, end: _, url } = link;
                bytes += count.text(url, seen);
            }
        }
        for entry in entries {
            let Entry {
                thing: _,
                parent: _,
                depth: _,
                node: _,
                visible: _,
                position: _,
                direction: _,
                scroller: _,
                z: _,
                text: _,
                facts,
            } = entry;
            bytes += facts_heap_bytes(facts, count, seen);
        }
        for slot in slots {
            let Slot { thing: _, read, pass: _, index: _, text: _, written: _, touched: _, covered: _ } =
                slot;
            if let Some(read) = read {
                let Read {
                    _copies: _,
                    mark: _,
                    leaves,
                    resolved,
                    inherited: _,
                    visual_deferred: _,
                    visible: _,
                    position: _,
                    direction: _,
                    scroller: _,
                    z: _,
                    text: _,
                    facts,
                    style,
                } = &**read;
                bytes += size_of::<Read>()
                    + leaves.capacity() * size_of::<Leaf>()
                    + style.retained_heap_bytes()
                    + facts_heap_bytes(facts, count, seen)
                    + resolved.as_ref().map_or(0, |read| read.retained_heap_bytes(count, seen));
            }
        }
        bytes += styles.iter().map(|(_, style)| style.retained_heap_bytes()).sum::<usize>();
        bytes += draws.iter().flatten().map(|read| read.retained_heap_bytes(count, seen)).sum::<usize>();
        for hold in scroll.values() {
            let ScrollHold {
                offset: _,
                zoom: _,
                overscroll: _,
                rebound: _,
                fade: _,
                strip: _,
                seen_offset,
                seen_zoom,
                source_epoch: _,
                sources: _,
                effective: _,
            } = hold;
            for value in [seen_offset, seen_zoom].into_iter().flatten() {
                bytes += value.bytes(seen, count);
            }
        }
        bytes += sync.iter().map(|(_, _, value)| value.bytes(seen, count)).sum::<usize>();
        bytes
    }

    /// Sparse paint payloads only; the dense pointer index is not this total.
    #[cfg(test)]
    pub(super) fn paint_record_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        self.draws.iter().flatten().map(|read| read.retained_heap_bytes(count, seen)).sum()
    }

    pub(super) fn install_package_fonts(
        &mut self,
        fonts: &crate::text::package::PackageFonts,
        memory: crate::base::memory::Memory,
    ) -> Result<(), crate::text::FontError> {
        let Some(measurer) = self.measurer.as_mut() else {
            return Err(crate::text::FontError::Malformed("font registry is unavailable"));
        };
        measurer.install_package_fonts(fonts, memory)?;
        self.invalidate();
        Ok(())
    }

    pub fn new() -> Self {
        // BUNDLED_FONTS is compiled in; without it the pipeline still lays
        // out and paints everything but text.
        let measurer = FontRegistry::bundled().ok().map(TextMeasurer::new);
        Pipeline {
            frontier: frontier::Frontier::default(),
            measurer,
            tree: LayoutTree::new(),
            layout: Layout::new(),
            nodes: BTreeMap::new(),
            parents: BTreeMap::new(),
            links: BTreeMap::new(),
            live: Live::default(),
            slots: Vec::new(),
            free: Vec::new(),
            pass: 0,
            list: Vec::new(),
            listed: Vec::new(),
            listing: None,
            listed_mark: None,
            complete: false,
            read_view: None,
            volatile: Vec::new(),
            draws: Vec::new(),
            draw_nodes: Vec::new(),
            paint_starts: Vec::new(),
            paint_children: Vec::new(),
            paint_ranges: Vec::new(),
            paint_frontier_starts: Vec::new(),
            paint_frontier_children: Vec::new(),
            paint_frontier_ranges: BTreeMap::new(),
            paint_frontier_overlay_start: 0,
            paint_frontier_dirty: true,
            paint_order_dirty: true,
            paint_resort: BTreeSet::new(),
            paint_overlays_dirty: false,
            paint_overlay_start: 0,
            paint_layered: false,
            draw_reports: Reports::new(),
            draw_tracker: None,
            draw_tracked: false,
            draw_era: 0,
            reports: Reports::new(),
            tracker: None,
            touched: Vec::new(),
            entries: Vec::new(),
            input_root: None,
            input_overlay: false,
            input_range: None,
            styles: Vec::new(),
            children: Vec::new(),
            kids: Vec::new(),
            kid_range: Vec::new(),
            scroll: BTreeMap::new(),
            scroll_bounces: BTreeSet::new(),
            too_deep: BTreeSet::new(),
            refused: Vec::new(),
            sync: Vec::new(),
            reveal: None,
            anchoring_skips: BTreeSet::new(),
            retained_layout: BTreeSet::new(),
            seen: Vec::new(),
            on_screen: Vec::new(),
            next_on_screen: Vec::new(),
            visibility: Vec::new(),
            viewport: Vec::new(),
            visibility_updates: 0,
            pending: false,
            version: None,
            layout_editing: None,
            focus_revision: 0,
            paint: PaintTree::new(),
            builder: FrameBuilder::new(),
            hits: Vec::new(),
            painted: Vec::new(),
            painted_boxes: BTreeMap::new(),
            drag: None,
            ghosts: super::ghost::Ghosts::default(),
        }
    }

    /// The geometry of the last layout pass.
    pub fn geometry(&self) -> Geometry<'_> {
        Geometry::new(&self.tree, &self.layout, &self.nodes, &self.parents, self.live)
            .with_painted(&self.painted_boxes)
            .with_ghosts(&self.ghosts)
    }

    /// The last physical frame bounds; settled readout bounds stay separate.
    pub(super) fn painted_bounds(
        &self,
        thing: ThingId,
        node: NodeId,
    ) -> Result<Rect, super::scene::GeometryError> {
        match self.painted_boxes.get(&node) {
            Some(painted) => Ok(painted.bounds),
            None => self.viewport_bounds(thing, node),
        }
    }

    /// The layout results (settled geometry of the last pass).
    pub fn layout(&self) -> &Layout {
        &self.layout
    }

    pub fn tree(&self) -> &LayoutTree {
        &self.tree
    }

    /// The layout node of a listed thing.
    pub fn node_of(&self, thing: ThingId) -> Option<NodeId> {
        self.nodes.get(&thing).copied()
    }

    /// The things of the last pass in tree pre-order.
    pub fn things(&self) -> impl Iterator<Item = ThingId> + '_ {
        self.entries.iter().map(|e| e.thing).filter(|thing| !self.ghosts.detached(*thing))
    }

    pub(super) fn focus_revision(&self) -> u64 {
        self.focus_revision
    }

    /// The next layout must run even if no input changed: the viewport,
    /// density or direction changed, or engine-held state moved.
    pub fn invalidate(&mut self) {
        self.pending = true;
    }

    /// The things a scene listed deeper than THING_DEPTH since the last
    /// call (07 §8.7): each is left out of layout, paint, hit-testing and
    /// semantics with its subtree while the scene lists it, and is named
    /// here once.
    pub(super) fn take_refused(&mut self) -> Vec<ThingId> {
        std::mem::take(&mut self.refused)
    }

    /// The listed thing's entry in the current pass.
    pub(super) fn entry_of(&self, thing: ThingId) -> Option<&Entry> {
        self.position_of(thing).and_then(|index| self.entries.get(index))
    }

    /// The index of the listed thing's entry in the current pass.
    pub(super) fn index_of(&self, thing: ThingId) -> Option<usize> {
        self.position_of(thing)
    }

    /// The children of the entry at `index`, in child order.
    /// A listed thing's bounds in the viewport space, as the last layout
    /// gives them (`Geometry::bounds`).
    pub(super) fn viewport_bounds(
        &self,
        thing: ThingId,
        node: NodeId,
    ) -> Result<Rect, super::scene::GeometryError> {
        // The last visibility update computed them for the tree and layout
        // of now: layout changes only in a pass, every pass ends with that
        // update, and a read that changes the tree counts as one.
        match self.viewport.get(node as usize) {
            Some(&(update, bounds)) if update == self.visibility_updates && update > 0 => Ok(bounds),
            _ => self.geometry().bounds(thing, super::scene::Space::Viewport),
        }
    }

    pub(super) fn children_of(&self, index: usize) -> &[usize] {
        let (start, len) = self.kid_range.get(index).copied().unwrap_or((0, 0));
        self.kids.get(start as usize..(start + len) as usize).unwrap_or_default()
    }

    pub(super) fn paint_children_of(&self, index: usize) -> &[usize] {
        let (start, len) = self.paint_frontier_ranges.get(&index).copied().unwrap_or((0, 0));
        self.paint_frontier_children.get(start as usize..(start + len) as usize).unwrap_or_default()
    }

    /// The layout and paint-order owners invalidate this frontier. An
    /// appearance-only frame reuses it without examining mounted siblings.
    pub(super) fn prepare_paint_frontier(&mut self) {
        if frontier::full_reference() {
            self.prepare_paint_frontier_full();
            return;
        }
        if !self.paint_frontier_dirty {
            return;
        }
        self.paint_frontier_dirty = false;
        self.paint_frontier_starts.clear();
        self.paint_frontier_children.clear();
        self.paint_frontier_ranges.clear();
        self.paint_frontier_overlay_start = 0;
        // The layout owner already retains the actual placed rows. Frozen
        // exits have their own sparse owner; neither source needs a walk of
        // every logical sibling to find the current paintable children.
        let mut candidates = self.frontier.active.clone();
        for &thing in self.ghosts.entries.keys() {
            paint_order_visit(2);
            if let Some(index) = self.position_of(thing) {
                candidates.insert(index);
            }
        }
        let mut buckets: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for index in candidates {
            paint_order_visit(2);
            let Some(entry) = self.entries.get(index) else { continue };
            let paintable = self.ghosts.contains(entry.thing)
                || (entry.facts.shown
                    && self.layout.node(entry.node).is_some_and(|node| node.seen && !node.culled));
            if !paintable {
                continue;
            }
            match (entry.position == PositionMode::Fixed, entry.parent) {
                (false, Some(parent)) => buckets.entry(parent).or_default().push(index),
                _ => self.paint_frontier_starts.push(index),
            }
        }
        let entries = &self.entries;
        let layered = self.paint_layered;
        self.paint_frontier_starts.sort_unstable_by(|a, b| {
            paint_order_visit(3);
            if layered {
                return layer_paint_order(entries, *a, *b);
            }
            match (entries[*a].position == PositionMode::Fixed, entries[*b].position == PositionMode::Fixed) {
                (false, false) => a.cmp(b),
                (false, true) => std::cmp::Ordering::Less,
                (true, false) => std::cmp::Ordering::Greater,
                (true, true) => {
                    entries[*a].z.total_cmp(&entries[*b].z).then(entries[*a].thing.cmp(&entries[*b].thing))
                }
            }
        });
        for &index in &self.paint_frontier_starts {
            paint_order_visit(0);
            if !self.paint_layered && self.entries[index].position != PositionMode::Fixed {
                self.paint_frontier_overlay_start += 1;
            }
        }
        for (parent, mut children) in buckets {
            paint_order_visit(1);
            let mixed = self.frontier.paint_mixed_z.contains(&parent);
            children.sort_unstable_by(|a, b| {
                paint_order_visit(3);
                if mixed { entries[*a].z.total_cmp(&entries[*b].z).then(a.cmp(b)) } else { a.cmp(b) }
            });
            let start = self.paint_frontier_children.len();
            self.paint_frontier_children.extend(children);
            self.paint_frontier_ranges
                .insert(parent, (start as u32, (self.paint_frontier_children.len() - start) as u32));
        }
    }

    fn prepare_paint_frontier_full(&mut self) {
        if !self.paint_frontier_dirty {
            return;
        }
        self.paint_frontier_dirty = false;
        let entries = &self.entries;
        let layout = &self.layout;
        let ghosts = &self.ghosts;
        let paintable = |index: usize| {
            entries.get(index).is_some_and(|entry| {
                ghosts.contains(entry.thing)
                    || (entry.facts.shown
                        && layout.node(entry.node).is_some_and(|node| node.seen && !node.culled))
            })
        };
        self.paint_frontier_starts.clear();
        self.paint_frontier_overlay_start = 0;
        for (at, &index) in self.paint_starts.iter().enumerate() {
            #[cfg(test)]
            PAINT_ORDER_WORK.with(|work| {
                let mut counts = work.get();
                counts[0] += 1;
                work.set(counts);
            });
            if paintable(index) {
                self.paint_frontier_starts.push(index);
                if at < self.paint_overlay_start {
                    self.paint_frontier_overlay_start += 1;
                }
            }
        }
        self.paint_frontier_children.clear();
        self.paint_frontier_ranges.clear();
        for (parent, &(at, len)) in self.paint_ranges.iter().enumerate() {
            #[cfg(test)]
            PAINT_ORDER_WORK.with(|work| {
                let mut counts = work.get();
                counts[1] += 1;
                work.set(counts);
            });
            let start = self.paint_frontier_children.len();
            self.paint_frontier_children.extend(
                self.paint_children[at as usize..(at + len) as usize].iter().copied().filter(|&index| {
                    #[cfg(test)]
                    PAINT_ORDER_WORK.with(|work| {
                        let mut counts = work.get();
                        counts[2] += 1;
                        work.set(counts);
                    });
                    paintable(index)
                }),
            );
            self.paint_frontier_ranges
                .insert(parent, (start as u32, (self.paint_frontier_children.len() - start) as u32));
        }
    }

    /// Applies a task's built-in scroll to the scroller's engine-held
    /// state. The user's scroll of a one-way offset is dropped (S4); the
    /// correction a zoom makes to it still applies (S6).
    pub(super) fn scrolled(&mut self, scrolled: Scrolled, t: f64) {
        if scrolled.zoom.is_none() && scrolled.offset_one_way {
            return;
        }
        let hold = self.scroll.entry(scrolled.thing).or_default();
        hold.offset = Some(scrolled.offset);
        if scrolled.zoom.is_some() {
            hold.zoom = scrolled.zoom;
        }
        let zoom = scrolled.zoom.or(hold.effective.map(|(_, zoom)| zoom));
        hold.effective = zoom.map(|zoom| (scrolled.offset, zoom));
        hold.fade.activity(t);
        self.invalidate();
    }

    /// Camera source ownership, separate from engine-held camera corrections.
    pub(super) fn scroll_source_epoch(&self, thing: ThingId) -> Option<u64> {
        self.scroll.get(&thing).map(|hold| hold.source_epoch)
    }

    pub(super) fn scroll_source_changed(&self, thing: ThingId, offset: &Value, zoom: &Value) -> bool {
        self.scroll.get(&thing).is_some_and(|hold| hold.source_changed(offset, zoom))
    }

    /// Applies only an actual gesture's transient camera. Multiple independent
    /// scroller rebounds retain their own owners and release clocks.
    pub(super) fn overscrolled(&mut self, change: Overscrolled) -> bool {
        let Some(hold) = self.scroll.get_mut(&change.thing) else { return false };
        let changed = hold.overscroll != change.displacement;
        hold.overscroll = change.displacement;
        hold.rebound = if change.displacement == layout::Point::new(0.0, 0.0) {
            None
        } else {
            change.release.map(|at| ScrollRebound { from: change.displacement, at })
        };
        if hold.rebound.is_some() {
            self.scroll_bounces.insert(change.thing);
        } else {
            self.scroll_bounces.remove(&change.thing);
        }
        changed
    }

    /// Samples only actual active rebound owners; it does not run layout or
    /// write source/readout offsets. Pending native gaps sleep until release.
    pub(super) fn advance_scroll_bounces(&mut self, t: f64) -> bool {
        if self.scroll_bounces.is_empty() {
            return false;
        }
        let curve = Value::Symbol(Rc::from("ease-out"));
        let mut changed = false;
        self.scroll_bounces.retain(|thing| {
            let Some(hold) = self.scroll.get_mut(thing) else { return false };
            let Some(rebound) = hold.rebound else { return false };
            if t < rebound.at {
                return true;
            }
            let progress =
                ((t - rebound.at) / crate::interaction::constants::OVERSCROLL_RETURN_MS).clamp(0.0, 1.0);
            let remaining = 1.0 - crate::motion::easing::sample(&curve, progress, 0.0);
            let displacement = layout::Point::new(rebound.from.x * remaining, rebound.from.y * remaining);
            changed |= hold.overscroll != displacement;
            hold.overscroll = displacement;
            if progress == 1.0 {
                hold.rebound = None;
            }
            progress < 1.0
        });
        changed
    }

    pub(super) fn scroll_bounce_schedule(&self, t: f64) -> (bool, Option<f64>) {
        let mut vsync = false;
        let mut due: Option<f64> = None;
        for thing in &self.scroll_bounces {
            if let Some(rebound) = self.scroll.get(thing).and_then(|hold| hold.rebound) {
                if rebound.at <= t {
                    vsync = true;
                } else {
                    due = Some(due.map_or(rebound.at, |d| d.min(rebound.at)));
                }
            }
        }
        (vsync, due)
    }

    /// The latest effective camera, including built-ins queued before layout.
    pub(super) fn effective_scroll(&self, thing: ThingId) -> Option<(layout::Point, f64)> {
        self.scroll.get(&thing)?.effective
    }

    /// Moving authored content keeps its surface and ancestor cameras;
    /// the gesture's final commit and cancellation use the same rule.
    pub(super) fn suppress_anchoring(&mut self, thing: ThingId) {
        let mut surface = None;
        let mut at = Some(thing);
        while let Some(current) = at {
            if self.scroll.contains_key(&current) {
                self.anchoring_skips.insert(current);
                if surface.is_none() {
                    surface = Some(current);
                }
            }
            at = self.parents.get(&current).copied();
        }
        for &scroller in self.scroll.keys() {
            let mut at = Some(scroller);
            while let Some(current) = at {
                if current == thing || Some(current) == surface {
                    self.anchoring_skips.insert(scroller);
                    break;
                }
                at = self.parents.get(&current).copied();
            }
        }
    }

    /// Replaces the current interaction-owned layout holds. None values
    /// are genuine absent owners, and unchanged/duplicate holds allocate
    /// nothing and do not invalidate the quiet-frame path.
    pub(super) fn retain_layout(&mut self, holds: &[Option<ThingId>]) {
        let changed = self.retained_layout.iter().any(|&old| !holds.contains(&Some(old)))
            || holds.iter().flatten().any(|thing| !self.retained_layout.contains(thing));
        if !changed {
            return;
        }
        self.retained_layout.clear();
        self.retained_layout.extend(holds.iter().flatten().copied());
        self.invalidate();
    }

    /// Shows `thing`, which a focus move went to, in the first layout of
    /// the next phase (06 §7.8): that layout lays it out, even as a culled
    /// virtual item (S7 item 7), and computes the reveal from its own
    /// positions ([`layout::Layout::reveal`]); the pending scroll effect
    /// makes the phase run (07 §7.1 step 3). A scroller the reveal moves
    /// shows its scrollbar from `t` (S12), and the sync step writes its
    /// offset (07 §7.4).
    pub(super) fn reveal(&mut self, thing: ThingId, t: f64) {
        self.reveal = Some(Reveal { thing, range: None, t });
        self.invalidate();
    }

    pub(super) fn reveal_focus(&mut self, target: crate::interaction::focus::FocusTarget<ThingId>, t: f64) {
        let thing = target.thing();
        let range = match target {
            crate::interaction::focus::FocusTarget::Link(_, index) => {
                super::links::visible(self, thing).nth(index as usize).map(|link| (link.start, link.end))
            }
            crate::interaction::focus::FocusTarget::Thing(_) => None,
        };
        self.reveal(thing, t);
        self.reveal = Some(Reveal { thing, range, t });
    }

    /// The sync step's writes after the last layout pass (07 §7.4): the
    /// effective `scroll.offset` and `scroll.zoom.value` of each scroller
    /// whose leaf reads another value. The layout task makes them first.
    pub(super) fn sync_writes(&self) -> &[(ThingId, Leaf, Value)] {
        &self.sync
    }

    /// After a layout pass, each scroller's effective offset and zoom (after
    /// the clamps and anchoring, S4, S6, S13) become the ones it holds and
    /// lays out with next, so the next anchoring corrects them rather than
    /// the requested ones. The layout input takes them as well, which is
    /// no change: laid out again, they give the same result. Where a leaf
    /// reads another value, the sync step writes the effective one to it:
    /// to a two-way lvalue, or to the engine-held value an uncontrolled
    /// leaf reads (07 §7.4, schema/00 §9.3). A one-way leaf keeps its
    /// expression's value and is never written.
    fn adopt_scroll(&mut self) {
        self.sync.clear();
        for index in self.frontier_scrollers() {
            let entry = &self.entries[index];
            #[cfg(test)]
            frontier_visit(1);
            let Some(sources) = entry.facts.scroll.map(|s| s.sources) else { continue };
            if !self.layout.laid_out_last(&self.tree, entry.node) {
                continue;
            }
            let Some(state) = self.layout.node(entry.node).and_then(|n| n.scroll) else { continue };
            let Some(hold) = self.scroll.get_mut(&entry.thing) else { continue };
            hold.effective = Some((state.offset, state.zoom));
            let before = self.tree.style(entry.node).and_then(|s| s.scroll);
            let mut style = before;
            if !sources.offset_one_way() {
                hold.offset = Some(state.offset);
                if let Some(scroll) = style.as_mut() {
                    scroll.offset = Some(state.offset);
                }
                let value = point_value(state.offset.x, state.offset.y);
                if hold.seen_offset.as_ref() != Some(&value) {
                    self.sync.push((entry.thing, leaf!("scroll.offset"), value));
                }
            }
            if !sources.zoom_one_way() {
                hold.zoom = Some(state.zoom);
                if let Some(scroll) = style.as_mut() {
                    scroll.zoom = state.zoom;
                }
                let value = number(state.zoom);
                if hold.seen_zoom.as_ref() != Some(&value) {
                    self.sync.push((entry.thing, leaf!("scroll.zoom.value"), value));
                }
            }
            if style != before
                && let Some(current) = self.tree.style_mut(entry.node)
            {
                current.scroll = style;
            }
        }
    }

    /// Layout input is known to be dirty: the next frame lays out even
    /// without a task.
    pub fn needs_layout(&self) -> bool {
        self.pending
    }

    pub(super) fn position_of(&self, thing: ThingId) -> Option<usize> {
        #[cfg(test)]
        TOPOLOGY_MAP_WORK.with(|work| work.set(work.get() + 1));
        let node = *self.nodes.get(&thing)?;
        let slot = self.slots.get(node as usize)?;
        (slot.pass == self.pass && slot.thing == Some(thing)).then_some(slot.index)
    }

    /// The node of `thing`, allocated when it has none.
    fn node_for(&mut self, thing: ThingId) -> Option<NodeId> {
        #[cfg(test)]
        TOPOLOGY_MAP_WORK.with(|work| work.set(work.get() + 1));
        if let Some(&node) = self.nodes.get(&thing) {
            return Some(node);
        }
        let node = match self.free.pop() {
            Some(node) => node,
            None => {
                let next = NodeId::try_from(self.slots.len()).ok().filter(|&n| n <= MAX_NODE_ID)?;
                self.slots.push(Slot::FREE);
                next
            }
        };
        if let Some(slot) = self.slots.get_mut(node as usize) {
            *slot = Slot { thing: Some(thing), ..Slot::FREE };
        }
        self.nodes.insert(thing, node);
        Some(node)
    }

    /// Reads the scene into entries and applies them to the layout tree and
    /// the text measurer. Returns whether any layout input changed.
    fn read(&mut self, scene: &mut dyn Scene, view: &View, editing: Option<&Editing>) -> bool {
        let input_root = scene.input_root();
        let input_changed = self.input_root != input_root;
        self.input_root = input_root;
        self.input_overlay = self.input_root.is_some_and(|root| scene.overlay_root(root));
        self.capture_exits(scene);
        // Retained reads the scene does not report since the last pass read
        // as before: only reported ones need checking. Reports about other
        // handles than the retained ones (a new scene) say nothing.
        let tracker = scene.take_touched(&self.reports, &mut self.touched);
        let tracked = same_tracker(tracker.as_ref(), self.tracker.as_ref());
        self.tracker = tracker;
        for thing in &self.touched {
            if let Some(slot) = self.nodes.get(thing).and_then(|&node| self.slots.get_mut(node as usize)) {
                slot.touched = true;
            }
        }
        // The same listing as the last pass, every listed thing in the
        // tree: only the things whose read may differ need reading.
        let same_listing = self.complete
            && self.read_view == Some(*view)
            && self.listing.is_some()
            && self.listed_mark.is_some_and(|mark| scene.structure_unchanged_since(mark));
        #[cfg(test)]
        let same_listing = same_listing && !FORCE_TOPOLOGY_REBUILD.with(std::cell::Cell::get);
        if tracked && same_listing {
            let changed = self.read_changed(scene, view, editing);
            if input_changed {
                self.update_input_range();
            }
            return changed;
        }
        self.pass = self.pass.wrapping_add(1).max(1);
        self.read_view = Some(*view);
        let listed_mark = scene.mark();
        scene.things(&mut self.list);
        let mut list = std::mem::take(&mut self.list);
        self.merge_ghosts(scene, &mut list);
        self.list = list;
        let mut index = 0;
        let mut flags = RowFlags::default();
        let same_things = self.list == self.listed;
        if !same_things {
            self.frontier.ready = false;
        }
        let reuse = self.listing.is_some() && same_things;
        #[cfg(test)]
        let reuse = reuse && !FORCE_TOPOLOGY_REBUILD.with(std::cell::Cell::get);
        let mut listing =
            if reuse { self.listing.take().unwrap_or_default() } else { Vec::with_capacity(self.list.len()) };
        let mut reusable = true;
        let list = std::mem::take(&mut self.list);
        let refused_before = std::mem::take(&mut self.too_deep);
        self.volatile.clear();
        for (row, thing) in list.iter().enumerate() {
            let Listed { parent, depth, node } = if reuse {
                listing[row]
            } else {
                let parent = match thing.parent {
                    None => None,
                    // A thing whose parent was not listed first is not shown.
                    Some(parent) => match self.position_of(parent) {
                        Some(index) => Some(index),
                        None => {
                            reusable = false;
                            continue;
                        }
                    },
                };
                if self.position_of(thing.id).is_some() {
                    reusable = false;
                    continue;
                }
                // A thing deeper than THING_DEPTH is left out; its children then
                // find their parent unlisted (07 §8.7).
                let depth = parent.and_then(|p| self.entries.get(p)).map_or(0, |p| p.depth + 1);
                if depth > THING_DEPTH {
                    reusable = false;
                    if !refused_before.contains(&thing.id) {
                        self.refused.push(thing.id);
                    }
                    self.too_deep.insert(thing.id);
                    continue;
                }
                let Some(node) = self.node_for(thing.id) else {
                    reusable = false;
                    continue;
                };
                if let Some(parent) = thing.parent {
                    #[cfg(test)]
                    TOPOLOGY_MAP_WORK.with(|work| work.set(work.get() + 1));
                    self.parents.insert(thing.id, parent);
                }
                let accepted = Listed { parent, depth, node };
                listing.push(accepted);
                accepted
            };
            self.read_row(
                scene,
                view,
                editing,
                tracked,
                thing,
                Listed { parent, depth, node },
                index,
                &mut flags,
            );
            if self.read_every_pass(node) {
                self.volatile.push(index);
            }
            index += 1;
        }
        flags.structure_changed |= self.entries.len() != index;
        self.entries.truncate(index);
        if !same_things {
            self.list = std::mem::replace(&mut self.listed, list);
        }
        // An identical topology keeps its one retained listing; the rebuilt
        // temporary is dropped instead of becoming a second full scratch copy.
        self.listing = reusable.then_some(listing);
        self.listed_mark = listed_mark;
        let removed = self.remove_stale();
        if flags.focus_changed || flags.structure_changed || removed {
            self.focus_revision = self.focus_revision.wrapping_add(1);
        }
        let changed = flags.changed || removed;
        // A removal may take listed nodes out of the tree with a subtree;
        // then the next pass reads every thing again.
        self.complete = !removed;
        let changed = changed | self.apply(flags.structure_changed || removed);
        self.tree_changed(changed);
        self.update_input_range();
        changed
    }

    fn update_input_range(&mut self) {
        self.input_range = self
            .input_root
            .and_then(|root| self.index_of(root))
            .map(|start| (start, self.subtree_end(start)));
    }
    /// L06 §4.12 item6 is an actual layer-root fallback, not invented geometry.
    pub(super) fn overlay_hit_fallback(&self) -> Option<ThingId> {
        self.input_overlay.then_some(self.input_root).flatten()
    }
    pub(super) fn hit(&self, point: layout::Point) -> Option<ThingId> {
        super::hit::hit_test(&self.hits, point).or_else(|| self.overlay_hit_fallback())
    }

    pub(super) fn input_allowed(&self, index: usize) -> bool {
        match (self.input_root, self.input_range) {
            (None, _) => true,
            (Some(_), Some((start, end))) => (start..end).contains(&index),
            _ => false,
        }
    }

    /// A read changed the layout tree: bounds it gives may differ from the
    /// last visibility update's until the next layout pass.
    fn tree_changed(&mut self, changed: bool) {
        if changed {
            self.visibility_updates += 1;
        }
    }

    /// A pass over the same listing (`read`): reads the things the scene
    /// reported, those read every pass and the subtrees below a thing whose
    /// passed-down input changed, in listing order. Every other thing keeps
    /// its entry, as a full pass keeps it.
    fn read_changed(&mut self, scene: &mut dyn Scene, view: &View, editing: Option<&Editing>) -> bool {
        let mut rows = std::mem::take(&mut self.volatile);
        for thing in self.touched.iter().chain(editing.map(|e| &e.thing)) {
            if let Some(slot) = self.nodes.get(thing).and_then(|&node| self.slots.get(node as usize))
                && slot.pass == self.pass
                && slot.thing == Some(*thing)
            {
                rows.push(slot.index);
            }
        }
        rows.sort_unstable();
        rows.dedup();
        let mut flags = RowFlags::default();
        let mut volatile = Vec::new();
        let (mut next, mut cursor, mut forced_until) = (0, 0, 0);
        loop {
            while rows.get(next).is_some_and(|&row| row < cursor) {
                next += 1;
            }
            let row = if cursor < forced_until {
                cursor
            } else if let Some(&row) = rows.get(next) {
                row
            } else {
                break;
            };
            cursor = row + 1;
            let (Some(&thing), Some(&listed)) =
                (self.listed.get(row), self.listing.as_ref().and_then(|listing| listing.get(row)))
            else {
                break;
            };
            let before = self.entries.get(row).map(Entry::passed_down);
            self.read_row(scene, view, editing, true, &thing, listed, row, &mut flags);
            if self.read_every_pass(listed.node) {
                volatile.push(row);
            }
            if self.entries.get(row).map(Entry::passed_down) != before {
                forced_until = forced_until.max(self.subtree_end(row));
            }
        }
        self.volatile = volatile;
        if flags.focus_changed || flags.structure_changed {
            self.focus_revision = self.focus_revision.wrapping_add(1);
        }
        let changed = flags.changed | self.apply(flags.structure_changed);
        self.tree_changed(changed);
        changed
    }

    /// Whether a thing keeps no read a later pass can reuse without a check.
    fn read_every_pass(&self, node: NodeId) -> bool {
        self.slots.get(node as usize).is_none_or(|slot| {
            slot.read.as_ref().is_none_or(|read| read.mark.is_none() || read.resolved.is_none())
        })
    }

    /// The listed things read since the last call, kept or not.
    #[cfg(test)]
    pub(super) fn take_row_reads() -> usize {
        ROW_READS.with(|reads| reads.replace(0))
    }

    /// The index after the last entry of `row`'s subtree.
    fn subtree_end(&self, row: usize) -> usize {
        let Some(depth) = self.entries.get(row).map(|e| e.depth) else { return row + 1 };
        let after = self.entries.iter().skip(row + 1).position(|e| e.depth <= depth);
        after.map_or(self.entries.len(), |at| row + 1 + at)
    }

    /// Reads one listed thing into the entry at `index`, keeping its last
    /// read while that reads as before.
    #[allow(clippy::too_many_arguments)]
    fn read_row(
        &mut self,
        scene: &mut dyn Scene,
        view: &View,
        editing: Option<&Editing>,
        tracked: bool,
        thing: &SceneThing,
        listed: Listed,
        index: usize,
        flags: &mut RowFlags,
    ) {
        self.frontier.sources.insert(index);
        let Listed { parent, depth, node } = listed;
        #[cfg(test)]
        ROW_READS.with(|reads| reads.set(reads.get() + 1));
        if let Some(slot) = self.slots.get_mut(node as usize) {
            slot.pass = self.pass;
            slot.index = index;
        }
        if let Some(ghost) = self.ghosts.entries.get_mut(&thing.id) {
            let old = self.entries.get(index);
            flags.structure_changed |= old
                .is_none_or(|entry| entry.thing != thing.id || entry.parent != parent)
                || !self.tree.contains(node);
            flags.focus_changed |= old.is_some_and(|entry| entry.facts.shown || entry.facts.active);
            ghost.entry.node = node;
            let mut entry = ghost.entry.clone();
            entry.parent = parent;
            entry.depth = depth;
            entry.visible = true;
            entry.scroller = false;
            entry.text = None;
            entry.facts.enabled = false;
            entry.facts.focusable = Some(false);
            entry.facts.autofocus = false;
            entry.facts.focused = None;
            entry.facts.focus_scope = None;
            entry.facts.selectable = false;
            entry.facts.input = None;
            entry.facts.scroll = None;
            entry.facts.movable = None;
            entry.facts.resizable = None;
            entry.facts.rotatable = false;
            entry.facts.shown = false;
            entry.facts.active = false;
            entry.facts.editable_subtree = false;
            flags.changed |= self.layout.request_flow_bands(node, false);
            if self.tree.style(node).is_none_or(|style| style != &ghost.style) {
                self.styles.push((index, ghost.style.clone()));
            }
            if let Some(current) = self.entries.get_mut(index) {
                *current = entry;
            } else {
                self.entries.push(entry);
            }
            if let Some(slot) = self.slots.get_mut(node as usize) {
                slot.read = None;
                slot.text = ghost.text_input.as_ref().is_some_and(|input| input.wanted(&ghost.plan.targets));
            }
            return;
        }
        if scene.navigation_covered(thing.id)
            && let Some(read) = self.slots.get(node as usize).and_then(|slot| slot.read.as_deref())
        {
            let mut facts = read.facts.clone();
            facts.active = false;
            let entry = Entry {
                thing: thing.id,
                parent,
                depth,
                node,
                visible: read.visible,
                position: read.position,
                direction: read.direction,
                scroller: read.scroller,
                z: read.z,
                text: read.text,
                facts,
            };
            flags.structure_changed |=
                self.entries.get(index).is_none_or(|old| old.thing != thing.id || old.parent != parent);
            if let Some(current) = self.entries.get_mut(index) {
                *current = entry;
            } else {
                self.entries.push(entry);
            }
            let mut style = read.style.clone();
            if let Some(laid) = self.layout.node(node).filter(|laid| laid.seen) {
                style.width = SizeValue::Length(Length::px(laid.frame.width));
                style.height = SizeValue::Length(Length::px(laid.frame.height));
                style.min_width = None;
                style.min_height = None;
                style.max_width = None;
                style.max_height = None;
                style.aspect_ratio = None;
                style.grow = 0.0;
                style.shrink = 0.0;
                style.basis = None;
                style.direction = Some(read.direction);
                if parent.is_none() || read.position == PositionMode::Fixed {
                    style.x = Length::px(laid.frame.x);
                    style.y = Length::px(laid.frame.y);
                }
            }
            self.styles.push((index, style));
            if let Some(slot) = self.slots.get_mut(node as usize) {
                slot.covered = true;
            }
            return;
        }
        let uncovered =
            self.slots.get_mut(node as usize).is_some_and(|slot| std::mem::take(&mut slot.covered));
        if uncovered {
            self.tree.invalidate_measurement(node);
        }
        let inherited = parent.and_then(|p| self.entries.get(p)).map_or(view.direction, |e| e.direction);
        let parent_shown = parent.and_then(|p| self.entries.get(p)).is_none_or(|e| e.facts.shown);
        // A thing whose leaves read as before keeps its last read; the
        // focused input's text comes from the engine, not its leaves.
        let edited = editing.is_some_and(|e| e.thing == thing.id);
        let touched = self.slots.get_mut(node as usize).is_none_or(|s| std::mem::take(&mut s.touched));
        let kept = if !edited && !uncovered {
            self.slots.get(node as usize).and_then(|s| s.read.as_deref()).filter(|r| {
                r.inherited == inherited
                    && (!r.visual_deferred || !parent_shown)
                    && r.mark.map_or_else(
                        || scene.unchanged(thing.id),
                        |mark| match &r.resolved {
                            Some(_) if tracked && !touched => true,
                            Some(reads) => scene.resolved_reads_unchanged_since(thing.id, reads, mark),
                            None => scene.unchanged_leaves_since(thing.id, &r.leaves, mark),
                        },
                    )
            })
        } else {
            None
        };
        if let Some(read) = kept {
            let inherited_facts = parent
                .and_then(|p| self.entries.get(p))
                .map(|e| (e.facts.shown, e.facts.active, e.facts.editable_subtree));
            // Keep the same resolved entry; only ancestor-dependent
            // facts need folding again when its own inputs are current.
            if let Some(entry) = self.entries.get_mut(index).filter(|e| e.thing == thing.id) {
                flags.structure_changed |= entry.parent != parent || !self.tree.contains(node);
                entry.parent = parent;
                entry.depth = depth;
                let (shown, active, editable) = inherited_facts.unwrap_or((true, true, true));
                let old_shown = entry.facts.shown;
                let old_focusable = entry.facts.can_focus();
                entry.facts.shown = read.facts.shown && shown;
                entry.facts.active = read.facts.active && active;
                entry.facts.editable_subtree = read.facts.editable_subtree && editable;
                flags.focus_changed |=
                    old_shown != entry.facts.shown || old_focusable != entry.facts.can_focus();
                if !self.tree.contains(node) {
                    self.styles.push((index, read.style.clone()));
                }
                return;
            }
            let mut facts = read.facts.clone();
            facts.derive(parent.and_then(|p| self.entries.get(p)).map(|e| &e.facts));
            let entry = Entry {
                thing: thing.id,
                parent,
                depth,
                node,
                visible: read.visible,
                position: read.position,
                direction: read.direction,
                scroller: read.scroller,
                z: read.z,
                text: read.text,
                facts,
            };
            if !self.tree.contains(node) {
                self.styles.push((index, read.style.clone()));
            }
            flags.structure_changed = true;
            if let Some(current) = self.entries.get_mut(index) {
                *current = entry;
            } else {
                self.entries.push(entry);
            }
            return;
        }
        let geometry = Geometry::new(&self.tree, &self.layout, &self.nodes, &self.parents, self.live);
        let overlay_default = scene.overlay_trap_default(&geometry, thing.id);
        let mut read_leaves = Vec::new();
        let mut leaves = SceneLeaves {
            scene: &mut *scene,
            geometry: &geometry,
            thing: thing.id,
            read: Some(&mut read_leaves),
        };
        let scroller = matches!(leaves.leaf(leaf!("scroll.scrollable")), Value::Boolean(true));
        let sources = scroller.then(|| ScrollSources {
            offset: leaves.bind_source(leaf!("scroll.offset")),
            zoom: leaves.bind_source(leaf!("scroll.zoom.value")),
        });
        let (scroll_state, offset_written) = match sources {
            Some(sources) => {
                let offset = leaves.leaf(leaf!("scroll.offset"));
                let zoom = leaves.leaf(leaf!("scroll.zoom.value"));
                let hold = self.scroll.entry(thing.id).or_default();
                let offset_written = hold.sync(offset, zoom, sources);
                (ScrollState { offset: hold.offset, zoom: hold.zoom }, offset_written)
            }
            None => (ScrollState::default(), false),
        };
        let image_source = leaves.leaf(leaf!("content.image.source"));
        let image_density = self.layout.environment().density;
        let resolved_image =
            leaves.scene.image(thing.id, leaf!("content.image.source"), &image_source, image_density);
        let image_crop = crate::paint::images::crop(&leaves.leaf(leaf!("content.image.crop")));
        if leaves.scene.has_video(thing.id) {
            // Register readiness even before the decoder knows dimensions.
            leaves.leaf(leaf!("content.video.source"));
        }
        let kind = paragraph_kind(&mut leaves);
        let display = parent_shown.then(|| {
            if kind.is_input() {
                // A focused input shows its editing text: the value with any
                // preedit (I3).
                let value = match editing.filter(|e| e.thing == thing.id) {
                    Some(e) => Rc::from(e.display.as_str()),
                    None => text_of(leaves.leaf(leaf!("input.value"))),
                };
                if value.is_empty() {
                    (text_of(leaves.leaf(leaf!("input.placeholder"))), true)
                } else {
                    (value, false)
                }
            } else {
                (text_of(leaves.leaf(leaf!("content.text.value"))), false)
            }
        });
        let shows_text = display.as_ref().is_some_and(|(text, _)| kind.is_input() || !text.is_empty());
        // An invisible ancestor excludes this subtree from layout (E1).
        // Keep its last visual input; a reveal always reads it afresh.
        let mut style = if parent_shown {
            layout_style(&mut leaves, scroll_state, shows_text)
        } else {
            let mut style = self
                .slots
                .get(node as usize)
                .and_then(|s| s.read.as_deref())
                .map_or_else(Style::default, |r| r.style.clone());
            style.visible = !matches!(leaves.leaf(leaf!("existence.visible")), Value::Boolean(false));
            style
        };
        if parent_shown && let Ok(Some(image)) = &resolved_image {
            let (width, height) = image.cropped_size(image_crop);
            let previous = self.tree.style(node).map(|style| &style.content);
            style.content = leaves.scene.combine_content(
                style.content,
                layout::Content::Natural { width, height },
                previous,
            );
        }
        if parent_shown && let Some((_, width, height)) = leaves.scene.video(thing.id) {
            let previous = self.tree.style(node).map(|style| &style.content);
            style.content = leaves.scene.combine_content(
                style.content,
                layout::Content::Natural { width: f64::from(width), height: f64::from(height) },
                previous,
            );
        }
        if parent_shown {
            match super::vector::intrinsic(&mut leaves) {
                Ok(Some(vector)) => {
                    let previous = self.tree.style(node).map(|style| &style.content);
                    style.content = leaves.scene.combine_content(style.content, vector, previous);
                }
                Ok(None) => {}
                Err(error) => leaves.scene.motion_error(error.code, &error.message),
            }
        }
        if parent_shown {
            let direction = style.direction.unwrap_or(inherited);
            match super::canvas::intrinsic(&mut leaves, self.measurer.as_ref().map(|m| m.fonts()), direction)
            {
                Ok(Some(canvas)) => {
                    let previous = self.tree.style(node).map(|style| &style.content);
                    style.content = leaves.scene.combine_content(style.content, canvas, previous);
                }
                Ok(None) => {}
                Err(error) => leaves.scene.motion_error(error.code, &error.message),
            }
        }
        style.each_group = thing.each;
        if let Some(scroll) = style.scroll.as_mut()
            && let Some(hold) = self.scroll.get_mut(&thing.id)
        {
            let size = self.layout.node(node).map_or(Size::ZERO, |n| n.frame.size());
            hold.follow_zoom(scroll, size, offset_written);
        }
        let direction = style.direction.unwrap_or(inherited);
        let z = super::style::z(&mut leaves);
        let resolved = facts::read_layer(&mut leaves, kind, sources, style.visible, overlay_default);
        let mut facts = resolved.clone();
        facts.derive(parent.and_then(|p| self.entries.get(p)).map(|e| &e.facts));
        let shown = if let Some((text, placeholder)) = display.filter(|_| shows_text && facts.shown) {
            if let Some(measurer) = self.measurer.as_mut() {
                let resolved = text_style(&mut leaves, direction, measurer.fonts()).and_then(|mut style| {
                    style.secure = !placeholder && facts.input.as_ref().is_some_and(|input| input.secure);
                    let spans = text_spans(&mut leaves, &style, &text, measurer.fonts())?;
                    Ok((style, spans))
                });
                match resolved {
                    Ok((text_style, spans)) => {
                        let links = if kind.is_input() {
                            Vec::new()
                        } else {
                            super::links::read(
                                &leaves.leaf(leaf!("content.text.runs")),
                                crate::unicode::graphemes(&text).count(),
                            )
                        };
                        if links.is_empty() {
                            self.links.remove(&thing.id);
                        } else {
                            self.links.insert(thing.id, links);
                        }
                        let updated = measurer.set_spans(node, &text, &text_style, kind, &spans);
                        if updated {
                            self.tree.invalidate_measurement(node);
                        }
                        flags.changed |= updated;
                        Some(Shown { kind, placeholder })
                    }
                    Err(error) => {
                        leaves.scene.motion_error(error.code, &error.message);
                        measurer.remove(node);
                        self.links.remove(&thing.id);
                        None
                    }
                }
            } else {
                None
            }
        } else {
            self.links.remove(&thing.id);
            if let Some(measurer) = self.measurer.as_mut() {
                measurer.remove(node);
            }
            None
        };
        scene.retain_presented_reads(thing.id, &mut read_leaves);
        read_leaves.sort_unstable();
        read_leaves.dedup();
        let mark = scene.mark();
        if let Some(slot) = self.slots.get_mut(node as usize) {
            slot.text = shown.is_some();
            // A thing with engine-held scroll state reads its scroll
            // leaves every pass (the sync of `ScrollHold`).
            slot.read = (!scroller && !edited).then(|| {
                Box::new(Read {
                    #[cfg(test)]
                    _copies: ReadCopies,
                    mark,
                    resolved: scene.resolve_presented_reads(thing.id, &read_leaves),
                    leaves: read_leaves,
                    inherited,
                    visual_deferred: !parent_shown,
                    visible: style.visible,
                    position: style.position,
                    direction,
                    scroller,
                    z,
                    text: shown,
                    facts: resolved,
                    style: style.clone(),
                })
            });
        }
        // The real reorderable capability consumes solver row identity. Its
        // normal settled layout prepares first-claim and across-target queries.
        let row_query =
            facts.reorderable && matches!(style.flow, layout::Flow::Wrap { .. } | layout::Flow::Grid { .. });
        flags.changed |= self.layout.request_flow_bands(node, row_query);
        let entry = Entry {
            thing: thing.id,
            parent,
            depth,
            node,
            visible: style.visible,
            position: style.position,
            direction,
            scroller,
            z,
            text: shown,
            facts,
        };
        match self.entries.get(index) {
            None => self.paint_order_dirty = true,
            Some(old) if old.position != entry.position => self.paint_order_dirty = true,
            Some(old) if old.z.to_bits() != entry.z.to_bits() => {
                self.z_order_changed(entry.position, entry.parent);
            }
            Some(_) => {}
        }
        self.styles.push((index, style));
        flags.structure_changed |=
            self.entries.get(index).is_none_or(|old| old.thing != entry.thing || old.parent != entry.parent)
                || !self.tree.contains(node);
        flags.focus_changed |= self.entries.get(index).is_none_or(|old| {
            old.facts.shown != entry.facts.shown
                || old.facts.can_focus() != entry.facts.can_focus()
                || old.facts.autofocus != entry.facts.autofocus
                || old.facts.focused != entry.facts.focused
                || old.facts.focus_scope != entry.facts.focus_scope
                || old.facts.item_selected != entry.facts.item_selected
        });
        if let Some(current) = self.entries.get_mut(index) {
            *current = entry;
        } else {
            self.entries.push(entry);
        }
    }

    /// Removes the nodes of things this pass did not list.
    fn remove_stale(&mut self) -> bool {
        let pass = self.pass;
        let mut changed = false;
        for index in 0..self.slots.len() {
            let Some(slot) = self.slots.get_mut(index) else { continue };
            let Some(thing) = slot.thing else { continue };
            if slot.pass == pass {
                continue;
            }
            *slot = Slot::FREE;
            let node = index as NodeId;
            self.layout.request_flow_bands(node, false);
            if self.tree.contains(node) {
                // Removing a node removes its subtree; stale descendants
                // are already gone when their turn comes.
                let _ = self.tree.remove(node);
            }
            self.free.push(node);
            self.nodes.remove(&thing);
            self.parents.remove(&thing);
            self.links.remove(&thing);
            self.scroll.remove(&thing);
            self.scroll_bounces.remove(&thing);
            if let Some(measurer) = self.measurer.as_mut() {
                measurer.remove(node);
            }
            if let Some(seen) = self.seen.get_mut(index) {
                *seen = None;
            }
            if let Some(read) = self.draws.get_mut(index) {
                *read = None;
            }
            if !self.ghosts.holds(thing) {
                self.builder.release(thing);
            }
            changed = true;
        }
        if let Some(measurer) = self.measurer.as_mut() {
            let slots = &self.slots;
            measurer.retain(|node| slots.get(node as usize).is_some_and(|s| s.text && s.pass == pass));
        }
        changed
    }

    /// Inserts new things, updates changed styles and puts children in
    /// the listed order.
    fn apply(&mut self, structure_changed: bool) -> bool {
        if structure_changed {
            self.frontier.ready = false;
        }
        let mut changed = false;
        // Parents come before their children, as in the entries.
        for (index, style) in std::mem::take(&mut self.styles) {
            let Some(entry) = self.entries.get(index) else { continue };
            let parent = entry.parent;
            let parent_node = parent.and_then(|p| self.entries.get(p)).map(|p| p.node);
            let node = entry.node;
            let style = self.projected_drag_style(node, style);
            if self.tree.contains(node) && self.tree.parent(node) != parent_node {
                let moved = self.tree.reparent(node, parent_node).is_ok();
                changed |= moved;
                self.complete &= moved;
            }
            if !self.tree.contains(node) {
                let inserted = match (parent, parent_node) {
                    (None, _) => self.tree.insert_root(node, style),
                    (Some(_), Some(parent)) => self.tree.insert_child(parent, node, style),
                    (Some(_), None) => {
                        self.complete = false;
                        continue;
                    }
                };
                changed |= inserted.is_ok();
                self.complete &= inserted.is_ok();
            } else if self.tree.style(node).is_some_and(|current| *current != style) {
                // Camera inputs are projection-only. A local source size or
                // clipping change needs the solver's real successful window
                // certificate before it can use the same sparse owners.
                let camera_only = self.tree.style(node).is_some_and(|current| {
                    let mut comparable = style.clone();
                    if let (Some(next), Some(old)) = (comparable.scroll.as_mut(), current.scroll) {
                        next.offset = old.offset;
                        next.zoom = old.zoom;
                    }
                    comparable == *current
                });
                if !camera_only {
                    let local_measurement = self.tree.style(node).is_some_and(|current| {
                        let mut comparable = style.clone();
                        comparable.width = current.width;
                        comparable.height = current.height;
                        comparable.clipping = current.clipping;
                        comparable == *current
                    });
                    if local_measurement {
                        self.frontier.measurements.insert(index);
                    } else {
                        self.frontier.full_geometry = true;
                    }
                }
                if let Some(current) = self.tree.style_mut(node) {
                    *current = style;
                }
                changed = true;
            }
        }
        if changed
            && !structure_changed
            && let Some(target) = self.drag.as_ref().and_then(|drag| drag.target)
        {
            // Reactive child.order edits reuse the actual native permutation;
            // quiet reads do not reproject or invalidate the layout.
            let mut order = self.tree.children(target).to_vec();
            self.project_drag_order(target, &mut order);
            if self.tree.children(target) != order.as_slice() {
                self.complete &= self.tree.project_children(target, &order).is_ok();
            }
        }
        // Membership can change with layout input. A z-only edit leaves
        // that input unchanged and can reorder its current frontier locally.
        self.paint_frontier_dirty |= changed;
        if !structure_changed {
            if self.paint_order_dirty {
                self.prepare_paint_order();
            } else {
                self.resort_paint_order();
            }
            return changed;
        }
        self.children.clear();
        self.kids.clear();
        for (index, entry) in self.entries.iter().enumerate() {
            if let Some(parent) = entry.parent {
                self.children.push((parent, entry.node));
                self.kids.push(index);
            }
        }
        // A stable sort keeps each parent's children in listed order.
        self.children.sort_by_key(|&(parent, _)| parent);
        let entries = &self.entries;
        self.kids.sort_by_key(|&index| entries.get(index).and_then(|e| e.parent));
        self.kid_range.clear();
        self.kid_range.resize(self.entries.len(), (0, 0));
        let mut at = 0;
        while let Some(parent) = self.kids.get(at).and_then(|&i| self.entries.get(i)).and_then(|e| e.parent) {
            let len = self.kids[at..]
                .iter()
                .take_while(|&&i| self.entries.get(i).and_then(|e| e.parent) == Some(parent))
                .count();
            if let Some(range) = self.kid_range.get_mut(parent) {
                *range = (at as u32, len as u32);
            }
            at += len.max(1);
        }
        let mut start = 0;
        while let Some(&(parent, _)) = self.children.get(start) {
            let end = start + self.children[start..].iter().take_while(|&&(p, _)| p == parent).count();
            let Some(parent_node) = self.entries.get(parent).map(|e| e.node) else { break };
            let wanted = &self.children[start..end];
            let mut order: Vec<NodeId> = wanted.iter().map(|&(_, node)| node).collect();
            self.project_drag_order(parent_node, &mut order);
            if self.tree.children(parent_node) != order.as_slice() {
                changed |= if self.drag.as_ref().is_some_and(|drag| drag.target == Some(parent_node)) {
                    self.tree.project_children(parent_node, &order).is_ok()
                } else {
                    self.tree.reorder_children(parent_node, &order).is_ok()
                };
            }
            start = end;
        }
        self.prepare_paint_order();
        changed
    }

    /// Retains the native paint traversal order across draws. This reads
    /// no properties and leaves layout/child order untouched.
    fn prepare_paint_order(&mut self) {
        self.paint_frontier_dirty = true;
        self.paint_order_dirty = false;
        self.paint_resort.clear();
        self.paint_overlays_dirty = false;
        self.paint_starts.clear();
        let mut overlays = Vec::new();
        for (index, entry) in self.entries.iter().enumerate() {
            #[cfg(test)]
            PAINT_ORDER_WORK.with(|work| {
                let mut counts = work.get();
                counts[0] += 1;
                work.set(counts);
            });
            match (entry.position == PositionMode::Fixed, entry.parent) {
                (true, _) => overlays.push((entry.z, entry.thing, index)),
                (false, None) => self.paint_starts.push(index),
                (false, Some(_)) => {}
            }
        }
        overlays.sort_by(|a, b| {
            #[cfg(test)]
            PAINT_ORDER_WORK.with(|work| {
                let mut counts = work.get();
                counts[3] += 1;
                work.set(counts);
            });
            a.0.total_cmp(&b.0).then(a.1.cmp(&b.1))
        });
        self.paint_overlay_start = self.paint_starts.len();
        self.paint_starts.extend(overlays.into_iter().map(|(_, _, index)| index));
        self.paint_layered = self.input_root.is_some() && self.paint_overlay_start > 1;
        if self.paint_layered {
            self.paint_starts.sort_by(|a, b| layer_paint_order(&self.entries, *a, *b));
            self.paint_overlay_start = 0;
        }
        self.frontier.paint_mixed_z.clear();
        self.paint_children.clear();
        self.paint_ranges.clear();
        self.paint_ranges.resize(self.entries.len(), (0, 0));
        for parent in 0..self.entries.len() {
            #[cfg(test)]
            PAINT_ORDER_WORK.with(|work| {
                let mut counts = work.get();
                counts[1] += 1;
                work.set(counts);
            });
            let start = self.paint_children.len();
            let (at, len) = self.kid_range.get(parent).copied().unwrap_or((0, 0));
            let children = self.kids.get(at as usize..(at + len) as usize).unwrap_or_default();
            self.paint_children.extend(children.iter().copied().filter(|&child| {
                #[cfg(test)]
                PAINT_ORDER_WORK.with(|work| {
                    let mut counts = work.get();
                    counts[2] += 1;
                    work.set(counts);
                });
                self.entries.get(child).is_some_and(|e| e.position != PositionMode::Fixed)
            }));
            let children = &mut self.paint_children[start..];
            let entries = &self.entries;
            let z = |child: usize| entries.get(child).map_or(0.0, |e| e.z);
            // Keep exactly the native equal-z rule, including signed zero.
            let needs_sort = children.windows(2).any(|pair| {
                #[cfg(test)]
                PAINT_ORDER_WORK.with(|work| {
                    let mut counts = work.get();
                    counts[3] += 1;
                    work.set(counts);
                });
                z(pair[0]) != z(pair[1])
            });
            if needs_sort {
                self.frontier.paint_mixed_z.insert(parent);
                children.sort_by(|a, b| {
                    #[cfg(test)]
                    PAINT_ORDER_WORK.with(|work| {
                        let mut counts = work.get();
                        counts[3] += 1;
                        work.set(counts);
                    });
                    z(*a).total_cmp(&z(*b))
                });
            }
            if let Some(range) = self.paint_ranges.get_mut(parent) {
                *range = (start as u32, children.len() as u32);
            }
        }
    }

    /// A z-only edit cannot move a child between parents or into an overlay.
    /// Restore that bucket's native child order before its stable z sort:
    /// when every z is equal, including signed zero, native order is kept.
    pub(super) fn resort_paint_order(&mut self) {
        let entries = &self.entries;
        let layout = &self.layout;
        let ghosts = &self.ghosts;
        let paintable = |index: usize| {
            entries.get(index).is_some_and(|entry| {
                ghosts.contains(entry.thing)
                    || (entry.facts.shown
                        && layout.node(entry.node).is_some_and(|node| node.seen && !node.culled))
            })
        };
        if self.paint_overlays_dirty {
            self.paint_overlays_dirty = false;
            let overlays = &mut self.paint_starts[self.paint_overlay_start..];
            #[cfg(test)]
            PAINT_ORDER_WORK.with(|work| {
                let mut counts = work.get();
                counts[0] += overlays.len();
                work.set(counts);
            });
            overlays.sort_by(|a, b| {
                #[cfg(test)]
                PAINT_ORDER_WORK.with(|work| {
                    let mut counts = work.get();
                    counts[3] += 1;
                    work.set(counts);
                });
                if self.paint_layered {
                    return layer_paint_order(entries, *a, *b);
                }
                let a = &entries[*a];
                let b = &entries[*b];
                a.z.total_cmp(&b.z).then(a.thing.cmp(&b.thing))
            });
            if !self.paint_frontier_dirty {
                let overlays = &mut self.paint_frontier_starts[self.paint_frontier_overlay_start..];
                overlays.sort_by(|a, b| {
                    #[cfg(test)]
                    PAINT_ORDER_WORK.with(|work| {
                        let mut counts = work.get();
                        counts[3] += 1;
                        work.set(counts);
                    });
                    if self.paint_layered {
                        return layer_paint_order(entries, *a, *b);
                    }
                    let a = &entries[*a];
                    let b = &entries[*b];
                    a.z.total_cmp(&b.z).then(a.thing.cmp(&b.thing))
                });
            }
        }
        while let Some(parent) = self.paint_resort.pop_first() {
            #[cfg(test)]
            PAINT_ORDER_WORK.with(|work| {
                let mut counts = work.get();
                counts[1] += 1;
                work.set(counts);
            });
            let (start, count) = self.paint_ranges[parent];
            let children = &mut self.paint_children[start as usize..(start + count) as usize];
            let mut frontier = if self.paint_frontier_dirty {
                None
            } else {
                let (start, count) = self.paint_frontier_ranges.get(&parent).copied().unwrap_or_default();
                Some(&mut self.paint_frontier_children[start as usize..(start + count) as usize])
            };
            let (at, len) = self.kid_range[parent];
            let mut next = 0;
            let mut frontier_next = 0;
            for &child in &self.kids[at as usize..(at + len) as usize] {
                #[cfg(test)]
                PAINT_ORDER_WORK.with(|work| {
                    let mut counts = work.get();
                    counts[2] += 1;
                    work.set(counts);
                });
                if entries[child].position != PositionMode::Fixed {
                    children[next] = child;
                    next += 1;
                    if let Some(frontier) = frontier.as_deref_mut()
                        && paintable(child)
                    {
                        frontier[frontier_next] = child;
                        frontier_next += 1;
                    }
                }
            }
            debug_assert_eq!(next, children.len());
            debug_assert!(frontier.as_ref().is_none_or(|frontier| frontier_next == frontier.len()));
            let z = |child: usize| entries[child].z;
            // The full bucket decides signed-zero ordering: a filtered
            // bucket may contain only equal z while a hidden sibling differs.
            let needs_sort = children.windows(2).any(|pair| {
                #[cfg(test)]
                PAINT_ORDER_WORK.with(|work| {
                    let mut counts = work.get();
                    counts[3] += 1;
                    work.set(counts);
                });
                z(pair[0]) != z(pair[1])
            });
            if needs_sort {
                self.frontier.paint_mixed_z.insert(parent);
            } else {
                self.frontier.paint_mixed_z.remove(&parent);
            }
            if needs_sort {
                children.sort_by(|a, b| {
                    #[cfg(test)]
                    PAINT_ORDER_WORK.with(|work| {
                        let mut counts = work.get();
                        counts[3] += 1;
                        work.set(counts);
                    });
                    z(*a).total_cmp(&z(*b))
                });
                if let Some(frontier) = frontier {
                    frontier.sort_by(|a, b| {
                        #[cfg(test)]
                        PAINT_ORDER_WORK.with(|work| {
                            let mut counts = work.get();
                            counts[3] += 1;
                            work.set(counts);
                        });
                        z(*a).total_cmp(&z(*b))
                    });
                }
            }
        }
    }

    /// Runs layout once and writes the layout readouts. Returns whether
    /// anything a readout shows changed, and whether a virtual item's
    /// measurement asks for another pass.
    /// Returns whether geometry changed, whether a virtual item asks for
    /// another pass, and whether the scene has settled work pending.
    fn compute(&mut self, scene: &mut dyn Scene, view: &View) -> (bool, bool, bool) {
        self.frontier_topology();
        let env =
            layout::Environment { viewport: view.viewport, density: view.density, direction: view.direction };
        // Anchoring never corrects a one-way offset (S13 item 3).
        for index in self.frontier_scrollers() {
            let entry = &self.entries[index];
            #[cfg(test)]
            frontier_visit(0);
            if entry.facts.scroll.is_some_and(|s| s.sources.offset_one_way())
                || self.anchoring_skips.contains(&entry.thing)
            {
                self.layout.skip_anchoring(entry.node);
            }
        }
        // Existing lay_out marks keep every virtual ancestor without
        // changing the camera. They last one compute, so renew live holds
        // on each pass; releasing a hold permits normal culling again.
        for thing in &self.retained_layout {
            if let Some(&node) = self.nodes.get(thing) {
                self.layout.lay_out(node);
            }
        }
        let reveal = self.reveal.take();
        if let Some(Reveal { thing, range, .. }) = reveal
            && let Some(&node) = self.nodes.get(&thing)
        {
            if let Some((start, end)) = range {
                self.layout.reveal_text(node, start, end);
            } else {
                self.layout.reveal(node);
            }
        }
        let report = match self.measurer.as_mut() {
            Some(measurer) => self.layout.compute(&self.tree, &env, measurer),
            None => self.layout.compute(&self.tree, &env, &mut NoText),
        };
        if let Some(Reveal { t, .. }) = reveal {
            for &node in self.layout.revealed() {
                let thing = self.slots.get(node as usize).and_then(|s| s.thing);
                if let Some(hold) = thing.and_then(|thing| self.scroll.get_mut(&thing)) {
                    hold.fade.activity(t);
                }
            }
        }
        self.paint_frontier_dirty = true;
        self.pending = false;
        self.adopt_scroll();
        let mut update_targets = Vec::new();
        let update_targets_complete = scene.layout_update_targets(&mut |thing| update_targets.push(thing));
        let rows = self.frontier_rows(update_targets_complete, &update_targets);
        let mut changed = false;
        if self.seen.len() < self.slots.len() {
            self.seen.resize(self.slots.len(), None);
        }
        let mut updates = false;
        for &index in &rows {
            let entry = &self.entries[index];
            #[cfg(test)]
            frontier_visit(2);
            if scene.navigation_covered(entry.thing) {
                continue;
            }
            let now = self.layout.node(entry.node).filter(|n| n.seen).map(|n| Seen {
                frame: n.frame,
                content: n.content_box,
                transform: n.transform,
                scroll: n.scroll,
                culled: n.culled,
            });
            if let Some(seen) = self.seen.get_mut(entry.node as usize)
                && *seen != now
            {
                // A first layout only establishes the baseline. The
                // existing frame is parent-local; transforms and culling
                // alone are not border-box size/position updates (06 §4.10).
                if matches!((*seen, now), (Some(old), Some(new)) if old.frame != new.frame) {
                    updates |= scene.layout_updated(entry.thing);
                }
                *seen = now;
                changed = true;
            }
        }
        changed |= self.write_readouts(scene, view, &rows);
        self.report_font_failures(scene);
        let pending = changed
            && scene.layout_changed(&Geometry::new(
                &self.tree,
                &self.layout,
                &self.nodes,
                &self.parents,
                self.live,
            ));
        let visibility = self.update_visibility(scene, view, &rows);
        (changed, report.unsettled, pending || visibility || updates)
    }

    pub(super) fn report_font_failures(&self, scene: &mut dyn Scene) {
        let Some(measurer) = self.measurer.as_ref() else { return };
        let failures = measurer.take_failures();
        for (node, error) in &failures.values {
            if self.slots.get(*node as usize).and_then(|slot| slot.thing).is_some() {
                let error = super::text::shaping_failure(error.clone());
                scene.motion_error(error.code, &error.message);
            }
        }
    }

    fn update_visibility(&mut self, scene: &mut dyn Scene, view: &View, rows: &[usize]) -> bool {
        if frontier::full_reference() {
            return self.update_visibility_full(scene, view);
        }
        let window = Rect::new(0.0, 0.0, view.viewport.width, view.viewport.height);
        let intersection = |a: Rect, b: Rect| {
            let x = a.x.max(b.x);
            let y = a.y.max(b.y);
            Rect::new(
                x,
                y,
                (a.right().min(b.right()) - x).max(0.0),
                (a.bottom().min(b.bottom()) - y).max(0.0),
            )
        };
        self.visibility.resize(self.entries.len(), Visibility::default());
        self.visibility_updates += 1;
        let update = self.visibility_updates;
        for &index in rows {
            #[cfg(test)]
            frontier_visit(3);
            let entry = &self.entries[index];
            let parent = entry.parent.and_then(|p| self.visibility.get(p)).copied();
            let fixed = entry.position == PositionMode::Fixed;
            let shown =
                entry.visible && parent.is_none_or(|p| p.shown) && !scene.navigation_covered(entry.thing);
            let laid_out = self.layout.node(entry.node).is_some_and(|n| n.seen && !n.culled)
                && (fixed || parent.is_none_or(|p| p.laid_out));
            let clip = if fixed { window } else { parent.map_or(window, |p| p.clip) };
            let clipped = if shown && laid_out {
                let bounds = self.layout.bounds(
                    &self.tree,
                    entry.node,
                    layout::SpaceRef::Space(layout::Space::Viewport),
                );
                if let Ok(bounds) = bounds {
                    let at = entry.node as usize;
                    if self.viewport.len() <= at {
                        self.viewport.resize(at + 1, (0, Rect::ZERO));
                    }
                    self.viewport[at] = (update, bounds);
                }
                bounds.map_or(Rect::ZERO, |bounds| intersection(bounds, clip))
            } else {
                Rect::ZERO
            };
            if shown && laid_out && clipped.width > 0.0 && clipped.height > 0.0 {
                self.frontier.shown.insert(entry.thing);
            } else {
                self.frontier.shown.remove(&entry.thing);
            }
            let clip = if self.tree.style(entry.node).is_some_and(|s| s.clipping) { clipped } else { clip };
            self.visibility[index] = Visibility { shown, laid_out, clip };
        }
        self.next_on_screen.clear();
        for &thing in &self.frontier.shown {
            #[cfg(test)]
            frontier_visit(6);
            self.next_on_screen.push(thing);
        }
        let mut pending = false;
        let (mut old, mut new) = (0, 0);
        while old < self.on_screen.len() || new < self.next_on_screen.len() {
            match (self.on_screen.get(old), self.next_on_screen.get(new)) {
                (Some(a), Some(b)) if a == b => {
                    old += 1;
                    new += 1;
                }
                (Some(&thing), next) if next.is_none_or(|&next| thing < next) => {
                    pending |= scene.set_on_screen(thing, false);
                    old += 1;
                }
                (_, Some(&thing)) => {
                    pending |= scene.set_on_screen(thing, true);
                    new += 1;
                }
                _ => break,
            }
        }
        std::mem::swap(&mut self.on_screen, &mut self.next_on_screen);
        pending
    }

    fn update_visibility_full(&mut self, scene: &mut dyn Scene, view: &View) -> bool {
        let window = Rect::new(0.0, 0.0, view.viewport.width, view.viewport.height);
        let intersection = |a: Rect, b: Rect| {
            let x = a.x.max(b.x);
            let y = a.y.max(b.y);
            Rect::new(
                x,
                y,
                (a.right().min(b.right()) - x).max(0.0),
                (a.bottom().min(b.bottom()) - y).max(0.0),
            )
        };
        self.visibility.clear();
        self.next_on_screen.clear();
        self.visibility_updates += 1;
        let update = self.visibility_updates;
        for entry in &self.entries {
            #[cfg(test)]
            frontier_visit(3);
            let parent = entry.parent.and_then(|p| self.visibility.get(p)).copied();
            let fixed = entry.position == PositionMode::Fixed;
            let shown =
                entry.visible && parent.is_none_or(|p| p.shown) && !scene.navigation_covered(entry.thing);
            let laid_out = self.layout.node(entry.node).is_some_and(|n| n.seen && !n.culled)
                && (fixed || parent.is_none_or(|p| p.laid_out));
            let clip = if fixed { window } else { parent.map_or(window, |p| p.clip) };
            let clipped = if shown && laid_out {
                let bounds = self.layout.bounds(
                    &self.tree,
                    entry.node,
                    layout::SpaceRef::Space(layout::Space::Viewport),
                );
                if let Ok(bounds) = bounds {
                    let at = entry.node as usize;
                    if self.viewport.len() <= at {
                        self.viewport.resize(at + 1, (0, Rect::ZERO));
                    }
                    if let Some(slot) = self.viewport.get_mut(at) {
                        *slot = (update, bounds);
                    }
                }
                bounds.map_or(Rect::ZERO, |bounds| intersection(bounds, clip))
            } else {
                Rect::ZERO
            };
            if shown && laid_out && clipped.width > 0.0 && clipped.height > 0.0 {
                self.next_on_screen.push(entry.thing);
            }
            let clip = if self.tree.style(entry.node).is_some_and(|s| s.clipping) { clipped } else { clip };
            self.visibility.push(Visibility { shown, laid_out, clip });
        }
        self.next_on_screen.sort_unstable();
        let mut pending = false;
        let (mut old, mut new) = (0, 0);
        while old < self.on_screen.len() || new < self.next_on_screen.len() {
            match (self.on_screen.get(old), self.next_on_screen.get(new)) {
                (Some(a), Some(b)) if a == b => {
                    old += 1;
                    new += 1;
                }
                (Some(&thing), next) if next.is_none_or(|&next| thing < next) => {
                    pending |= scene.set_on_screen(thing, false);
                    old += 1;
                }
                (_, Some(&thing)) => {
                    pending |= scene.set_on_screen(thing, true);
                    new += 1;
                }
                _ => break,
            }
        }
        std::mem::swap(&mut self.on_screen, &mut self.next_on_screen);
        pending
    }

    /// Writes the layout readouts of the things this pass laid out where
    /// they changed: `scroll.extent`, `content.text.metrics`,
    /// `content.text.truncated`, `geometry.position.sticky.stuck`,
    /// `appearance.overflow` and `responsive.container.*`.
    fn write_readouts(&mut self, scene: &mut dyn Scene, view: &View, rows: &[usize]) -> bool {
        // PA6: a thing overflows where its content or an in-flow or
        // absolute child reaches beyond its content box.
        let overflow = if frontier::full_reference() {
            let mut overflow = vec![(false, false); self.entries.len()];
            for entry in &self.entries {
                #[cfg(test)]
                frontier_visit(4);
                let (Some(parent), true) = (entry.parent, entry.position != PositionMode::Fixed) else {
                    continue;
                };
                let Some(parent_node) = self.entries.get(parent).map(|p| p.node) else { continue };
                if !self.layout.laid_out_last(&self.tree, entry.node) {
                    continue;
                }
                let (Some(child), Some(outer)) =
                    (self.layout.node(entry.node), self.layout.node(parent_node))
                else {
                    continue;
                };
                let (x, y) = beyond(child.frame, outer.content_box);
                if let Some(flags) = overflow.get_mut(parent) {
                    flags.0 |= x;
                    flags.1 |= y;
                }
            }
            Some(overflow)
        } else {
            self.frontier_overflow(rows);
            None
        };
        let geometry = Geometry::new(&self.tree, &self.layout, &self.nodes, &self.parents, self.live);
        let mut changed = false;
        for &index in rows {
            let entry = &self.entries[index];
            #[cfg(test)]
            frontier_visit(5);
            if self.ghosts.contains(entry.thing) || scene.navigation_covered(entry.thing) {
                continue;
            }
            if !self.layout.laid_out_last(&self.tree, entry.node) {
                continue;
            }
            let Some(node) = self.layout.node(entry.node) else { continue };
            let Some(slot) = self.slots.get_mut(entry.node as usize) else { continue };
            let mut next = slot.written;
            if let Some(scroll) = node.scroll {
                next.extent = (scroll.extent.x, scroll.extent.y);
            }
            next.stuck = node.sticky_stuck;
            next.metrics = Written::DEFAULTS.metrics;
            next.truncated = false;
            next.overflow = overflow.as_ref().map_or_else(
                || self.frontier.overflow(index),
                |overflow| overflow.get(index).copied().unwrap_or_default(),
            );
            let content = node.content_box;
            if entry.text.is_some()
                && let Some(measurer) = self.measurer.as_mut()
                && let Some(paragraph) =
                    measurer.place(entry.node, TextBox::new(Some(content.width), Some(content.height)))
            {
                next.metrics = paragraph.metrics();
                next.truncated = paragraph.truncated();
                let (width, height) = paragraph.content_size();
                let text = Rect::new(content.x, content.y, width, height);
                let (x, y) = beyond(text, content);
                next.overflow = (next.overflow.0 || x, next.overflow.1 || y);
            }
            // The space the parent offers: its content box, or the viewport
            // for a layer root.
            next.container = match entry.parent.and_then(|p| self.entries.get(p)) {
                Some(parent) => self
                    .layout
                    .node(parent.node)
                    .map_or((0.0, 0.0), |p| (p.content_box.width, p.content_box.height)),
                None => (view.viewport.width, view.viewport.height),
            };
            let written = slot.written;
            slot.written = next;
            let mut set = |path: &str, value: Value| {
                changed |= scene.set_readout(&geometry, entry.thing, path, value);
            };
            if next.extent != written.extent {
                set("scroll.extent", point_value(next.extent.0, next.extent.1));
            }
            if next.metrics != written.metrics {
                let m = next.metrics;
                set(
                    "content.text.metrics",
                    record(&[
                        ("lines", number(m.lines as f64)),
                        ("width", number(m.width)),
                        ("height", number(m.height)),
                        ("baseline", number(m.baseline)),
                    ]),
                );
            }
            if next.truncated != written.truncated {
                set("content.text.truncated", Value::Boolean(next.truncated));
            }
            if next.stuck != written.stuck {
                set("geometry.position.sticky.stuck", Value::Boolean(next.stuck));
            }
            if next.overflow != written.overflow {
                let (x, y) = next.overflow;
                set("appearance.overflow", record(&[("x", Value::Boolean(x)), ("y", Value::Boolean(y))]));
            }
            if next.container.0 != written.container.0 {
                set("responsive.container.width", number(next.container.0));
            }
            if next.container.1 != written.container.1 {
                set("responsive.container.height", number(next.container.1));
            }
        }
        changed
    }

    /// The layout phase (07 §7.1): up to LAYOUT_PASSES passes, each reading
    /// the scene, laying out what changed and writing the readouts. A pass
    /// follows while geometry that values may read changed and those values
    /// changed layout input; input still dirty after the last pass stays
    /// for the next frame.
    ///
    /// `layout_task` runs the layout task (07 §7.3) after a pass whose
    /// geometry a `logic.when` test or a maintenance input read.
    pub fn layout_phase<P: Scene + ?Sized>(
        &mut self,
        scene: &mut P,
        view: &View,
        editing: Option<&Editing>,
        layout_task: &mut dyn FnMut(&mut P, &Pipeline),
    ) -> PhaseReport {
        self.layout_phase_with_completion(scene, view, editing, &mut |scene, pipeline, kind| {
            if kind == LayoutTask::Feedback {
                layout_task(scene, pipeline);
            }
        })
    }

    /// Reports settled geometry even when state changed without changing
    /// layout input. Completion writes share the remaining pass budget.
    pub(super) fn layout_phase_with_completion<P: Scene + ?Sized>(
        &mut self,
        scene: &mut P,
        view: &View,
        editing: Option<&Editing>,
        layout_task: &mut dyn FnMut(&mut P, &mut Pipeline, LayoutTask),
    ) -> PhaseReport {
        let mut report = PhaseReport::default();
        let version = scene.as_scene().version();
        let mut completion_pass = None;
        // The version says nothing about a scene that reads another runtime.
        let same = super::scene::same_scene(scene.as_scene().read_tracker().as_ref(), self.tracker.as_ref());
        // A preedit changes the engine's display without writing the authored
        // value. Reuse the version only while that display is already shaped.
        let editing_same = self.layout_editing == editing.map(|editing| editing.thing)
            && editing.is_none_or(|editing| {
                self.entry_of(editing.thing)
                    .and_then(|entry| {
                        let paragraph = self.measurer.as_ref()?.paragraph(entry.node)?;
                        let placeholder = entry.text?.placeholder;
                        Some(
                            placeholder == editing.display.is_empty()
                                && (placeholder || paragraph.text() == editing.display),
                        )
                    })
                    .unwrap_or(false)
            });
        if same
            && version.is_some()
            && version == self.version
            && !self.pending
            && editing_same
            && !self.appearance_settled(scene.as_scene())
        {
            layout_task(scene, self, LayoutTask::Completed);
            completion_pass = Some(0);
            if scene.as_scene().version() == version && !self.pending {
                self.anchoring_skips.clear();
                return report;
            }
        }
        self.phase_body(scene, view, editing, layout_task, &mut report, completion_pass);
        if !self.pending {
            self.anchoring_skips.clear();
        }
        self.version = scene.as_scene().version();
        self.layout_editing = editing.map(|editing| editing.thing);
        report
    }

    fn phase_body<P: Scene + ?Sized>(
        &mut self,
        scene: &mut P,
        view: &View,
        editing: Option<&Editing>,
        layout_task: &mut dyn FnMut(&mut P, &mut Pipeline, LayoutTask),
        report: &mut PhaseReport,
        mut completion_pass: Option<usize>,
    ) {
        loop {
            let dirty = self.read(scene.as_scene(), view, editing) || self.pending;
            if !dirty {
                if self.appearance_settled(scene.as_scene()) {
                    continue;
                }
                if completion_pass.is_some() {
                    break;
                }
                layout_task(scene, self, LayoutTask::Completed);
                completion_pass = Some(report.passes);
                continue;
            }
            if report.passes == LAYOUT_PASSES {
                // Completion starts new feedback with the remaining passes.
                // Only a full attempt can report failed convergence.
                report.overflowed = completion_pass.is_none_or(|at| report.passes - at == LAYOUT_PASSES);
                self.pending = dirty;
                break;
            }
            let (_, unsettled, pending) = self.compute(scene.as_scene(), view);
            report.passes += 1;
            if unsettled {
                self.pending = true;
            }
            // The sync step runs in the layout task (07 §7.3); what its
            // writes change is read by the next pass.
            let synced = !self.sync.is_empty();
            if pending || synced {
                layout_task(scene, self, LayoutTask::Feedback);
            }
        }
    }
}

pub(super) fn text_of(value: Value) -> Rc<str> {
    match value {
        Value::Text(text) => text,
        _ => Rc::from(""),
    }
}

pub(super) fn number(x: f64) -> Value {
    Value::number(x).unwrap_or(Value::Number(0.0))
}

pub(super) fn record(fields: &[(&str, Value)]) -> Value {
    Value::Record(Rc::new(fields.iter().map(|(k, v)| (Rc::from(*k), v.clone())).collect::<Record>()))
}

/// A `desen::Point` value.
pub(super) fn point_value(x: f64, y: f64) -> Value {
    record(&[("x", number(x)), ("y", number(y))])
}

/// A `desen::Point` from a record with numeric `x` and `y`.
pub(super) fn point_of(value: &Value) -> Option<layout::Point> {
    let Value::Record(r) = value else { return None };
    match (r.get("x"), r.get("y")) {
        (Some(Value::Number(x)), Some(Value::Number(y))) => Some(layout::Point::new(*x, *y)),
        _ => None,
    }
}

impl Pipeline {
    fn z_order_changed(&mut self, position: PositionMode, parent: Option<usize>) {
        if position == PositionMode::Fixed {
            self.paint_overlays_dirty = true;
        } else if let Some(parent) = parent {
            self.paint_resort.insert(parent);
        }
    }
    pub(super) fn ghost_can_paint(&self, node: NodeId, thing: ThingId) -> bool {
        let Some(slot) = self.slots.get(node as usize).filter(|slot| slot.thing == Some(thing)) else {
            return false;
        };
        let Some(entry) = self.entries.get(slot.index).filter(|entry| entry.thing == thing) else {
            return false;
        };
        if self.layout.node(entry.node).is_none() {
            return false;
        }
        let mut parent = if entry.position == PositionMode::Fixed { None } else { entry.parent };
        while let Some(index) = parent {
            let Some(entry) = self.entries.get(index) else { return false };
            if self.ghosts.contains(entry.thing)
                || !entry.facts.shown
                || self.layout.node(entry.node).is_none_or(|node| !node.seen || node.culled)
            {
                return false;
            }
            parent = if entry.position == PositionMode::Fixed { None } else { entry.parent };
        }
        true
    }
    pub(super) fn project_ghost_z(&mut self, node: NodeId, thing: ThingId, z: f64) {
        let Some(slot) = self.slots.get(node as usize).filter(|slot| slot.thing == Some(thing)) else {
            return;
        };
        let Some(entry) = self.entries.get_mut(slot.index).filter(|entry| entry.thing == thing) else {
            return;
        };
        if entry.z.to_bits() == z.to_bits() {
            return;
        }
        entry.z = z;
        let (position, parent) = (entry.position, entry.parent);
        self.z_order_changed(position, parent);
    }
    pub(super) fn invalidate_ghost_listing(&mut self) {
        self.paint_frontier_dirty = true;
        self.listing = None;
        self.complete = false;
        // Physical topology changed even when the source version did not.
        // The normal layout owner must consume its new listing.
        self.pending = true;
    }
}

impl Pipeline {
    #[cfg(test)]
    pub(super) fn oracle_evict_caches(&mut self) {
        self.layout.oracle_evict_caches();
        self.draws.clear();
        self.version = None;
        self.listing = None;
        self.listed_mark = None;
        self.read_view = None;
        for slot in &mut self.slots {
            slot.read = None;
            slot.touched = true;
        }
        if let Some(measurer) = self.measurer.as_mut() {
            measurer.oracle_evict();
        }
    }
    fn appearance_settled(&mut self, scene: &mut dyn Scene) -> bool {
        let geometry = self.geometry();
        scene.prepare_appearances(&geometry, &self.on_screen);
        scene.layout_settled(&geometry)
    }
}

#[cfg(test)]
impl Pipeline {
    pub(crate) fn native_paint_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        self.builder.retained_heap_bytes(count, seen)
            + self.paint.frozen_heap_bytes()
            + self.paint.vector_heap_bytes(count, seen)
            + self.paint.snapshot_heap_bytes(count, seen)
            + self.ghosts.snapshot_heap_bytes(count, seen)
    }
}

#[cfg(test)]
#[path = "pipeline/frontier_tests.rs"]
mod frontier_tests;
