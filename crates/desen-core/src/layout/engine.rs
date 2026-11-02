//! The layout engine: persistent per-node results, the per-layout solver
//! state, and the top-down arrangement (L11) with scrollers (S2–S7, S13)
//! and sticky offsets (G9).

use std::sync::Arc;

use super::geom::{Axis, Matrix, Point, Rect, Size};
use super::measure::Measure;
use super::memo::Memo;
use super::style::{Direction, PanBounds, PositionMode, Scroll, Style, Transform, finite};
use super::tree::{LayoutTree, NodeId};
use super::window::{LinearWindow, WindowKey};

#[cfg(test)]
std::thread_local! {
    static SYNC_WORK: std::cell::Cell<[usize; 2]> = const { std::cell::Cell::new([0; 2]) };
}

/// Generation and revision slots examined by layout synchronization.
#[cfg(test)]
pub(super) fn take_sync_work() -> [usize; 2] {
    SYNC_WORK.with(|work| work.replace([0; 2]))
}

/// Sizes that differ by less than this count as equal when deciding whether
/// a virtual item's measurement moved its siblings.
const MEASURE_EPSILON: f64 = 1e-9;

#[cfg(test)]
std::thread_local! {
    static GROUP_SIBLING_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[cfg(test)]
pub(super) fn take_group_sibling_visits() -> usize {
    GROUP_SIBLING_VISITS.with(|visits| visits.replace(0))
}

// Neutral owner-work probe; armed only by the focused regression. It is
// identical on BASE/GREEN and allocates nothing in unrelated tests.
#[cfg(test)]
#[derive(Debug, Default)]
struct SolverOwnerObservation {
    counts: [usize; 6],
    topology_journal_checks: usize,
    local_measurements: usize,
    anchor_child_visits: usize,
    projected_row_reads: usize,
    node_mutations: Vec<NodeId>,
}
#[cfg(test)]
std::thread_local! {
    static SOLVER_OWNER_OBSERVATION: std::cell::RefCell<Option<SolverOwnerObservation>> = const { std::cell::RefCell::new(None) };
}
#[cfg(test)]
fn begin_solver_owner_observation() {
    SOLVER_OWNER_OBSERVATION.with(|value| *value.borrow_mut() = Some(SolverOwnerObservation::default()));
}
#[cfg(test)]
fn take_solver_owner_observation() -> SolverOwnerObservation {
    SOLVER_OWNER_OBSERVATION.with(|value| value.borrow_mut().take().unwrap())
}
#[cfg(test)]
fn record_solver_owner_work(owner: usize, units: usize, node: Option<NodeId>) {
    SOLVER_OWNER_OBSERVATION.with(|value| {
        if let Some(observation) = value.borrow_mut().as_mut() {
            observation.counts[owner] += units;
            if let Some(node) = node {
                observation.node_mutations.push(node);
            }
        }
    });
}

#[cfg(test)]
fn record_topology_journal_check() {
    SOLVER_OWNER_OBSERVATION.with(|value| {
        if let Some(observation) = value.borrow_mut().as_mut() {
            observation.topology_journal_checks += 1;
        }
    });
}

#[cfg(test)]
fn record_local_solver_work(owner: usize) {
    SOLVER_OWNER_OBSERVATION.with(|value| {
        if let Some(observation) = value.borrow_mut().as_mut() {
            match owner {
                0 => observation.local_measurements += 1,
                1 => observation.anchor_child_visits += 1,
                2 => observation.projected_row_reads += 1,
                _ => unreachable!(),
            }
        }
    });
}

/// What layout needs from the environment (spec 07 §17 DEFAULT_ENVIRONMENT).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Environment {
    /// The viewport in logical px (G1).
    pub viewport: Size,
    /// Device px per logical px (the `screen` space).
    pub density: f64,
    /// `responsive.preference.direction`: the direction of screen and layer
    /// roots that do not set `layout.direction` (L2).
    pub direction: Direction,
}

impl Default for Environment {
    fn default() -> Self {
        Environment { viewport: Size::new(1280.0, 800.0), density: 1.0, direction: Direction::Ltr }
    }
}

impl Environment {
    fn sanitized(&self) -> Environment {
        let density = if self.density.is_finite() && self.density > 0.0 { self.density } else { 1.0 };
        Environment {
            viewport: Size::new(nonneg(self.viewport.width), nonneg(self.viewport.height)),
            density,
            direction: self.direction,
        }
    }
}

/// A scroller's settled state (S3, S4, S6): the `scroll.extent` readout and
/// the effective `scroll.offset` and `scroll.zoom.value`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ScrollState {
    /// The content size in world px: the flow's fit size plus padding, never
    /// smaller than the scroller's box on a scrolled axis.
    pub content_size: Size,
    pub extent: Point,
    /// The effective offset: the requested one shifted by anchoring (S13)
    /// and clamped. It is the scroller's offset from now on: the engine
    /// holds it for an uncontrolled scroller and the sync step writes it
    /// back to a two-way lvalue when it differs (S4, 07 §7.4), so the next
    /// layout requests it.
    pub offset: Point,
    pub zoom: f64,
}

/// A scroller's anchor (S13 item 1): a thing of its content and the
/// top-left of its box in the scroller's world space. Positions are layout
/// positions: transforms are visual (G12) and sticky shifts follow the
/// offset, so neither moves an anchor.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Anchor {
    id: NodeId,
    generation: u32,
    world: Point,
}

/// The settled layout of one node: the data behind its layout readouts.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct NodeLayout {
    /// The node has been laid out at least once, or placed as a culled
    /// virtual item.
    pub seen: bool,
    /// The border box in the parent's child space: the parent's local space,
    /// or the parent's world space for the in-flow content of a scroller; the
    /// viewport for roots and `fixed` things. Includes `x`/`y` offsets and
    /// sticky shifts; excludes the node's own transform.
    pub frame: Rect,
    /// The content box in the node's local space (L1).
    pub content_box: Rect,
    /// The resolved transform around the origin, in local space (G12).
    pub transform: Matrix,
    pub scroll: Option<ScrollState>,
    /// A virtual item outside its scroller's window in the latest layout
    /// (S7): placed, but its subtree not laid out.
    pub culled: bool,
    /// A virtual item's size from its latest layout (S7).
    pub measured: Option<Size>,
    /// `geometry.position.sticky.stuck`.
    pub sticky_stuck: bool,
    /// A scroller's anchor from the latest layout of its content (S13).
    anchor: Option<Anchor>,
    generation: u32,
    revision: u64,
    remeasure: bool,
    pass: u64,
}

impl NodeLayout {
    pub(super) fn last_pass(&self) -> u64 {
        self.pass
    }

    fn fresh(generation: u32) -> Self {
        NodeLayout {
            seen: false,
            frame: Rect::ZERO,
            content_box: Rect::ZERO,
            transform: Matrix::IDENTITY,
            scroll: None,
            culled: false,
            measured: None,
            sticky_stuck: false,
            anchor: None,
            generation,
            revision: 0,
            remeasure: false,
            pass: 0,
        }
    }
}

/// What one layout pass reports to the runtime.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LayoutReport {
    /// A virtual item's measurement differed from the size it was placed
    /// with (S7 step 4), or anchoring moved a virtualizing scroller's offset
    /// away from the one its window was built with (S13), so another pass
    /// is needed within LAYOUT_PASSES.
    pub unsettled: bool,
}

/// The layout engine of one engine instance. Results persist between
/// layouts, so readouts of things that were not laid out report their last
/// values (E1, schema/00 §10.7).
#[derive(Debug, Default)]
pub struct Layout {
    pub(super) nodes: Vec<NodeLayout>,
    pub(super) env: Environment,
    pass: u64,
    scratch: Scratch,
    generation_sync: Option<(Arc<()>, u64)>,
    revision_sync: Option<(Arc<()>, u64)>,
    /// Only nodes whose one-pass remeasurement flag needs clearing.
    remeasured: Vec<NodeId>,
    #[cfg(test)]
    full_sync: bool,
    /// Scrollers whose offset the next layout applies without anchoring.
    skip_anchoring: Vec<NodeId>,
    /// Things the next layout lays out even inside a culled virtual item.
    lay_out: Vec<NodeId>,
    /// The thing the next layout shows in its scrollers (06 §7.8).
    reveal: Option<NodeId>,
    reveal_range: Option<(usize, usize)>,
}

/// How a parent resolved one axis of a child before asking its size.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum AxisIn {
    /// The final value, already clamped by min and max.
    Exact(f64),
    /// Measure the fit size, bounded by the cap when one is given (L5 step 1).
    Fit(Option<f64>),
}

/// The box a child is measured and resolved against.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct ChildCtx {
    /// The available size for the child's own content (L4); `None` is
    /// unbounded.
    pub avail: [Option<f64>; 2],
    /// The containing box for `%` sizes, min and max (L15).
    pub reference: [Option<f64>; 2],
}

/// The content box a flow arranges its in-flow children in.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct FlowBox {
    /// The main and cross extents the flow distributes (`None`: unbounded,
    /// the node's size on that axis is being measured).
    pub size: [Option<f64>; 2],
    pub avail: [Option<f64>; 2],
    pub reference: [Option<f64>; 2],
    /// Scrolled axes of a scroller: `%` and `fill` resolve against its
    /// reference box there (S3), which is unbounded for unbounded pan.
    pub scrolled: [bool; 2],
    /// Where the content box starts in the space children are placed in.
    pub origin: Point,
}

impl FlowBox {
    pub fn plain(size: [Option<f64>; 2]) -> Self {
        FlowBox { size, avail: size, reference: size, scrolled: [false; 2], origin: Point::ZERO }
    }

    pub fn scroller(size: [Option<f64>; 2], scroll: Scroll) -> Self {
        let scrolled = [scroll.axis.scrolls(Axis::X), scroll.axis.scrolls(Axis::Y)];
        let open = std::array::from_fn(|axis| if scrolled[axis] { None } else { size[axis] });
        let reference = if scroll.pan_bounds == PanBounds::Unbounded { open } else { size };
        FlowBox { size: open, avail: open, reference, scrolled, origin: Point::ZERO }
    }

    pub fn at(mut self, origin: Point) -> Self {
        self.origin = origin;
        self
    }

    pub fn ctx(&self) -> ChildCtx {
        ChildCtx { avail: self.avail, reference: self.reference }
    }
}

/// A measurement cache key: the axis inputs plus only those parts of the
/// context the node itself reads (its content's available width, and the
/// reference of a `%` min or max). Children never see the context, so
/// dropping the rest keeps the number of distinct keys per node small.
/// Whole-content measurement cannot reuse a size containing estimates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub(super) struct CacheKey([u64; 6]);

impl CacheKey {
    pub fn new(w: AxisIn, h: AxisIn, ctx: &ChildCtx, style: &Style, whole: bool) -> Self {
        fn axis(v: AxisIn) -> (u64, u64) {
            match v {
                AxisIn::Exact(x) => (0, x.to_bits()),
                AxisIn::Fit(None) => (1, 0),
                AxisIn::Fit(Some(c)) => (2, c.to_bits()),
            }
        }
        fn opt(v: Option<f64>, used: bool) -> (u64, u64) {
            match v.filter(|_| used) {
                Some(x) => (1, x.to_bits()),
                None => (0, 0),
            }
        }
        let percent = |l: Option<super::style::Length>| l.is_some_and(|l| l.percent != 0.0);
        let reads_avail =
            style.content.reads_available_width() || matches!(style.flow, super::style::Flow::Wrap { .. });
        let (wt, wv) = axis(w);
        let (ht, hv) = axis(h);
        let (at, av) = opt(ctx.avail[0], reads_avail);
        let (xt, xv) = opt(ctx.reference[0], percent(style.min_width) || percent(style.max_width));
        let (yt, yv) = opt(ctx.reference[1], percent(style.min_height) || percent(style.max_height));
        CacheKey([wt | ht << 2 | at << 4 | xt << 5 | yt << 6 | (whole as u64) << 7, wv, hv, av, xv, yv])
    }
}

/// Per-node facts derived once per layout.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Info {
    transient_stamp: u64,
    source_order: u32,
    pub participates: bool,
    pub direction: Direction,
    pub flow_start: u32,
    pub flow_len: u32,
    pub out_start: u32,
    pub out_len: u32,
    /// The virtualizing scroller whose virtualization domain holds this node.
    pub virt: Option<NodeId>,
    /// An unbounded fit scroller needs its whole content to size its viewport (S3).
    pub measure_whole: bool,
    /// A virtual item measured for real in this layout (no size override).
    pub live: bool,
    pub counted: bool,
    /// The node is a virtual item or has one among its in-flow descendants,
    /// so measuring it can set a group's estimate (S7 step 2).
    pub holds_virtual: bool,
    pub auto_min: [Option<(Option<f64>, f64)>; 2],
    /// On the path from a virtualizing scroller's anchor up to it: the
    /// node's world origin in the previous layout (S13, `mark_anchor_path`).
    pub anchor_was: Option<Point>,
    /// An ancestor-or-self of a thing this layout must lay out (S7 item 7,
    /// [`Layout::lay_out`]): a virtual item so marked is never culled, and
    /// only a scroller so marked is one a reveal may move.
    pub kept: bool,
}

impl Info {
    fn reset_transient(&mut self, pass: u64) {
        if self.transient_stamp == pass {
            return;
        }
        self.transient_stamp = pass;
        self.measure_whole = false;
        self.live = false;
        self.counted = false;
        self.auto_min = [None; 2];
        self.anchor_was = None;
        self.kept = false;
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct TopologyKey {
    generation: u32,
    parent: Option<NodeId>,
    order_revision: u64,
    projected_order: bool,
    visible: bool,
    exiting: bool,
    direction: Option<Direction>,
    position: PositionMode,
    order: u64,
    scrolling: bool,
    virtualizing: bool,
    text_input: bool,
    each_group: Option<u32>,
}

/// One in-flow child while its parent's flow runs.
#[derive(Debug, Clone, Copy)]
pub(super) struct Item {
    pub id: NodeId,
    /// The inputs L5 step 1 measures the child at.
    pub main_in: AxisIn,
    pub cross_in: AxisIn,
    pub basis: f64,
    pub main: f64,
    /// The cross size at `main_in` and `cross_in`, once it is measured.
    pub basis_cross: Option<f64>,
    /// The final cross size (L5 step 4), once the line is resolved.
    pub cross: f64,
    pub grow: f64,
    pub shrink: f64,
    pub grower: bool,
    pub shrinker: bool,
    pub frozen: bool,
    pub fills_cross: bool,
    pub fit_main: bool,
}

/// A child placed by its parent's flow.
#[derive(Debug, Clone, Copy)]
pub(super) struct Placed {
    pub id: NodeId,
    pub rect: Rect,
    /// The inputs that measure the child's real size again (S7 step 4).
    pub w_in: AxisIn,
    pub h_in: AxisIn,
    pub ctx: ChildCtx,
}

#[derive(Debug, Clone, Copy)]
struct GroupAvg {
    parent: Option<NodeId>,
    group: u32,
    sum: Size,
    count: u32,
}

/// The virtualization context of an arrangement: the scroller's window in
/// world space and the world position of the node being arranged.
#[derive(Debug, Clone, Copy)]
pub(super) struct VirtCtx {
    window: Rect,
    origin: Point,
    culling: usize,
}

/// A conservative translation interval that preserves observed cull decisions.
#[derive(Debug)]
struct CullRange {
    lower: Point,
    upper: Point,
    valid: bool,
}

impl CullRange {
    fn new() -> Self {
        Self {
            lower: Point::new(f64::NEG_INFINITY, f64::NEG_INFINITY),
            upper: Point::new(f64::INFINITY, f64::INFINITY),
            valid: true,
        }
    }

    fn observe(&mut self, item: Rect, window: Rect) {
        let left = item.x - (window.x + window.width);
        let right = item.x + item.width - window.x;
        let top = item.y - (window.y + window.height);
        let bottom = item.y + item.height - window.y;
        if ![left, right, top, bottom].into_iter().all(f64::is_finite) {
            self.valid = false;
            return;
        }
        if item.intersects(&window) {
            self.lower.x = self.lower.x.max(left);
            self.lower.y = self.lower.y.max(top);
            self.upper.x = self.upper.x.min(right);
            self.upper.y = self.upper.y.min(bottom);
        } else {
            // Keep every separating axis. This may retain a pass that a
            // full union test could avoid, but never admits an unmeasured item.
            if right <= 0.0 {
                self.lower.x = self.lower.x.max(right);
            }
            if left >= 0.0 {
                self.upper.x = self.upper.x.min(left);
            }
            if bottom <= 0.0 {
                self.lower.y = self.lower.y.max(bottom);
            }
            if top >= 0.0 {
                self.upper.y = self.upper.y.min(top);
            }
        }
    }

    fn permits(&self, delta: Point) -> bool {
        self.valid
            && delta.x > self.lower.x
            && delta.x < self.upper.x
            && delta.y > self.lower.y
            && delta.y < self.upper.y
    }
}

/// The native row a real wrap/grid placement assigned to one child.
#[derive(Debug, Clone, Copy)]
struct FlowBand {
    parent: NodeId,
    parent_generation: u32,
    child_generation: u32,
    start: f64,
    end: f64,
}

#[derive(Debug, Default)]
pub(super) struct Scratch {
    pub info: Vec<Info>,
    topology_keys: Vec<Option<TopologyKey>>,
    topology_identity: std::sync::Weak<()>,
    topology_mark: u64,
    topology_direction: Direction,
    topology_virtualize: bool,
    /// Border-box sizes by node and axis inputs, for `size_node`. A node is
    /// measured under one more input for each ancestor that measures its
    /// content at a size of its own, so the deeper it is, the more inputs it
    /// sees.
    pub sizes: Memo<CacheKey, Size>,
    /// Fit widths by node and axis inputs, for `width_at`.
    pub fit_widths: Memo<CacheKey, f64>,
    /// First baselines by node and border-box size (L12), for `baseline_of`.
    pub baselines: Memo<[u64; 2], Option<f64>>,
    pub flow_list: Vec<NodeId>,
    /// Real capability queries, in native id order; no request allocates nothing.
    flow_band_parents: Vec<NodeId>,
    /// Current placed rows requested by their actual native capability owner.
    flow_bands: crate::base::hash::WordMap<NodeId, FlowBand>,
    pub out_list: Vec<NodeId>,
    pub work: Vec<Item>,
    pub placed: Vec<Placed>,
    /// Exact resolved prefixes reused only while source/context identities match.
    linear_windows: crate::base::hash::WordMap<NodeId, LinearWindow>,
    computed: Vec<NodeId>,
    /// Accepted native local measurement; true only after indexed arrangement.
    local_windows: crate::base::hash::WordMap<NodeId, bool>,
    computed_marks: Vec<u64>,
    computed_recording: bool,
    groups: Vec<GroupAvg>,
    local_group_ids: Vec<NodeId>,
    local_group_sizes: Vec<(NodeId, Size)>,
    anchor_candidates: Vec<NodeId>,
    cull_ranges: Vec<CullRange>,
    /// Parent measurements have been folded once in canonical child order.
    group_parents: crate::base::hash::WordSet<Option<NodeId>>,
    sticky: Vec<NodeId>,
    order: Vec<(f64, u32, NodeId)>,
    stack: Vec<NodeId>,
    /// The anchor search: a thing and its parent's origin in world space.
    anchor_stack: Vec<(NodeId, usize, Point)>,
    /// The reveal's path from its target up to a scroller, and the frames
    /// of the sticky things on it before their shift.
    reveal_path: Vec<NodeId>,
    reveal_frames: Vec<(NodeId, Rect)>,
    /// The scrollers the reveal of the latest layout moved.
    revealed: Vec<NodeId>,
    /// The reference this layout solves as, in tests that compare the
    /// solver with one.
    #[cfg(test)]
    pub reference: Option<Reference>,
}

impl Scratch {
    fn note_computed(&mut self, id: NodeId, pass: u64) {
        if !self.computed_recording {
            return;
        }
        let Some(mark) = self.computed_marks.get_mut(id as usize) else { return };
        if *mark != pass {
            *mark = pass;
            self.computed.push(id);
        }
    }
}

// A direct culled row's main-axis frame is an exact retained prefix value.
// Returning an owned Copy readout allows on-demand projection without
// mutating a shared row or eagerly rewriting unrelated offscreen slots.
fn projected_node(nodes: &[NodeLayout], scratch: &Scratch, id: NodeId) -> Option<NodeLayout> {
    let mut node = *nodes.get(id as usize)?;
    if node.culled
        && let Some(scroller) = scratch.info.get(id as usize).and_then(|info| info.virt)
        && let Some(cache) = scratch.linear_windows.get(&scroller)
        && cache.ready()
        && nodes.get(scroller as usize).is_some_and(|owner| owner.generation == cache.key.generation)
        && let Some(index) = cache.index(id)
    {
        #[cfg(test)]
        record_local_solver_work(2);
        node.frame = cache.item(index).rect;
    }
    Some(node)
}

/// A straightforward way of solving that the tests compare the solver with:
/// it gives the same layout, only with more work.
#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Reference {
    /// Every in-flow child is measured whole at its inputs as soon as its
    /// flow starts (L5 step 1), whatever the flow reads of it.
    Eager,
    /// Eager, and every input is solved again whenever it is asked for.
    Plain,
}

/// The per-layout solver: borrows the tree, the measurer and the results.
/// Sizing and arrangement recurse once per tree level, which the tree
/// bounds at [`MAX_DEPTH`](super::MAX_DEPTH).
pub(super) struct Solver<'a> {
    pub fallback: &'a Style,
    pub tree: &'a LayoutTree,
    pub measure: &'a mut dyn Measure,
    pub nodes: &'a mut Vec<NodeLayout>,
    pub s: &'a mut Scratch,
    pub env: Environment,
    pub pass: u64,
    pub virtualize: bool,
    /// A real fit measurement must not contain estimates from its domain.
    pub whole_domain: Option<NodeId>,
    pub unsettled: bool,
    /// Sorted scrollers whose offset is not corrected by anchoring.
    pub skip_anchoring: &'a [NodeId],
    /// Things laid out even inside a culled virtual item.
    pub lay_out: &'a [NodeId],
    /// The thing shown in its scrollers.
    pub reveal: Option<NodeId>,
    pub reveal_range: Option<(usize, usize)>,
}

impl Layout {
    #[cfg(test)]
    pub(crate) fn oracle_evict_caches(&mut self) {
        self.scratch.reference = Some(Reference::Plain);
        self.scratch.sizes = Default::default();
        self.scratch.fit_widths = Default::default();
        self.scratch.baselines = Default::default();
    }

    /// The same native reference solver, reused by message-trace tests.
    #[cfg(test)]
    pub(crate) fn oracle_reference(uncached: bool) -> Self {
        Self::reference(if uncached { Reference::Plain } else { Reference::Eager })
    }

    #[cfg(test)]
    pub(crate) fn take_synchronization_work() -> [usize; 2] {
        take_sync_work()
    }

    #[cfg(test)]
    pub(crate) fn take_group_average_visits() -> usize {
        take_group_sibling_visits()
    }

    #[cfg(test)]
    pub(crate) fn memo_materialization(&self) -> [usize; 3] {
        [
            self.scratch.sizes.materialized_slots(),
            self.scratch.fit_widths.materialized_slots(),
            self.scratch.baselines.materialized_slots(),
        ]
    }

    /// Retained heap capacities, excluding inline/stack headers and
    /// allocator overhead. Memo hash storage uses native lower/upper bounds.
    #[cfg(test)]
    pub(crate) fn retained_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        let Layout {
            nodes,
            env: _,
            pass: _,
            scratch,
            full_sync: _,
            generation_sync,
            revision_sync,
            remeasured,
            skip_anchoring,
            lay_out,
            reveal: _,
            reveal_range: _,
        } = self;
        let tracking = [generation_sync, revision_sync]
            .into_iter()
            .flatten()
            .map(|(owner, _)| {
                count
                    .shared(
                        std::sync::Arc::as_ptr(owner) as usize,
                        std::sync::Arc::strong_count(owner),
                        2 * std::mem::size_of::<usize>(),
                        seen,
                    )
                    .unwrap_or(0)
            })
            .sum::<usize>();
        nodes.capacity() * std::mem::size_of::<NodeLayout>()
            + scratch.retained_heap_bytes(count)
            + (skip_anchoring.capacity() + lay_out.capacity()) * std::mem::size_of::<NodeId>()
            + remeasured.capacity() * std::mem::size_of::<NodeId>()
            + tracking
    }

    /// Only the settled values used by geometry readouts, without layout
    /// work queues or measurement scratch.
    pub(crate) fn readout_snapshot(&self) -> Self {
        let mut nodes = self.nodes.clone();
        for (&scroller, cache) in &self.scratch.linear_windows {
            if !cache.ready()
                || nodes.get(scroller as usize).is_none_or(|owner| owner.generation != cache.key.generation)
            {
                continue;
            }
            cache.visit_items(|item| {
                if self.scratch.info.get(item.id as usize).is_some_and(|info| info.virt == Some(scroller))
                    && let Some(node) = nodes.get_mut(item.id as usize).filter(|node| node.culled)
                {
                    node.frame = item.rect;
                }
            });
        }
        Self { nodes, env: self.env, pass: self.pass, ..Self::default() }
    }
    pub fn new() -> Self {
        Layout::default()
    }

    /// A layout that solves as `reference` does.
    #[cfg(test)]
    pub(super) fn reference(reference: Reference) -> Self {
        let mut layout = Layout::default();
        let scratch = &mut layout.scratch;
        scratch.reference = Some(reference);
        let plain = reference == Reference::Plain;
        scratch.sizes.bypass = plain;
        scratch.fit_widths.bypass = plain;
        scratch.baselines.bypass = plain;
        layout
    }

    /// Lays out every root of `tree` in the viewport (one pass of spec 07
    /// §7.1 step 1): the in-flow tree, then absolute and fixed things, then
    /// scroll offsets with anchoring (S13) and a reveal (06 §7.8), and
    /// sticky shifts (L11).
    pub fn compute(
        &mut self,
        tree: &LayoutTree,
        env: &Environment,
        measure: &mut dyn Measure,
    ) -> LayoutReport {
        self.env = env.sanitized();
        self.pass = self.pass.wrapping_add(1);
        self.scratch.computed.clear();
        self.scratch.local_windows.clear();
        let touched_capacity = self.nodes.len().max(tree.capacity());
        if self.scratch.computed_marks.len() < touched_capacity {
            self.scratch.computed_marks.resize(touched_capacity, 0);
        }
        if self.pass == 0 {
            self.scratch.computed_marks.fill(u64::MAX);
        }
        self.scratch.computed_recording = true;
        self.sync_generations(tree);
        self.sync_revisions(tree);
        self.skip_anchoring.sort_unstable();
        self.skip_anchoring.dedup();
        self.scratch.revealed.clear();
        self.scratch.flow_bands.clear();
        let mut report = LayoutReport::default();
        let fallback = Style::DEFAULT;
        let mut solver = Solver {
            fallback: &fallback,
            tree,
            measure,
            nodes: &mut self.nodes,
            s: &mut self.scratch,
            env: self.env,
            pass: self.pass,
            virtualize: true,
            whole_domain: None,
            unsettled: false,
            skip_anchoring: &self.skip_anchoring,
            lay_out: &self.lay_out,
            reveal: self.reveal,
            reveal_range: self.reveal_range,
        };
        solver.prepare();
        for &root in tree.roots() {
            if solver.info(root).participates {
                solver.arrange_root(root);
            }
        }
        solver.apply_sticky();
        report.unsettled = solver.unsettled;
        #[cfg(test)]
        record_solver_owner_work(
            5,
            self.scratch.sizes.active_owner_count()
                + self.scratch.fit_widths.active_owner_count()
                + self.scratch.baselines.active_owner_count(),
            None,
        );
        self.scratch.sizes.finish();
        self.scratch.fit_widths.finish();
        self.scratch.baselines.finish();
        self.scratch
            .linear_windows
            .retain(|&id, cache| cache.ready() && tree.generation(id) == Some(cache.key.generation));
        self.skip_anchoring.clear();
        self.lay_out.clear();
        self.reveal = None;
        self.reveal_range = None;
        if self.scratch.flow_bands.is_empty() {
            self.scratch.flow_bands = Default::default();
        }
        self.scratch.computed_recording = false;
        report
    }

    /// Makes the next [`Layout::compute`] apply scroller `id`'s requested
    /// offset as given (S13 item 3): its anchor's displacement does not
    /// shift it and a reveal does not move it. The scroller's
    /// `scroll.offset` is one-way, which needs this before every layout,
    /// or that layout applies a `scroll` action to it. The layout still
    /// records the scroller's anchor.
    pub fn skip_anchoring(&mut self, id: NodeId) {
        self.skip_anchoring.push(id);
    }

    /// Makes the next [`Layout::compute`] show `id` (06 §7.8), against the
    /// positions of that same layout: `id` is laid out first, even inside
    /// a culled virtual item ([`Layout::lay_out`]). Each scroller whose
    /// offset moves it, innermost first, is anchored as usual (S13), then
    /// scrolls the least amount that shows `id`'s bounds whole in its
    /// viewport, or aligns `id`'s start edge when it is larger. Nothing
    /// corrects that offset again in this layout (S13 item 3); the next
    /// layout anchors it as usual, which absorbs what the measurements of
    /// the items entering the window move.
    pub fn reveal(&mut self, id: NodeId) {
        self.lay_out(id);
        self.reveal = Some(id);
        self.reveal_range = None;
    }

    /// Shows a text range using its geometry in the layout that applies the reveal.
    pub fn reveal_text(&mut self, id: NodeId, start: usize, end: usize) {
        self.reveal(id);
        self.reveal_range = Some((start, end));
    }

    /// The scrollers the reveal of the last [`Layout::compute`] moved.
    pub fn revealed(&self) -> &[NodeId] {
        &self.scratch.revealed
    }

    /// Makes the next [`Layout::compute`] lay `id` out where it is placed,
    /// even when it is, or is inside, a virtual item outside its scroller's
    /// window: focus moved to it or a `scroll` targets it, and the reveal
    /// or the scroll is computed from its laid-out box (S7 item 7). Every
    /// virtual item around it is measured and laid out; the estimate the
    /// measurement corrects moves what follows it, which anchoring and the
    /// remaining passes absorb.
    pub fn lay_out(&mut self, id: NodeId) {
        self.lay_out.push(id);
    }

    /// The `geometry.size.intrinsic` readout: the natural size with no
    /// constraint, for the tree as it is now.
    pub fn intrinsic_size(&mut self, tree: &LayoutTree, id: NodeId, measure: &mut dyn Measure) -> Size {
        if !tree.contains(id) {
            return Size::ZERO;
        }
        self.sync_generations(tree);
        let fallback = Style::DEFAULT;
        let mut solver = Solver {
            fallback: &fallback,
            tree,
            measure,
            nodes: &mut self.nodes,
            s: &mut self.scratch,
            env: self.env,
            pass: self.pass,
            virtualize: false,
            whole_domain: None,
            unsettled: false,
            skip_anchoring: &[],
            lay_out: &[],
            reveal: None,
            reveal_range: None,
        };
        solver.prepare();
        let size = if solver.info(id).participates {
            let unbounded = ChildCtx { avail: [None; 2], reference: [None; 2] };
            solver.size_node(id, AxisIn::Fit(None), AxisIn::Fit(None), unbounded)
        } else {
            Size::ZERO
        };
        #[cfg(test)]
        record_solver_owner_work(
            5,
            self.scratch.sizes.active_owner_count()
                + self.scratch.fit_widths.active_owner_count()
                + self.scratch.baselines.active_owner_count(),
            None,
        );
        self.scratch.sizes.finish();
        self.scratch.fit_widths.finish();
        self.scratch.baselines.finish();
        size
    }

    /// The settled layout of `id`, or `None` when the id is not in the tree
    /// that was laid out last.
    pub fn node(&self, id: NodeId) -> Option<NodeLayout> {
        projected_node(&self.nodes, &self.scratch, id)
    }

    /// Actual native rows touched by the latest compute, including
    /// active-to-culled transitions. Repeated reads do not consume it.
    /// No unchanged node scan is used to construct this frontier.
    pub fn computed_nodes(&self) -> &[NodeId] {
        &self.scratch.computed
    }

    /// A real local extent update followed by its indexed arrangement in
    /// this compute. No estimate, full-flow rebuild or previous-pass cache
    /// alone issues this internal certificate.
    pub(crate) fn locally_measured_window(&self, id: NodeId) -> bool {
        self.scratch.local_windows.get(&id) == Some(&true)
    }

    /// In-flow children in the current native preparation's layout order.
    /// This borrows the solver's one existing child list; no topology is copied.
    pub fn flow_children(&self, parent: NodeId) -> &[NodeId] {
        let Some(info) = self.scratch.info.get(parent as usize) else { return &[] };
        let start = info.flow_start as usize;
        let end = start + info.flow_len as usize;
        self.scratch.flow_list.get(start..end).unwrap_or(&[])
    }

    /// Retains native row metadata for a capability that actually reads it.
    /// Call before settled layout; removing its last owner retires both buffers.
    pub(crate) fn request_flow_bands(&mut self, parent: NodeId, requested: bool) -> bool {
        let changed = match (requested, self.scratch.flow_band_parents.binary_search(&parent)) {
            (true, Err(at)) => {
                self.scratch.flow_band_parents.insert(at, parent);
                true
            }
            (false, Ok(at)) => {
                self.scratch.flow_band_parents.remove(at);
                true
            }
            _ => false,
        };
        if changed && self.scratch.flow_band_parents.is_empty() {
            self.scratch.flow_band_parents = Vec::new();
            self.scratch.flow_bands = Default::default();
        }
        changed
    }

    /// The actual wrap/grid starting-row band in the parent's child space.
    /// It excludes child visual offsets, baseline alignment and grid spans.
    /// Linear/free/overlay placements have no row-band metadata.
    pub fn flow_band(&self, parent: NodeId, child: NodeId) -> Option<(f64, f64)> {
        self.scratch.flow_band_parents.binary_search(&parent).ok()?;
        let band = self.scratch.flow_bands.get(&child)?;
        let parent_node = self.nodes.get(parent as usize)?;
        let child_node = self.nodes.get(child as usize)?;
        (band.parent == parent
            && band.parent_generation == parent_node.generation
            && band.child_generation == child_node.generation)
            .then_some((band.start, band.end))
    }

    pub fn environment(&self) -> &Environment {
        &self.env
    }

    pub(super) fn last_pass(&self) -> u64 {
        self.pass
    }

    /// Resets changed slot generations. Another tree/clone uses the
    /// complete scan, preserving the existing per-generation semantics.
    fn sync_generations(&mut self, tree: &LayoutTree) {
        let capacity = tree.capacity();
        if self.nodes.len() < capacity {
            self.nodes.resize_with(capacity, || NodeLayout::fresh(0));
        }
        let same =
            self.generation_sync.as_ref().is_some_and(|(owner, _)| Arc::ptr_eq(owner, tree.identity()));
        let full = !same;
        if !same {
            self.scratch.linear_windows.clear();
        }
        #[cfg(test)]
        let full = full || self.full_sync;
        let mark = self.generation_sync.as_ref().map_or(0, |(_, mark)| *mark);
        let count = self.nodes.len();
        let nodes = &mut self.nodes;
        let scratch = &mut self.scratch;
        let pass = self.pass;
        let mut sync = |id: NodeId| {
            #[cfg(test)]
            SYNC_WORK.with(|work| {
                let mut n = work.get();
                n[0] += 1;
                work.set(n);
            });
            let Some(node) = nodes.get_mut(id as usize) else { return };
            let generation = tree.generation(id).unwrap_or(0);
            if node.generation != generation {
                *node = NodeLayout::fresh(generation);
                scratch.note_computed(id, pass);
            }
        };
        if full {
            for id in 0..count as NodeId {
                sync(id);
            }
        } else {
            tree.changed_after(mark, &mut sync);
        }
        self.generation_sync = Some((tree.identity().clone(), tree.change_mark()));
    }

    fn sync_revisions(&mut self, tree: &LayoutTree) {
        for id in self.remeasured.drain(..) {
            if let Some(node) = self.nodes.get_mut(id as usize) {
                node.remeasure = false;
                self.scratch.note_computed(id, self.pass);
            }
        }
        let same = self.revision_sync.as_ref().is_some_and(|(owner, _)| Arc::ptr_eq(owner, tree.identity()));
        let full = !same;
        #[cfg(test)]
        let full = full || self.full_sync;
        let mark = self.revision_sync.as_ref().map_or(0, |(_, mark)| *mark);
        let count = self.nodes.len();
        let nodes = &mut self.nodes;
        let remeasured = &mut self.remeasured;
        let scratch = &mut self.scratch;
        let pass = self.pass;
        let mut sync = |id: NodeId| {
            #[cfg(test)]
            SYNC_WORK.with(|work| {
                let mut n = work.get();
                n[1] += 1;
                work.set(n);
            });
            let Some(node) = nodes.get_mut(id as usize) else { return };
            let revision = tree.revision(id);
            node.remeasure = node.revision != 0 && node.revision != revision;
            if node.remeasure {
                node.measured = None;
                remeasured.push(id);
            }
            node.revision = revision;
            scratch.note_computed(id, pass);
        };
        if full {
            for id in 0..count as NodeId {
                sync(id);
            }
        } else {
            tree.changed_after(mark, &mut sync);
        }
        self.revision_sync = Some((tree.identity().clone(), tree.change_mark()));
    }

    pub(super) fn state(&self, tree: &LayoutTree, id: NodeId) -> Option<NodeLayout> {
        let node = self.node(id)?;
        (tree.generation(id) == Some(node.generation)).then_some(node)
    }
}

/// The new offset after a zoom change that keeps the world point under the
/// viewport point `p` in place (S6): `w − p ÷ new_zoom`, where
/// `w = offset + p ÷ old_zoom`. The runtime passes the pointer or pinch
/// centre for gestures, and the viewport centre for every other change.
pub fn zoom_about(offset: Point, old_zoom: f64, new_zoom: f64, p: Point) -> Point {
    if !(old_zoom > 0.0 && new_zoom > 0.0) {
        return offset;
    }
    let w = Point::new(offset.x + p.x / old_zoom, offset.y + p.y / old_zoom);
    Point::new(w.x - p.x / new_zoom, w.y - p.y / new_zoom)
}

/// The effective zoom bounds and value (S6, `scroll.zoom.*` ranges).
pub fn clamp_zoom(scroll: &Scroll) -> f64 {
    let min = if scroll.zoom_min.is_finite() && scroll.zoom_min > 0.0 { scroll.zoom_min } else { 1.0 };
    let max = if scroll.zoom_max.is_finite() && scroll.zoom_max > 0.0 { scroll.zoom_max } else { 1.0 };
    let max = max.max(min);
    let value = if scroll.zoom.is_finite() && scroll.zoom > 0.0 { scroll.zoom } else { 1.0 };
    value.clamp(min, max)
}

pub(super) fn nonneg(v: f64) -> f64 {
    if v > 0.0 { v } else { 0.0 }
}

/// Physical padding.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Pads {
    pub left: f64,
    pub right: f64,
    pub top: f64,
    pub bottom: f64,
}

impl Pads {
    pub fn along(&self, axis: Axis) -> f64 {
        match axis {
            Axis::X => self.left + self.right,
            Axis::Y => self.top + self.bottom,
        }
    }
}

pub(crate) fn physical_pads(style: &Style, direction: Direction) -> Pads {
    let p = &style.padding;
    let (start, end) = (nonneg(finite(p.start)), nonneg(finite(p.end)));
    let (left, right) = match direction {
        Direction::Ltr => (start, end),
        Direction::Rtl => (end, start),
    };
    Pads { left, right, top: nonneg(finite(p.top)), bottom: nonneg(finite(p.bottom)) }
}

/// The content box inside a border box of `size` (L1): never negative;
/// when the paddings exceed a size it is 0 at the start padding's edge,
/// which is the right one in `rtl`.
pub(super) fn content_box(size: Size, pads: Pads, direction: Direction) -> Rect {
    let width = size.width - pads.left - pads.right;
    let x = match direction {
        Direction::Rtl if width < 0.0 => size.width - pads.right,
        _ => pads.left,
    };
    Rect::new(x, pads.top, nonneg(width), nonneg(size.height - pads.top - pads.bottom))
}

pub(crate) fn resolve_transform(transform: Option<&Transform>, size: Size) -> Matrix {
    let Some(t) = transform else { return Matrix::IDENTITY };
    let ox = t.origin[0].resolve_or_px(Some(size.width));
    let oy = t.origin[1].resolve_or_px(Some(size.height));
    let tx = t.translate[0].resolve_or_px(Some(size.width));
    let ty = t.translate[1].resolve_or_px(Some(size.height));
    Matrix::translate(ox + tx, oy + ty).then_apply(&t.matrix).then_apply(&Matrix::translate(-ox, -oy))
}

impl<'a> Solver<'a> {
    pub fn style(&self, id: NodeId) -> &'a Style {
        self.tree.style(id).unwrap_or(self.fallback)
    }

    pub fn info(&self, id: NodeId) -> Info {
        let mut info = self.s.info.get(id as usize).copied().unwrap_or_default();
        info.reset_transient(self.pass);
        info
    }

    pub fn info_mut(&mut self, id: NodeId) -> Option<&mut Info> {
        let info = self.s.info.get_mut(id as usize)?;
        info.reset_transient(self.pass);
        Some(info)
    }

    pub(super) fn record_flow_band(&mut self, parent: NodeId, child: NodeId, start: f64, end: f64) {
        if self.s.flow_band_parents.binary_search(&parent).is_err() {
            return;
        }
        let (Some(parent_generation), Some(child_generation)) =
            (self.tree.generation(parent), self.tree.generation(child))
        else {
            return;
        };
        self.s.flow_bands.insert(child, FlowBand { parent, parent_generation, child_generation, start, end });
    }

    pub fn node_mut(&mut self, id: NodeId) -> Option<&mut NodeLayout> {
        #[cfg(test)]
        if self.nodes.get(id as usize).is_some() {
            record_solver_owner_work(4, 1, Some(id));
        }
        if self.nodes.get(id as usize).is_some() {
            self.s.note_computed(id, self.pass);
        }
        self.nodes.get_mut(id as usize)
    }

    fn node(&self, id: NodeId) -> Option<NodeLayout> {
        projected_node(self.nodes, self.s, id)
    }

    pub fn dir(&self, id: NodeId) -> Direction {
        self.info(id).direction
    }

    pub fn pads(&self, id: NodeId) -> Pads {
        physical_pads(self.style(id), self.dir(id))
    }

    pub fn flow_child(&self, index: usize) -> NodeId {
        #[cfg(test)]
        record_solver_owner_work(2, 1, None);
        self.s.flow_list.get(index).copied().unwrap_or(0)
    }

    fn topology_key(&self, id: NodeId) -> Option<TopologyKey> {
        let generation = self.tree.generation(id)?;
        let style = self.style(id);
        Some(TopologyKey {
            generation,
            parent: self.tree.parent(id),
            order_revision: self.tree.order_revision(id),
            projected_order: self.tree.projected_order(id),
            visible: style.visible,
            exiting: style.exiting,
            direction: style.direction,
            position: style.position,
            order: finite(style.order).to_bits(),
            scrolling: style.scroll.is_some(),
            virtualizing: style.scroll.is_some_and(|scroll| scroll.virtualization),
            text_input: style.text_input,
            each_group: style.each_group,
        })
    }

    fn reuse_preparation(&mut self) -> bool {
        #[cfg(test)]
        if self.s.reference.is_some() {
            return false;
        }
        let identity = std::sync::Arc::downgrade(self.tree.identity());
        if self.pass == 0
            || !self.s.topology_identity.ptr_eq(&identity)
            || self.s.topology_keys.len() != self.tree.capacity()
            || self.s.topology_direction != self.env.direction
            || self.s.topology_virtualize != self.virtualize
        {
            return false;
        }
        let mut same = true;
        self.tree.changed_after(self.s.topology_mark, |id| {
            #[cfg(test)]
            record_topology_journal_check();
            if self.s.topology_keys.get(id as usize).copied().flatten() != self.topology_key(id) {
                same = false;
            }
        });
        if same {
            self.s.topology_mark = self.tree.change_mark();
        }
        same
    }

    fn reset_solve_buffers(&mut self, capacity: usize) {
        self.s.sizes.reset(capacity);
        self.s.fit_widths.reset(capacity);
        self.s.baselines.reset(capacity);
        self.s.groups.clear();
        self.s.cull_ranges.clear();
        self.s.group_parents.clear();
        self.s.sticky.clear();
        self.s.work.clear();
        self.s.placed.clear();
    }

    fn mark_kept_paths(&mut self) {
        for &id in self.lay_out {
            let mut at = self.tree.contains(id).then_some(id);
            while let Some(node) = at {
                if let Some(info) = self.info_mut(node) {
                    info.kept = true;
                }
                at = self.tree.parent(node);
            }
        }
    }

    /// Derives participation, effective direction, layout-ordered in-flow
    /// children, out-of-flow children and virtualization domains, top-down
    /// without recursion, then which nodes hold virtual items.
    fn prepare(&mut self) {
        let capacity = self.tree.capacity();
        if self.reuse_preparation() {
            self.reset_solve_buffers(capacity);
            if self.virtualize {
                self.mark_kept_paths();
            }
            return;
        }
        #[cfg(test)]
        record_solver_owner_work(0, capacity, None);
        self.s.info.clear();
        self.s.info.resize(capacity, Info::default());
        self.reset_solve_buffers(capacity);
        self.s.flow_list.clear();
        self.s.out_list.clear();
        let mut stack = std::mem::take(&mut self.s.stack);
        stack.clear();
        for &root in self.tree.roots().iter().rev() {
            let style = self.style(root);
            let direction = style.direction.unwrap_or(self.env.direction);
            if let Some(info) = self.info_mut(root) {
                info.participates = style.visible || style.exiting;
                info.direction = direction;
            }
            if style.visible || style.exiting {
                stack.push(root);
            }
        }
        let mut order = std::mem::take(&mut self.s.order);
        while let Some(id) = stack.pop() {
            #[cfg(test)]
            record_solver_owner_work(1, 1, None);
            let info = self.info(id);
            let style = self.style(id);
            let virtualizing = style.scroll.is_some_and(|s| s.virtualization);
            let continues_domain = info.virt.is_some()
                && style.position.in_flow()
                && style.scroll.is_none()
                && !style.text_input;
            order.clear();
            let out_start = self.s.out_list.len() as u32;
            for (index, &child) in self.tree.children(id).iter().enumerate() {
                #[cfg(test)]
                record_solver_owner_work(1, 1, None);
                let cs = self.style(child);
                if !(cs.visible || cs.exiting) {
                    continue;
                }
                let virt = if !cs.position.in_flow() {
                    None
                } else if virtualizing {
                    Some(id)
                } else if continues_domain {
                    info.virt
                } else {
                    None
                };
                let direction = cs.direction.unwrap_or(info.direction);
                if let Some(ci) = self.info_mut(child) {
                    ci.source_order = index as u32;
                    ci.participates = true;
                    ci.direction = direction;
                    ci.virt = virt;
                }
                if cs.position.in_flow() {
                    order.push((finite(cs.order), index as u32, child));
                } else {
                    self.s.out_list.push(child);
                }
            }
            if !self.tree.projected_order(id) && order.iter().any(|(o, _, _)| *o != 0.0) {
                order.sort_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)));
            }
            let flow_start = self.s.flow_list.len() as u32;
            self.s.flow_list.extend(order.iter().map(|(_, _, c)| *c));
            let out_len = self.s.out_list.len() as u32 - out_start;
            if let Some(info) = self.info_mut(id) {
                info.flow_start = flow_start;
                info.flow_len = order.len() as u32;
                info.out_start = out_start;
                info.out_len = out_len;
            }
            let pushed_from = stack.len();
            for &child in self.tree.children(id) {
                if self.info(child).participates {
                    stack.push(child);
                }
            }
            stack[pushed_from..].reverse();
        }
        self.s.order = order;
        self.s.stack = stack;
        if self.virtualize {
            self.mark_kept_paths();
            // `flow_list` lists a node's in-flow children after the node, so
            // walking it backwards reaches every child before its parent.
            for index in (0..self.s.flow_list.len()).rev() {
                let child = self.flow_child(index);
                if !self.is_virtual_item(child) && !self.info(child).holds_virtual {
                    continue;
                }
                let parent = self.tree.parent(child);
                for id in std::iter::once(child).chain(parent) {
                    if let Some(info) = self.info_mut(id) {
                        info.holds_virtual = true;
                    }
                }
            }
        }
        let mut keys = std::mem::take(&mut self.s.topology_keys);
        keys.clear();
        keys.extend((0..capacity as NodeId).map(|id| self.topology_key(id)));
        self.s.topology_keys = keys;
        self.s.topology_identity = std::sync::Arc::downgrade(self.tree.identity());
        self.s.topology_mark = self.tree.change_mark();
        self.s.topology_direction = self.env.direction;
        self.s.topology_virtualize = self.virtualize;
    }

    // --- Virtualization (S7) ---------------------------------------------

    pub fn is_virtual_item(&self, id: NodeId) -> bool {
        self.virtualize && self.info(id).virt.is_some() && self.style(id).each_group.is_some()
    }

    pub fn measures_whole(&self, id: NodeId) -> bool {
        let info = self.info(id);
        info.measure_whole
            || info.virt.is_some_and(|scroller| {
                self.whole_domain == Some(scroller) || self.info(scroller).measure_whole
            })
    }

    /// Whether a flow measures `id` whole as soon as it starts (L5 step 1),
    /// whatever it reads of it: measuring a node that holds a virtual item
    /// can set a group's estimate (S7 step 2), which must not depend on what
    /// the flow reads. A reference measures every node so.
    pub fn measures_eagerly(&self, id: NodeId) -> bool {
        #[cfg(test)]
        if self.s.reference.is_some() {
            return true;
        }
        self.info(id).holds_virtual
    }

    /// The size a virtual item is placed with instead of being measured:
    /// its measured size, else the average of its measured siblings of the
    /// same `each` (S7 step 2). `None` makes the item measure for real.
    pub fn virtual_override(&mut self, id: NodeId) -> Option<Size> {
        if !self.is_virtual_item(id) || self.info(id).live {
            return None;
        }
        if self.measures_whole(id) || self.nodes.get(id as usize).is_some_and(|n| n.remeasure) {
            if let Some(info) = self.info_mut(id) {
                info.live = true;
            }
            return None;
        }
        if let Some(measured) = self.nodes.get(id as usize).and_then(|n| n.measured) {
            return Some(measured);
        }
        if let Some(average) = self.group_average(id) {
            return Some(average);
        }
        if let Some(info) = self.info_mut(id) {
            info.live = true;
        }
        None
    }

    fn group_key(&self, id: NodeId) -> Option<(Option<NodeId>, u32)> {
        Some((self.tree.parent(id), self.style(id).each_group?))
    }

    fn group_index(&mut self, parent: Option<NodeId>, group: u32) -> usize {
        #[cfg(test)]
        if self.s.reference == Some(Reference::Plain) {
            return self.group_index_reference(parent, group);
        }
        if self.s.group_parents.insert(parent) {
            let mut averages = std::collections::BTreeMap::<u32, GroupAvg>::new();
            if let Some(p) = parent {
                for &sibling in self.tree.children(p) {
                    #[cfg(test)]
                    GROUP_SIBLING_VISITS.with(|visits| visits.set(visits.get() + 1));
                    let (Some(group), Some(measured)) = (
                        self.style(sibling).each_group,
                        self.nodes.get(sibling as usize).and_then(|node| node.measured),
                    ) else {
                        continue;
                    };
                    let average = averages.entry(group).or_insert(GroupAvg {
                        parent,
                        group,
                        sum: Size::ZERO,
                        count: 0,
                    });
                    // The exact original left-to-right additions are kept
                    // separately for each group; no geometry is quantized.
                    average.sum.width += measured.width;
                    average.sum.height += measured.height;
                    average.count += 1;
                }
            }
            let at = self.s.groups.partition_point(|average| average.parent < parent);
            drop(self.s.groups.splice(at..at, averages.into_values()));
        }
        let key = |average: &GroupAvg| (average.parent, average.group);
        match self.s.groups.binary_search_by(|average| key(average).cmp(&(parent, group))) {
            Ok(index) => index,
            Err(index) => {
                self.s.groups.insert(index, GroupAvg { parent, group, sum: Size::ZERO, count: 0 });
                index
            }
        }
    }

    #[cfg(test)]
    fn group_index_reference(&mut self, parent: Option<NodeId>, group: u32) -> usize {
        let key = |g: &GroupAvg| (g.parent, g.group);
        match self.s.groups.binary_search_by(|g| key(g).cmp(&(parent, group))) {
            Ok(index) => index,
            Err(index) => {
                let mut avg = GroupAvg { parent, group, sum: Size::ZERO, count: 0 };
                if let Some(p) = parent {
                    for &sibling in self.tree.children(p) {
                        #[cfg(test)]
                        GROUP_SIBLING_VISITS.with(|visits| visits.set(visits.get() + 1));
                        if self.style(sibling).each_group == Some(group)
                            && let Some(m) = self.nodes.get(sibling as usize).and_then(|n| n.measured)
                        {
                            avg.sum.width += m.width;
                            avg.sum.height += m.height;
                            avg.count += 1;
                        }
                    }
                }
                self.s.groups.insert(index, avg);
                index
            }
        }
    }

    fn group_average(&mut self, id: NodeId) -> Option<Size> {
        let (parent, group) = self.group_key(id)?;
        let index = self.group_index(parent, group);
        let avg = self.s.groups.get(index)?;
        (avg.count > 0).then(|| {
            let n = avg.count as f64;
            Size::new(avg.sum.width / n, avg.sum.height / n)
        })
    }

    /// Counts a first copy's real size toward its group's estimate, so the
    /// other copies are placed with it in the same layout.
    pub fn note_live_size(&mut self, id: NodeId, size: Size) {
        let info = self.info(id);
        if !self.is_virtual_item(id) || !info.live || info.counted {
            return;
        }
        if self.nodes.get(id as usize).is_some_and(|n| n.measured.is_some()) {
            return;
        }
        if self.s.local_group_ids.binary_search(&id).is_ok() {
            self.s.local_group_sizes.push((id, size));
            if let Some(info) = self.info_mut(id) {
                info.counted = true;
            }
            return;
        }
        let Some((parent, group)) = self.group_key(id) else { return };
        let index = self.group_index(parent, group);
        if let Some(avg) = self.s.groups.get_mut(index) {
            avg.sum.width += size.width;
            avg.sum.height += size.height;
            avg.count += 1;
        }
        if let Some(info) = self.info_mut(id) {
            info.counted = true;
        }
    }

    // --- Arrangement (L11) -------------------------------------------------

    fn arrange_root(&mut self, root: NodeId) {
        let vp = self.env.viewport;
        let style = self.style(root);
        let frame = match style.position {
            PositionMode::Absolute | PositionMode::Fixed => self.out_of_flow_frame(root, vp),
            PositionMode::Relative | PositionMode::Sticky => {
                // L13: the viewport is the available size and the % and fill
                // reference; a root is never stretched and sits at the
                // viewport's start.
                let refs = [Some(vp.width), Some(vp.height)];
                let ctx = ChildCtx { avail: refs, reference: refs };
                let w = self.box_axis_in(root, Axis::X, vp.width, ctx.reference);
                let h = self.box_axis_in(root, Axis::Y, vp.height, ctx.reference);
                let size = self.size_node(root, w, h, ctx);
                let x = match self.dir(root) {
                    Direction::Ltr => 0.0,
                    Direction::Rtl => vp.width - size.width,
                };
                let dx = style.x.resolve_or_px(Some(vp.width));
                let dy = style.y.resolve_or_px(Some(vp.height));
                Rect::new(x + dx, dy, size.width, size.height)
            }
        };
        if let Some(node) = self.node_mut(root) {
            node.frame = frame;
        }
        self.arrange(root, frame.size(), None);
    }

    /// The axis input of a child sized against a whole box: roots in the
    /// viewport and `absolute`/`fixed` things in their containing box.
    fn box_axis_in(&self, id: NodeId, axis: Axis, extent: f64, reference: [Option<f64>; 2]) -> AxisIn {
        use super::style::SizeValue;
        match self.style(id).size(axis) {
            SizeValue::Length(l) => match l.resolve(Some(extent)) {
                Some(v) => AxisIn::Exact(self.clamp(id, axis, v, reference)),
                None => AxisIn::Fit(None),
            },
            SizeValue::Fill => AxisIn::Exact(self.clamp(id, axis, extent, reference)),
            SizeValue::Fit => AxisIn::Fit(None),
        }
    }

    /// Sizes and places an `absolute` (in `container`, the parent's bounds)
    /// or `fixed` (in the viewport) thing: aligned when `alignment` is set,
    /// then offset by `x` and `y` (G3, G5).
    fn out_of_flow_frame(&mut self, id: NodeId, container: Size) -> Rect {
        let style = self.style(id);
        let container = if style.position == PositionMode::Fixed { self.env.viewport } else { container };
        let refs = [Some(container.width), Some(container.height)];
        let ctx = ChildCtx { avail: refs, reference: refs };
        let w = self.box_axis_in(id, Axis::X, container.width, refs);
        let h = self.box_axis_in(id, Axis::Y, container.height, refs);
        let size = self.size_node(id, w, h, ctx);
        let (mut x, mut y) = (0.0, 0.0);
        if let Some(align) = style.alignment {
            x = align_h(align.horizontal(), self.dir(id), container.width, size.width);
            y = align_v(align.vertical(), container.height, size.height);
        }
        x += style.x.resolve_or_px(Some(container.width));
        y += style.y.resolve_or_px(Some(container.height));
        Rect::new(x, y, size.width, size.height)
    }

    /// Lays out `id` at `size` (its frame position is set by the caller):
    /// its content box, transform, scroller state, in-flow children, then
    /// its absolute and fixed children.
    fn arrange(&mut self, id: NodeId, size: Size, vctx: Option<VirtCtx>) {
        let style = self.style(id);
        let pads = self.pads(id);
        let cb = content_box(size, pads, self.dir(id));
        let pass = self.pass;
        if let Some(node) = self.node_mut(id) {
            node.seen = true;
            node.pass = pass;
            node.culled = false;
            node.frame.width = size.width;
            node.frame.height = size.height;
            node.content_box = cb;
            node.transform = resolve_transform(style.transform.as_ref(), size);
            node.scroll = None;
            node.sticky_stuck = false;
        }
        if style.position == PositionMode::Sticky {
            self.s.sticky.push(id);
        }
        let inner = [Some(cb.width), Some(cb.height)];
        let (fb, child_vctx, requested) = match style.scroll {
            Some(scroll) => {
                let (fb, child_vctx, requested) = self.arrange_scroller(id, size, cb, pads, scroll);
                if scroll.virtualization {
                    self.mark_anchor_path(id);
                }
                (fb, child_vctx, Some(requested))
            }
            None => (FlowBox::plain(inner).at(cb.origin()), vctx, None),
        };
        let info = self.info(id);
        if info.flow_len > 0 && !self.arrange_indexed_window(id, &fb, child_vctx) {
            self.s.local_windows.remove(&id);
            let base = self.s.placed.len();
            self.run_flow(id, &fb, true);
            let count = self.s.placed.len() - base;
            let collect_active = child_vctx.is_some_and(|ctx| ctx.origin == Point::ZERO)
                && self.linear_window_key(id).is_some();
            let mut active = Vec::new();
            for i in 0..count {
                let Some(placed) = self.s.placed.get(base + i).copied() else { break };
                #[cfg(test)]
                super::window::record_work(3);
                self.arrange_in_flow(placed, child_vctx);
                if collect_active && self.laid_out(placed.id) {
                    active.push(i);
                }
            }
            self.record_indexed_window(id, &fb, base, count, child_vctx, active);
            self.s.placed.truncate(base);
        }
        for i in 0..info.out_len as usize {
            let Some(child) = self.s.out_list.get(info.out_start as usize + i).copied() else { break };
            let frame = self.out_of_flow_frame(child, size);
            if let Some(node) = self.node_mut(child) {
                node.frame = frame;
            }
            self.arrange(child, frame.size(), None);
        }
        match (style.scroll, requested) {
            (Some(scroll), Some(requested)) => {
                self.anchor_scroller(id, size, &scroll, requested, child_vctx.map(|ctx| ctx.culling))
            }
            _ => {
                if let Some(node) = self.node_mut(id) {
                    node.anchor = None;
                }
            }
        }
    }

    fn arrange_in_flow(&mut self, placed: Placed, vctx: Option<VirtCtx>) {
        #[cfg(test)]
        record_solver_owner_work(3, 1, None);
        let child = placed.id;
        let mut rect = placed.rect;
        let virtual_item = vctx.is_some() && self.is_virtual_item(child);
        if let Some(ctx) = vctx.filter(|_| virtual_item) {
            let world = Rect::new(rect.x + ctx.origin.x, rect.y + ctx.origin.y, rect.width, rect.height);
            // The anchor's item stays when anchoring brings it back into the
            // window: when it would intersect it at its previous place. An
            // item around a thing the layout must lay out stays too.
            let info = self.info(child);
            let keep = info.kept
                || info.anchor_was.is_some_and(|was| {
                    Rect::new(was.x, was.y, rect.width, rect.height).intersects(&ctx.window)
                });
            if !world.intersects(&ctx.window) && !keep {
                self.s.cull_ranges[ctx.culling].observe(world, ctx.window);
                if let Some(node) = self.node_mut(child) {
                    node.seen = true;
                    node.culled = true;
                    node.frame = rect;
                    // Remeasurement is real even when the item stays outside
                    // the window; later layouts must not replace it with an estimate.
                    if info.live {
                        node.measured = Some(rect.size());
                    }
                }
                return;
            }
            if !self.info(child).live {
                // In the window: measure for real (S7 step 4); a changed size
                // moves the items after it, so another pass must follow.
                if let Some(info) = self.info_mut(child) {
                    info.live = true;
                }
                self.s.sizes.forget(child);
                let actual = self.size_node(child, placed.w_in, placed.h_in, placed.ctx);
                if (actual.width - rect.width).abs() > MEASURE_EPSILON
                    || (actual.height - rect.height).abs() > MEASURE_EPSILON
                {
                    self.unsettled = true;
                }
                rect.width = actual.width;
                rect.height = actual.height;
            }
        }
        if let Some(ctx) = vctx.filter(|_| virtual_item)
            && !self.info(child).kept
        {
            let world = Rect::new(rect.x + ctx.origin.x, rect.y + ctx.origin.y, rect.width, rect.height);
            let range = &mut self.s.cull_ranges[ctx.culling];
            if world.intersects(&ctx.window) {
                range.observe(world, ctx.window);
            } else {
                // Only the previous anchor kept this item outside the old
                // window; conservatively retain the corrective pass.
                range.valid = false;
            }
        }
        if let Some(node) = self.node_mut(child) {
            node.frame = rect;
        }
        let cs = self.style(child);
        let child_ctx =
            vctx.filter(|_| cs.position.in_flow() && cs.scroll.is_none() && !cs.text_input).map(|ctx| {
                VirtCtx {
                    window: ctx.window,
                    origin: Point::new(ctx.origin.x + rect.x, ctx.origin.y + rect.y),
                    culling: ctx.culling,
                }
            });
        self.arrange(child, rect.size(), child_ctx);
        if virtual_item && let Some(node) = self.node_mut(child) {
            node.measured = Some(rect.size());
        }
    }

    /// S3, S4, S6: measures the content on the scrolled axes with unbounded
    /// space, clamps zoom and offset, and returns the box the content is
    /// arranged in, the virtualization window (S7) and the requested offset
    /// before the clamp.
    fn arrange_scroller(
        &mut self,
        id: NodeId,
        size: Size,
        cb: Rect,
        pads: Pads,
        scroll: Scroll,
    ) -> (FlowBox, Option<VirtCtx>, Point) {
        let inner = [Some(cb.width), Some(cb.height)];
        let measure_box = FlowBox::scroller(inner, scroll);
        let scrolled = measure_box.scrolled;
        let extent = if self.info(id).flow_len > 0 {
            match self.indexed_extent(id, &measure_box, cb.origin(), pads, size) {
                Some(extent) => extent,
                None => self.run_flow(id, &measure_box, false),
            }
        } else {
            Size::ZERO
        };
        self.seed_indexed_window(id, measure_box, extent);
        let own_w = self.content_fit(id, Axis::X, measure_box.reference[1], measure_box.avail[0]);
        let own_h = self.content_fit(id, Axis::Y, measure_box.reference[0], measure_box.avail[0]);
        let content = |axis: Axis, own: f64, box_size: f64| {
            if scrolled[axis.index()] {
                (own.max(extent.get(axis)) + pads.along(axis)).max(box_size)
            } else {
                box_size
            }
        };
        let content_size =
            Size::new(content(Axis::X, own_w, size.width), content(Axis::Y, own_h, size.height));
        let flow_size = [
            Some(nonneg(content_size.width - pads.along(Axis::X))),
            Some(nonneg(content_size.height - pads.along(Axis::Y))),
        ];
        let flow_size = std::array::from_fn(|axis| {
            if scroll.pan_bounds == PanBounds::Unbounded && scrolled[axis] { None } else { flow_size[axis] }
        });
        // World origin is the box's top-left at offset 0, so the content box
        // sits at the same place in world space as in local space (S2).
        let fb = FlowBox { size: flow_size, origin: cb.origin(), ..measure_box };

        let zoom = clamp_zoom(&scroll);
        let view = Size::new(size.width / zoom, size.height / zoom);
        let extent = Point::new(
            if scrolled[0] { nonneg(content_size.width - view.width) } else { 0.0 },
            if scrolled[1] { nonneg(content_size.height - view.height) } else { 0.0 },
        );
        let start_x = match self.dir(id) {
            Direction::Ltr => 0.0,
            Direction::Rtl => extent.x,
        };
        let requested =
            scroll.offset.map_or(Point::new(start_x, 0.0), |o| Point::new(finite(o.x), finite(o.y)));
        let offset = clamp_offset(&scroll, extent, requested);
        if let Some(node) = self.node_mut(id) {
            node.scroll = Some(ScrollState { content_size, extent, offset, zoom });
        }
        let vctx = scroll.virtualization.then(|| {
            let culling = self.s.cull_ranges.len();
            self.s.cull_ranges.push(CullRange::new());
            // VIRTUALIZATION_MARGIN: one viewport length (in world px) on
            // each side of every scrolled axis.
            let mx = if scrolled[0] { view.width } else { 0.0 };
            let my = if scrolled[1] { view.height } else { 0.0 };
            VirtCtx {
                window: Rect::new(
                    offset.x - mx,
                    offset.y - my,
                    view.width + 2.0 * mx,
                    view.height + 2.0 * my,
                ),
                origin: Point::ZERO,
                culling,
            }
        });
        (fb, vctx, requested)
    }

    // --- Exact linear size prefixes and visible-window lookup -----------

    fn linear_window_key(&self, id: NodeId) -> Option<WindowKey> {
        use super::style::{Flow, ScrollAxis};
        #[cfg(test)]
        if self.s.reference.is_some() {
            return None;
        }
        let style = self.style(id);
        let scroll = style.scroll.filter(|s| s.virtualization)?;
        let axis = match (&style.flow, scroll.axis) {
            (Flow::Vertical, ScrollAxis::Vertical) => Axis::Y,
            (Flow::Horizontal, ScrollAxis::Horizontal) => Axis::X,
            _ => return None,
        };
        if !self.virtualize || self.measures_whole(id) || self.whole_domain.is_some() {
            return None;
        }
        Some(WindowKey {
            generation: self.tree.generation(id)?,
            children_revision: self.tree.children_revision(id),
            order_revision: self.tree.order_revision(id),
            direction: self.dir(id),
            align: style.align_children,
            distribution: style.distribution,
            justification: style.justification,
            gap: finite(style.gap).to_bits(),
            axis,
            projected_order: self.tree.projected_order(id),
        })
    }

    fn indexed_extent(
        &mut self,
        id: NodeId,
        fb: &FlowBox,
        origin: Point,
        pads: Pads,
        size: Size,
    ) -> Option<Size> {
        let key = self.linear_window_key(id)?;
        let mut cache = self.s.linear_windows.remove(&id)?;
        if cache.ready() && cache.key == key && cache.same_measure_box(fb) {
            let extent = cache.extent;
            self.s.linear_windows.insert(id, cache);
            return Some(extent);
        }
        let extent = self.local_window_extent(id, key, fb, origin, pads, size, &mut cache);
        if extent.is_some() {
            self.s.linear_windows.insert(id, cache);
        }
        // A failed partially updated index is dropped. The original full
        // measured flow seeds/builds its actual canonical replacement.
        extent
    }

    #[allow(clippy::too_many_arguments)]
    fn local_window_extent(
        &mut self,
        id: NodeId,
        key: WindowKey,
        measure_box: &FlowBox,
        origin: Point,
        pads: Pads,
        outer: Size,
        cache: &mut LinearWindow,
    ) -> Option<Size> {
        self.s.local_windows.remove(&id);
        let axis = key.axis;
        if !cache.can_update_locally(key, measure_box)
            || self.style(id).content.items().next().is_some()
            || cache.placement_box?.origin != origin
        {
            return None;
        }
        let (pad_start, pad_end) = match axis {
            Axis::X => (pads.left, pads.right),
            Axis::Y => (pads.top, pads.bottom),
        };
        let _ = super::window::units(pad_start)?;
        let _ = super::window::units(pad_end)?;
        let pad_units = super::window::units(pads.along(axis))?;
        let mut changed = Vec::new();
        self.tree.changed_after(cache.source_mark, |node| {
            #[cfg(test)]
            super::window::record_work(2);
            if let Some(child) = self.direct_content_child(id, node)
                && let Some(index) = cache.index(child)
            {
                changed.push(index);
            }
        });
        changed.sort_unstable();
        changed.dedup();
        if changed.is_empty() {
            return None;
        }
        self.s.local_group_ids.clear();
        self.s.local_group_ids.extend(changed.iter().map(|&index| cache.items[index].id));
        self.s.local_group_ids.sort_unstable();
        self.s.local_group_sizes.clear();
        let result = (|| {
            let mut prepared = Vec::with_capacity(changed.len());
            let mut total = 0i64;
            for &index in &changed {
                let old = cache.items[index];
                let style = self.style(old.id);
                if !self.is_virtual_item(old.id)
                    || style.grow != 0.0
                    || style.size(axis) == super::style::SizeValue::Fill
                    || !self.exact_window_offset(old.id, axis, measure_box)
                {
                    return None;
                }
                let offset = match axis {
                    Axis::X => style.x.resolve_or_px(measure_box.reference[0]),
                    Axis::Y => style.y.resolve_or_px(measure_box.reference[1]),
                };
                if cache.offset(index)? != super::window::units(offset)? {
                    return None;
                }
                #[cfg(test)]
                record_local_solver_work(0);
                let item = self.prepare_flow_item(
                    id,
                    old.id,
                    axis,
                    measure_box,
                    measure_box.size[axis.other().index()],
                );
                if item.grower {
                    return None;
                }
                let item = self.resolve_flow_item(item, axis, measure_box);
                if item.cross.to_bits() != old.rect.size().get(axis.other()).to_bits() {
                    return None;
                }
                let previous = super::window::units(old.rect.size().get(axis))?;
                let next = super::window::units(item.main).filter(|n| *n > 0)?;
                let delta = next - previous;
                total = total.checked_add(delta)?;
                prepared.push((index, item, delta));
            }
            let old_extent = super::window::units(cache.extent.get(axis))?;
            let extent = old_extent.checked_add(total)?;
            if extent <= 0 || extent.abs() > (1i64 << 52) {
                return None;
            }
            let extent = extent as f64 / 64.0;
            let mut placement = cache.placement_box?;
            if placement.size[axis.index()].is_some() {
                // No own intrinsic contribution, exact padding and actual
                // minimum dominance make this the same full S3 FlowBox.
                let padded = extent + pad_units as f64 / 64.0;
                if padded < outer.get(axis) {
                    return None;
                }
                placement.size[axis.index()] = Some(extent);
            }
            prepared.sort_unstable_by_key(|&(index, _, _)| cache.rank(index));
            let mut earlier = 0i64;
            let mut changes = Vec::with_capacity(prepared.len());
            let cross = placement.size[axis.other().index()]?;
            for (index, item, delta) in prepared {
                let main = cache.local_position(index, earlier, &placement)?;
                let actual = self.place_flow_item(id, axis, &placement, item, main, 0.0, cross, None);
                changes.push((index, actual));
                earlier = earlier.checked_add(delta)?;
            }
            cache.next_extent = Size::from_axes(axis, extent, cache.extent.get(axis.other()));
            if !cache.update(key, placement, &changes) {
                return None;
            }
            cache.source_mark = self.tree.change_mark();
            for &(_, actual) in &changes {
                if self.info(actual.id).live
                    && let Some(node) = self.node_mut(actual.id)
                {
                    node.measured = Some(actual.rect.size());
                }
            }
            self.s.local_windows.insert(id, false);
            Some(cache.extent)
        })();
        self.s.local_group_ids.clear();
        let mut pending = std::mem::take(&mut self.s.local_group_sizes);
        if result.is_none() {
            // Preserve the general solver's canonical first-real-measure
            // enrollment if this independent local attempt cannot commit.
            for &(node, measured) in &pending {
                if let Some(info) = self.info_mut(node) {
                    info.counted = false;
                }
                self.note_live_size(node, measured);
            }
        }
        pending.clear();
        self.s.local_group_sizes = pending;
        result
    }

    fn seed_indexed_window(&mut self, id: NodeId, measure_box: FlowBox, extent: Size) {
        let Some(key) = self.linear_window_key(id) else {
            self.s.linear_windows.remove(&id);
            return;
        };
        if self
            .s
            .linear_windows
            .get(&id)
            .is_some_and(|cache| cache.ready() && cache.key == key && cache.same_measure_box(&measure_box))
        {
            return;
        }
        if let Some(cache) = self.s.linear_windows.get_mut(&id)
            && cache.ready()
            && cache.compatible(key)
            && cache.same_measure_box(&measure_box)
        {
            cache.next_extent = extent;
            return;
        }
        self.s.linear_windows.insert(id, LinearWindow::seed(key, measure_box, extent));
    }

    fn exact_window_offset(&self, node: NodeId, axis: Axis, fb: &FlowBox) -> bool {
        let style = self.style(node);
        let offset = match axis {
            Axis::X => style.x.resolve_or_px(fb.reference[0]),
            Axis::Y => style.y.resolve_or_px(fb.reference[1]),
        };
        super::window::units(offset).is_some()
    }

    fn record_indexed_window(
        &mut self,
        id: NodeId,
        fb: &FlowBox,
        base: usize,
        count: usize,
        vctx: Option<VirtCtx>,
        active: Vec<usize>,
    ) {
        let Some(ctx) = vctx.filter(|ctx| ctx.origin == Point::ZERO) else { return };
        let Some(key) = self.linear_window_key(id) else { return };
        let items = &self.s.placed[base..base + count];
        let Some(mut cache) = self.s.linear_windows.remove(&id) else { return };
        if cache.ready() && cache.compatible(key) && cache.items.len() == count {
            let mut changed = Vec::new();
            self.tree.changed_after(cache.source_mark, |node| {
                #[cfg(test)]
                super::window::record_work(2);
                if let Some(child) = self.direct_content_child(id, node)
                    && let Some(index) = cache.index(child)
                {
                    changed.push(index);
                }
            });
            changed.sort_unstable();
            changed.dedup();
            let changes: Option<Vec<_>> = changed
                .into_iter()
                .map(|index| {
                    let placed = *items.get(index)?;
                    (self.is_virtual_item(placed.id)
                        && !self.node_size_changed(&placed)
                        && self.style(placed.id).grow == 0.0
                        && self.style(placed.id).size(key.axis) != super::style::SizeValue::Fill
                        && self.exact_window_offset(placed.id, key.axis, fb))
                    .then_some((index, placed))
                })
                .collect();
            // Topology has its own real revision. A record with no item
            // source changes is not interpreted as a dimension update.
            if let Some(changes) = changes
                && !changes.is_empty()
                && cache.update(key, *fb, &changes)
            {
                cache.active = active;
                cache.source_mark = self.tree.change_mark();
                self.s.linear_windows.insert(id, cache);
                return;
            }
        }
        if items.is_empty()
            || items.iter().any(|item| {
                !self.is_virtual_item(item.id)
                    || self.node_size_changed(item)
                    || (!self.info(item.id).live
                        && !matches!((item.w_in, item.h_in), (AxisIn::Exact(_), AxisIn::Exact(_))))
            })
        {
            return;
        }
        cache.key = key;
        cache.extent = cache.next_extent;
        let origin = match key.axis {
            Axis::X => fb.origin.x,
            Axis::Y => fb.origin.y,
        };
        cache.dynamic = key.align != super::style::Alignment::Baseline
            && super::window::units(origin).is_some()
            && items.iter().all(|item| {
                self.style(item.id).grow == 0.0
                    && self.style(item.id).size(key.axis) != super::style::SizeValue::Fill
                    && self.exact_window_offset(item.id, key.axis, fb)
            });
        if cache.build(*fb, items) {
            cache.source_mark = self.tree.change_mark();
            cache.active = active;
            // The index is constructed from the actual resolved canonical
            // prefixes, including measurements made during this arrangement.
            let _ = ctx;
            self.s.linear_windows.insert(id, cache);
        }
    }

    fn node_size_changed(&self, item: &Placed) -> bool {
        self.nodes.get(item.id as usize).is_none_or(|node| {
            [node.frame.x, node.frame.y, node.frame.width, node.frame.height].map(f64::to_bits)
                != [item.rect.x, item.rect.y, item.rect.width, item.rect.height].map(f64::to_bits)
        })
    }

    fn direct_content_child(&self, parent: NodeId, target: NodeId) -> Option<NodeId> {
        let mut child = target;
        loop {
            let next = self.tree.parent(child)?;
            if next == parent {
                return Some(child);
            }
            child = next;
        }
    }

    fn arrange_indexed_window(&mut self, id: NodeId, fb: &FlowBox, vctx: Option<VirtCtx>) -> bool {
        if let Some(arranged) = self.s.local_windows.get_mut(&id) {
            *arranged = false;
        }
        let Some(ctx) = vctx.filter(|ctx| ctx.origin == Point::ZERO) else { return false };
        let Some(key) = self.linear_window_key(id) else { return false };
        let Some(mut cache) = self.s.linear_windows.remove(&id) else { return false };
        if !cache.ready() || cache.key != key || !cache.same_inputs(fb) {
            if !cache.compatible(key) {
                cache.placement_box = None;
            }
            self.s.linear_windows.insert(id, cache);
            return false;
        }
        let mut kept = Vec::new();
        for &target in self.lay_out {
            if let Some(child) = self.direct_content_child(id, target)
                && let Some(index) = cache.index(child)
                && self.info(child).kept
            {
                kept.push(index);
            }
        }
        kept.sort_unstable();
        kept.dedup();
        let mut rows = Vec::new();
        let Some(constraints) = cache.select_window(ctx.window, &kept, &mut rows) else {
            cache.placement_box = None;
            self.s.linear_windows.insert(id, cache);
            return false;
        };
        for &index in &kept {
            if let Err(at) = rows.binary_search_by_key(&index, |row| row.0) {
                rows.insert(at, (index, cache.item(index)));
            }
        }
        // An old anchor is retained against its previous world box, exactly
        // as in the general arrangement, without scanning unrelated siblings.
        if let Some(anchor) = self.nodes.get(id as usize).and_then(|node| node.anchor)
            && let Some(child) = self.direct_content_child(id, anchor.id)
            && let Some(index) = cache.index(child)
            && let Some(was) = self.info(child).anchor_was
        {
            let rect = cache.items[index].rect;
            if Rect::new(was.x, was.y, rect.width, rect.height).intersects(&ctx.window)
                && let Err(at) = rows.binary_search_by_key(&index, |row| row.0)
            {
                rows.insert(at, (index, cache.item(index)));
            }
        }
        let selected: Vec<_> = rows.iter().map(|row| row.0).collect();
        let range = &mut self.s.cull_ranges[ctx.culling];
        range.lower.x = range.lower.x.max(constraints[0].0);
        range.upper.x = range.upper.x.min(constraints[0].1);
        range.lower.y = range.lower.y.max(constraints[1].0);
        range.upper.y = range.upper.y.min(constraints[1].1);
        for &index in &cache.active {
            if selected.binary_search(&index).is_err() {
                let child = cache.items[index].id;
                if let Some(node) = self.node_mut(child) {
                    node.seen = true;
                    node.culled = true;
                    // Its owned getter projects the exact current prefix;
                    // do not rewrite an unrelated offscreen backing frame.
                }
            }
        }
        for (_, placed) in rows {
            // These are real measured sizes, admitted with unchanged input
            // and descendant revision identities. Never admit an estimate.
            if let Some(info) = self.info_mut(placed.id) {
                info.live = true;
            }
            self.arrange_in_flow(placed, vctx);
        }
        cache.active = selected;
        cache.source_mark = self.tree.change_mark();
        self.s.linear_windows.insert(id, cache);
        if let Some(arranged) = self.s.local_windows.get_mut(&id) {
            *arranged = true;
        }
        true
    }

    // --- Anchoring (S13) ---------------------------------------------------

    /// After the scroller's content is laid out: shifts the requested offset
    /// by the displacement of the previous anchor and clamps it again (item
    /// 2, unless skipped per item 3), scrolls to the reveal's target when it
    /// is in the content (06 §7.8), then records the new anchor under the
    /// effective offset (item 1). It runs before sticky shifts, which follow
    /// the offset.
    fn anchor_scroller(
        &mut self,
        id: NodeId,
        size: Size,
        scroll: &Scroll,
        requested: Point,
        culling: Option<usize>,
    ) {
        let Some(node) = self.nodes.get(id as usize) else { return };
        let Some(state) = node.scroll else { return };
        let previous = node.anchor;
        let mut offset = state.offset;
        let given = self.skip_anchoring.binary_search(&id).is_ok();
        if !given
            && let Some(previous) = previous
            && self.tree.generation(previous.id) == Some(previous.generation)
            && self.laid_out(previous.id)
            && let Some(world) = self.content_origin(id, previous.id)
        {
            let shifted = Point::new(
                requested.x + world.x - previous.world.x,
                requested.y + world.y - previous.world.y,
            );
            // Frames are finite but their sums may overflow; such a shift
            // is not applied.
            if shifted.x.is_finite() && shifted.y.is_finite() {
                offset = clamp_offset(scroll, state.extent, shifted);
            }
        }
        if !given && let Some(target) = self.reveal.filter(|&t| self.info(id).kept && self.laid_out(t)) {
            let anchored = offset;
            offset = self.reveal_offset(id, target, size, scroll, state, anchored);
            if offset != anchored {
                self.s.revealed.push(id);
            }
        }
        let moved = (offset.x - state.offset.x).abs() > MEASURE_EPSILON
            || (offset.y - state.offset.y).abs() > MEASURE_EPSILON;
        if moved
            && scroll.virtualization
            && culling.and_then(|slot| self.s.cull_ranges.get(slot)).is_none_or(|range| {
                !range.permits(Point::new(offset.x - state.offset.x, offset.y - state.offset.y))
            })
        {
            // The shifted window may have a different culling membership.
            self.unsettled = true;
        }
        let view = Rect::new(offset.x, offset.y, size.width / state.zoom, size.height / state.zoom);
        let anchor = self.find_anchor(id, view);
        if let Some(node) = self.node_mut(id) {
            if let Some(scroll) = node.scroll.as_mut() {
                scroll.offset = offset;
            }
            node.anchor = anchor;
        }
    }

    /// Marks the path from a virtualizing scroller's anchor up to it with
    /// each node's world origin in the previous layout, before the content
    /// is laid out again. The window is built with the offset before
    /// anchoring shifts it (S7 step 3), so a correction larger than the
    /// margin would cull the anchor's item and lose the place S7 step 7 says
    /// anchoring keeps. The item moves with the anchor, so the window of the
    /// effective offset holds it when the current window holds its previous
    /// place; `arrange_in_flow` then lays it out.
    fn mark_anchor_path(&mut self, scroller: NodeId) {
        if self.skip_anchoring.binary_search(&scroller).is_ok() {
            return;
        }
        let Some(anchor) = self.nodes.get(scroller as usize).and_then(|n| n.anchor) else { return };
        if self.tree.generation(anchor.id) != Some(anchor.generation) {
            return;
        }
        // The content is not laid out yet: frames are the previous layout's.
        let mut path = std::mem::take(&mut self.s.anchor_stack);
        path.clear();
        let mut cur = anchor.id;
        let complete = loop {
            let Some(parent) = self.tree.parent(cur) else { break false };
            if !self.content_child(scroller, parent, cur) {
                break false;
            }
            let frame = self.nodes.get(cur as usize).map_or(Rect::ZERO, |n| n.frame);
            path.push((cur, 0, frame.origin()));
            if parent == scroller {
                break true;
            }
            cur = parent;
        };
        if complete {
            let mut origin = Point::ZERO;
            for &(id, _, at) in path.iter().rev() {
                origin = Point::new(origin.x + at.x, origin.y + at.y);
                if let Some(info) = self.info_mut(id) {
                    info.anchor_was = Some(origin);
                }
            }
        }
        path.clear();
        self.s.anchor_stack = path;
    }

    /// Whether `id` was laid out (not culled) by this layout.
    fn laid_out(&self, id: NodeId) -> bool {
        self.nodes.get(id as usize).is_some_and(|n| n.seen && !n.culled && n.pass == self.pass)
    }

    /// Whether `child` is a thing of `scroller`'s content, given that its
    /// `parent` is `scroller` or one of those things (S2). The content
    /// children of `scroller` are its in-flow children; a nested scroller's
    /// in-flow children live in its own world space, its `absolute` ones in
    /// its box; `fixed` things live in the viewport.
    fn content_child(&self, scroller: NodeId, parent: NodeId, child: NodeId) -> bool {
        let position = self.style(child).position;
        if !self.info(child).participates || position == PositionMode::Fixed {
            return false;
        }
        if parent == scroller {
            position.in_flow()
        } else {
            self.style(parent).scroll.is_none() || !position.in_flow()
        }
    }

    /// The top-left of `id`'s box in `scroller`'s world space, when `id` is
    /// a thing of its content.
    fn content_origin(&self, scroller: NodeId, id: NodeId) -> Option<Point> {
        let mut origin = Point::ZERO;
        let mut cur = id;
        loop {
            let frame = self.node(cur)?.frame;
            origin = Point::new(origin.x + frame.x, origin.y + frame.y);
            let parent = self.tree.parent(cur)?;
            if !self.content_child(scroller, parent, cur) {
                return None;
            }
            if parent == scroller {
                return Some(origin);
            }
            cur = parent;
        }
    }

    /// S13 item 1: the first thing of `scroller`'s content in tree pre-order
    /// that was laid out, whose box intersects `view` (the viewport in world
    /// space) and none of whose laid-out content children intersects it.
    fn find_anchor(&mut self, scroller: NodeId, view: Rect) -> Option<Anchor> {
        let mut stack = std::mem::take(&mut self.s.anchor_stack);
        stack.clear();
        // Keep only the active ancestor path. Enqueuing every sibling first
        // retains a list-sized buffer even when the first child is the anchor.
        stack.push((scroller, 0, Point::ZERO));
        let mut candidates = std::mem::take(&mut self.s.anchor_candidates);
        candidates.clear();
        let indexed = self.s.linear_windows.get(&scroller).filter(|cache| cache.ready());
        if let Some(cache) = indexed {
            candidates.extend(cache.active.iter().map(|&index| cache.items[index].id));
            candidates.sort_unstable_by_key(|&id| self.info(id).source_order);
        }
        let indexed = indexed.is_some();
        let mut found = None;
        while let Some(&(parent, next, origin)) = stack.last() {
            let children =
                if parent == scroller && indexed { &candidates[..] } else { self.tree.children(parent) };
            let Some(&id) = children.get(next) else {
                stack.pop();
                continue;
            };
            if let Some(entry) = stack.last_mut() {
                entry.1 += 1;
            }
            #[cfg(test)]
            record_local_solver_work(1);
            if !self.content_child(scroller, parent, id) || !self.laid_out(id) {
                continue;
            }
            let Some(frame) = self.node(id).map(|n| n.frame) else { continue };
            let world = Rect::new(origin.x + frame.x, origin.y + frame.y, frame.width, frame.height);
            if world.intersects(&view) && !self.child_intersects(scroller, id, world.origin(), view) {
                found = self.tree.generation(id).map(|generation| Anchor {
                    id,
                    generation,
                    world: world.origin(),
                });
                break;
            }
            stack.push((id, 0, world.origin()));
        }
        stack.clear();
        self.s.anchor_stack = stack;
        candidates.clear();
        self.s.anchor_candidates = candidates;
        found
    }

    /// Whether a laid-out content child of `id`, whose box starts at
    /// `origin` in world space, intersects `view`.
    fn child_intersects(&self, scroller: NodeId, id: NodeId, origin: Point, view: Rect) -> bool {
        self.tree.children(id).iter().any(|&child| {
            self.content_child(scroller, id, child)
                && self.laid_out(child)
                && self.node(child).is_some_and(|n| {
                    Rect::new(origin.x + n.frame.x, origin.y + n.frame.y, n.frame.width, n.frame.height)
                        .intersects(&view)
                })
        })
    }

    // --- Reveal (06 §7.8) --------------------------------------------------

    /// The offset of `scroller` (box `size`) that shows `target` from
    /// `offset`, the anchored one: the least scroll on each scrolled axis
    /// that shows the target's bounds whole in the viewport, or aligns its
    /// start edge where it is larger (the logical start on the x axis),
    /// clamped (S4). `offset` stays when scrolling does not move `target`.
    fn reveal_offset(
        &mut self,
        scroller: NodeId,
        target: NodeId,
        size: Size,
        scroll: &Scroll,
        state: ScrollState,
        offset: Point,
    ) -> Point {
        // The target's bounds as this layout shows them without the reveal.
        if let Some(held) = self.node_mut(scroller).and_then(|n| n.scroll.as_mut()) {
            held.offset = offset;
        }
        let Some(bounds) = self.content_bounds(scroller, target) else { return offset };
        let view = Size::new(size.width / state.zoom, size.height / state.zoom);
        let rtl = self.dir(scroller) == Direction::Rtl;
        let shift = |scrolls: bool, start: f64, len: f64, from: f64, view: f64, rtl: bool| {
            if scrolls { needed_shift(start, len, from, view, rtl) } else { 0.0 }
        };
        let dx = shift(scroll.axis.scrolls(Axis::X), bounds.x, bounds.width, offset.x, view.width, rtl);
        let dy = shift(scroll.axis.scrolls(Axis::Y), bounds.y, bounds.height, offset.y, view.height, false);
        if dx == 0.0 && dy == 0.0 {
            return offset;
        }
        let wanted = Point::new(offset.x - dx, offset.y - dy);
        if !(wanted.x.is_finite() && wanted.y.is_finite()) {
            return offset;
        }
        clamp_offset(scroll, state.extent, wanted)
    }

    /// The bounds of `id` in `scroller`'s world space as the offsets held
    /// now show them: the bounding box of its border box through the
    /// frames, sticky shifts and transforms of the things on its way up,
    /// and the zoom and offset of the scrollers there (G13). `None` when
    /// `scroller`'s offset does not move `id`: it is not in the content,
    /// or it is `fixed` or `absolute` on the way.
    fn content_bounds(&mut self, scroller: NodeId, id: NodeId) -> Option<Rect> {
        let mut path = std::mem::take(&mut self.s.reveal_path);
        path.clear();
        let mut at = id;
        let moves = loop {
            let position = self.style(at).position;
            let Some(parent) = self.tree.parent(at) else { break false };
            if position == PositionMode::Fixed {
                break false;
            }
            path.push(at);
            if parent == scroller {
                break position.in_flow();
            }
            at = parent;
        };
        let bounds = if moves { self.path_bounds(&path) } else { None };
        path.clear();
        self.s.reveal_path = path;
        bounds
    }

    /// The bounds of `path`'s first thing in the space its last thing is
    /// placed in; `path` runs up from the thing, each entry the child of
    /// the next. Sticky things on it take the shift the offsets held now
    /// give them, outermost first as `apply_sticky` does, and get their
    /// frames back afterwards.
    fn path_bounds(&mut self, path: &[NodeId]) -> Option<Rect> {
        let mut frames = std::mem::take(&mut self.s.reveal_frames);
        frames.clear();
        for &id in path.iter().rev() {
            if self.style(id).position != PositionMode::Sticky {
                continue;
            }
            if let Some(shift) = self.sticky_shift(id)
                && let Some(node) = self.node_mut(id)
            {
                frames.push((id, node.frame));
                node.frame.x += shift.x;
                node.frame.y += shift.y;
            }
        }
        let mut m = Matrix::IDENTITY;
        for (index, &id) in path.iter().enumerate() {
            let Some(node) = self.node(id) else { continue };
            m = Matrix::translate(node.frame.x, node.frame.y).then_apply(&node.transform).then_apply(&m);
            // The content of a scroller on the way sits in its world space.
            if let Some(&parent) = path.get(index + 1)
                && self.style(id).position.in_flow()
                && let Some(scroll) = self.nodes.get(parent as usize).and_then(|n| n.scroll)
            {
                m = Matrix::scale(scroll.zoom, scroll.zoom)
                    .then_apply(&Matrix::translate(-scroll.offset.x, -scroll.offset.y))
                    .then_apply(&m);
            }
        }
        let local = path.first().and_then(|&id| {
            let node = self.node(id)?;
            if self.reveal == Some(id)
                && let Some((start, end)) = self.reveal_range
            {
                let content = node.content_box;
                let mut range = self.measure.text_range_bounds(id, content.size(), start, end)?;
                range.x += content.x;
                range.y += content.y;
                Some(range)
            } else {
                Some(Rect::from_origin_size(Point::ZERO, node.frame.size()))
            }
        });
        let bounds = local.and_then(|rect| m.apply_rect(&rect));
        for &(id, frame) in frames.iter().rev() {
            if let Some(node) = self.node_mut(id) {
                node.frame = frame;
            }
        }
        frames.clear();
        self.s.reveal_frames = frames;
        bounds
    }

    // --- Sticky (G9) -----------------------------------------------------

    fn apply_sticky(&mut self) {
        let sticky = std::mem::take(&mut self.s.sticky);
        for &id in &sticky {
            self.stick(id);
        }
        self.s.sticky = sticky;
    }

    /// Shifts a sticky thing by [`Solver::sticky_shift`].
    fn stick(&mut self, id: NodeId) {
        let Some(shift) = self.sticky_shift(id) else { return };
        if let Some(node) = self.node_mut(id) {
            node.frame.x += shift.x;
            node.frame.y += shift.y;
            node.sticky_stuck = shift.x != 0.0 || shift.y != 0.0;
        }
    }

    /// The shift that keeps each edge of a sticky thing `offset` px inside
    /// the nearest scroller's visible area, never leaving its parent's
    /// content box. Without an in-flow path to a scroller it stays relative
    /// (`None`).
    fn sticky_shift(&self, id: NodeId) -> Option<Point> {
        let parent = self.tree.parent(id)?;
        let (Some(rect), Some(parent_origin), Some(scroller)) = self.sticky_geometry(id, parent) else {
            return None;
        };
        let scroll = self.nodes.get(scroller as usize).and_then(|n| n.scroll)?;
        let scroller_node = self.node(scroller)?;
        let visible = Rect::new(
            scroll.offset.x,
            scroll.offset.y,
            scroller_node.frame.width / scroll.zoom,
            scroller_node.frame.height / scroll.zoom,
        );
        let limit = if parent == scroller {
            // The scroller's content area, which scrolls, rather than its box.
            let pads = self.pads(scroller);
            Rect::new(
                pads.left,
                pads.top,
                nonneg(scroll.content_size.width - pads.along(Axis::X)),
                nonneg(scroll.content_size.height - pads.along(Axis::Y)),
            )
        } else {
            let cb = self.node(parent).map(|n| n.content_box)?;
            Rect::new(parent_origin.x + cb.x, parent_origin.y + cb.y, cb.width, cb.height)
        };
        let style = self.style(id);
        let edges = style.sticky_edges;
        let offset = nonneg(finite(style.sticky_offset));
        let (start_is_left, end_is_right) = match self.dir(id) {
            Direction::Ltr => (true, true),
            Direction::Rtl => (false, false),
        };
        use super::style::Edge;
        let left = edges.contains(Edge::Left)
            || (edges.contains(Edge::Start) && start_is_left)
            || (edges.contains(Edge::End) && !end_is_right);
        let right = edges.contains(Edge::Right)
            || (edges.contains(Edge::End) && end_is_right)
            || (edges.contains(Edge::Start) && !start_is_left);
        let dy = stick_axis(
            edges.contains(Edge::Top),
            edges.contains(Edge::Bottom),
            (rect.y, rect.bottom()),
            (visible.y, visible.bottom()),
            (limit.y, limit.bottom()),
            offset,
        );
        let dx = stick_axis(
            left,
            right,
            (rect.x, rect.right()),
            (visible.x, visible.right()),
            (limit.x, limit.right()),
            offset,
        );
        Some(Point::new(dx, dy))
    }

    /// The thing's rect and its parent's origin in the nearest scroller's
    /// world space, and that scroller.
    fn sticky_geometry(&self, id: NodeId, parent: NodeId) -> (Option<Rect>, Option<Point>, Option<NodeId>) {
        let mut origin = Point::ZERO;
        let mut cur = parent;
        let mut child = id;
        loop {
            let child_style = self.style(child);
            if !child_style.position.in_flow() {
                return (None, None, None);
            }
            if self.style(cur).scroll.is_some() {
                break;
            }
            let Some(frame) = self.node(cur).map(|n| n.frame) else {
                return (None, None, None);
            };
            origin.x += frame.x;
            origin.y += frame.y;
            let Some(next) = self.tree.parent(cur) else { return (None, None, None) };
            child = cur;
            cur = next;
        }
        let Some(frame) = self.node(id).map(|n| n.frame) else { return (None, None, None) };
        let rect = Rect::new(origin.x + frame.x, origin.y + frame.y, frame.width, frame.height);
        (Some(rect), Some(origin), Some(cur))
    }
}

/// Clamps a requested offset (S4): into `0..extent` on each scrolled axis,
/// unless `pan.bounds` is `unbounded`; 0 on an axis that is not scrolled.
fn clamp_offset(scroll: &Scroll, extent: Point, requested: Point) -> Point {
    let clamp_axis = |value: f64, max: f64, axis: Axis| {
        if !scroll.axis.scrolls(axis) {
            0.0
        } else if scroll.pan_bounds == PanBounds::Unbounded {
            value
        } else {
            value.clamp(0.0, max)
        }
    };
    Point::new(clamp_axis(requested.x, extent.x, Axis::X), clamp_axis(requested.y, extent.y, Axis::Y))
}

/// How far content must move so `[start, start + len)` shows in
/// `[view, view + view_len)` (06 §7.8): the least amount, or to align the
/// start edge of a longer target, which is its right edge when `rtl`.
fn needed_shift(start: f64, len: f64, view: f64, view_len: f64, rtl: bool) -> f64 {
    let end = start + len;
    let view_end = view + view_len;
    if len > view_len {
        if rtl { view_end - end } else { view - start }
    } else if start < view {
        view - start
    } else if end > view_end {
        view_end - end
    } else {
        0.0
    }
}

/// The sticky shift along one axis: the near edge wins over the far edge.
fn stick_axis(
    near: bool,
    far: bool,
    (lo, hi): (f64, f64),
    (view_lo, view_hi): (f64, f64),
    (limit_lo, limit_hi): (f64, f64),
    offset: f64,
) -> f64 {
    let mut shift = 0.0;
    if far {
        shift = (view_hi - offset - hi).min(0.0);
    }
    if near {
        let push = (view_lo + offset - lo).max(0.0);
        if push > 0.0 {
            shift = push;
        }
    }
    let max_shift = (limit_hi - hi).max(0.0);
    let min_shift = (limit_lo - lo).min(0.0);
    shift.clamp(min_shift, max_shift)
}

pub(super) fn align_h(h: super::style::HAlign, dir: Direction, avail: f64, size: f64) -> f64 {
    use super::style::HAlign;
    let free = avail - size;
    match (h, dir) {
        (HAlign::Left, _) | (HAlign::Start, Direction::Ltr) | (HAlign::End, Direction::Rtl) => 0.0,
        (HAlign::Right, _) | (HAlign::End, Direction::Ltr) | (HAlign::Start, Direction::Rtl) => free,
        (HAlign::Center, _) => free / 2.0,
    }
}

pub(super) fn align_v(v: super::style::VAlign, avail: f64, size: f64) -> f64 {
    use super::style::VAlign;
    match v {
        VAlign::Top => 0.0,
        VAlign::Center => (avail - size) / 2.0,
        VAlign::Bottom => avail - size,
    }
}

#[cfg(test)]
mod synchronization_tests {
    use super::*;
    use crate::layout::{NoText, SizeValue};

    fn forest(rows: u32) -> LayoutTree {
        let mut tree = LayoutTree::new();
        tree.insert_root(
            0,
            Style { width: SizeValue::px(240.0), height: SizeValue::px(160.0), ..Style::DEFAULT },
        )
        .unwrap();
        for id in 1..=rows {
            tree.insert_child(
                0,
                id,
                Style { width: SizeValue::px(20.0), height: SizeValue::px(8.0), ..Style::DEFAULT },
            )
            .unwrap();
        }
        tree
    }

    fn check_storage_bounds(rows: u32) {
        use crate::base::bytes::Count;
        let before = desen_counting_allocator::held();
        let mut tree = forest(rows);
        tree.style_mut(1).unwrap().flow = super::super::style::Flow::Grid {
            columns: vec![super::super::style::Track::Fr(1.0); 3],
            rows: vec![super::super::style::Track::Fit; 2],
            row_gap: None,
        };
        let mut layout = Layout::new();
        layout.compute(&tree, &Environment::default(), &mut NoText);
        let held = usize::try_from(desen_counting_allocator::held() - before).unwrap();
        let mut seen = crate::base::hash::WordSet::default();
        let least = tree.retained_heap_bytes(Count::Least, &mut seen)
            + layout.retained_heap_bytes(Count::Least, &mut seen);
        seen.clear();
        let most = tree.retained_heap_bytes(Count::Most, &mut seen)
            + layout.retained_heap_bytes(Count::Most, &mut seen);
        assert!(least <= held && held <= most, "actual layout allocation {held} is outside {least}..={most}");
    }

    fn same(fast: &Layout, full: &Layout, capacity: usize) {
        for id in 0..capacity as NodeId {
            assert_eq!(fast.node(id), full.node(id), "layout slot {id}");
        }
    }

    #[test]
    fn quiet_layout_synchronization_visits_no_unchanged_slots() {
        for rows in [32, 256, 2_048] {
            let tree = forest(rows);
            let env = Environment::default();
            let mut fast = Layout::new();
            let mut full = Layout { full_sync: true, ..Layout::new() };
            assert!(full.full_sync);
            assert_eq!(fast.compute(&tree, &env, &mut NoText), full.compute(&tree, &env, &mut NoText));
            take_sync_work();
            let report = fast.compute(&tree, &env, &mut NoText);
            let work = take_sync_work();
            // BASE scans the whole arena for generations and revisions.
            assert_eq!(work, [0, 0], "unchanged slot synchronization at scale {rows}");
            check_storage_bounds(rows);
            assert_eq!(report, full.compute(&tree, &env, &mut NoText));
            same(&fast, &full, tree.capacity());
        }
    }

    #[test]
    fn changed_layout_synchronization_visits_only_invalidated_slots() {
        for rows in [32, 256, 2_048] {
            let mut tree = forest(rows);
            let env = Environment::default();
            let mut fast = Layout::new();
            let mut full = Layout { full_sync: true, ..Layout::new() };
            fast.compute(&tree, &env, &mut NoText);
            full.compute(&tree, &env, &mut NoText);
            tree.style_mut(rows).unwrap().height = SizeValue::px(24.0);
            take_sync_work();
            let report = fast.compute(&tree, &env, &mut NoText);
            let work = take_sync_work();
            // One changed leaf and its root, without a scale-dependent budget.
            assert_eq!(work, [2, 2], "unrelated slots synchronized at scale {rows}");
            check_storage_bounds(rows);
            assert_eq!(report, full.compute(&tree, &env, &mut NoText));
            same(&fast, &full, tree.capacity());

            // Intrinsic reads have their own generation cursor; they must
            // not consume the compute pass's measurement invalidations.
            tree.style_mut(rows).unwrap().height = SizeValue::px(40.0);
            assert_eq!(
                fast.intrinsic_size(&tree, rows, &mut NoText),
                full.intrinsic_size(&tree, rows, &mut NoText)
            );
            assert_eq!(fast.compute(&tree, &env, &mut NoText), full.compute(&tree, &env, &mut NoText));
            same(&fast, &full, tree.capacity());

            tree.remove(rows).unwrap();
            fast.compute(&tree, &env, &mut NoText);
            full.compute(&tree, &env, &mut NoText);
            same(&fast, &full, tree.capacity());
            tree.insert_child(
                0,
                rows,
                Style { width: SizeValue::px(9.0), height: SizeValue::px(11.0), ..Style::DEFAULT },
            )
            .unwrap();
            fast.compute(&tree, &env, &mut NoText);
            full.compute(&tree, &env, &mut NoText);
            same(&fast, &full, tree.capacity());

            let mut clone = tree.clone();
            clone.style_mut(rows).unwrap().height = SizeValue::px(30.0);
            fast.compute(&clone, &env, &mut NoText);
            full.compute(&clone, &env, &mut NoText);
            same(&fast, &full, clone.capacity());
            // Independent, smaller trees must reset old excess slots just
            // as the complete scan does, even when their clocks coincide.
            let small = forest(2);
            fast.compute(&small, &env, &mut NoText);
            full.compute(&small, &env, &mut NoText);
            same(&fast, &full, tree.capacity());
        }
    }
}

#[cfg(test)]
impl Scratch {
    fn retained_heap_bytes(&self, count: crate::base::bytes::Count) -> usize {
        let Scratch {
            info,
            topology_keys,
            topology_identity: _,
            topology_mark: _,
            topology_direction: _,
            topology_virtualize: _,
            flow_list,
            flow_band_parents,
            flow_bands,
            out_list,
            work,
            placed,
            linear_windows,
            computed,
            local_windows,
            computed_marks,
            computed_recording: _,
            groups,
            local_group_ids,
            local_group_sizes,
            anchor_candidates,
            cull_ranges,
            group_parents,
            sticky,
            order,
            stack,
            anchor_stack,
            reveal_path,
            reveal_frames,
            revealed,
            sizes,
            fit_widths,
            baselines,
            reference: _,
        } = self;
        info.capacity() * std::mem::size_of::<Info>()
            + topology_keys.capacity() * std::mem::size_of::<Option<TopologyKey>>()
            + flow_list.capacity() * std::mem::size_of::<NodeId>()
            + flow_band_parents.capacity() * std::mem::size_of::<NodeId>()
            + count.table(flow_bands.capacity(), std::mem::size_of::<(NodeId, FlowBand)>())
            + out_list.capacity() * std::mem::size_of::<NodeId>()
            + work.capacity() * std::mem::size_of::<Item>()
            + placed.capacity() * std::mem::size_of::<Placed>()
            + count.table(linear_windows.capacity(), std::mem::size_of::<(NodeId, LinearWindow)>())
            + linear_windows.values().map(LinearWindow::retained_heap_bytes).sum::<usize>()
            + computed.capacity() * std::mem::size_of::<NodeId>()
            + count.table(local_windows.capacity(), std::mem::size_of::<(NodeId, bool)>())
            + computed_marks.capacity() * std::mem::size_of::<u64>()
            + groups.capacity() * std::mem::size_of::<GroupAvg>()
            + (local_group_ids.capacity() + anchor_candidates.capacity()) * std::mem::size_of::<NodeId>()
            + local_group_sizes.capacity() * std::mem::size_of::<(NodeId, Size)>()
            + cull_ranges.capacity() * std::mem::size_of::<CullRange>()
            + count.table(group_parents.capacity(), std::mem::size_of::<Option<NodeId>>())
            + sticky.capacity() * std::mem::size_of::<NodeId>()
            + order.capacity() * std::mem::size_of::<(f64, u32, NodeId)>()
            + stack.capacity() * std::mem::size_of::<NodeId>()
            + anchor_stack.capacity() * std::mem::size_of::<(NodeId, usize, Point)>()
            + reveal_path.capacity() * std::mem::size_of::<NodeId>()
            + reveal_frames.capacity() * std::mem::size_of::<(NodeId, Rect)>()
            + revealed.capacity() * std::mem::size_of::<NodeId>()
            + sizes.retained_heap_bytes(count)
            + fit_widths.retained_heap_bytes(count)
            + baselines.retained_heap_bytes(count)
    }
}

#[cfg(test)]
mod materialization_tests {
    use super::*;
    use crate::layout::{NoText, SizeValue};

    fn fixed_roots(count: u32) -> LayoutTree {
        let mut tree = LayoutTree::new();
        for id in 0..count {
            tree.insert_root(
                id,
                Style { width: SizeValue::px(20.0), height: SizeValue::px(8.0), ..Style::DEFAULT },
            )
            .unwrap();
        }
        tree
    }

    #[test]
    fn exact_layout_inputs_do_not_materialize_memo_payloads() {
        for count in [32, 256, 2_048] {
            let tree = fixed_roots(count);
            let mut layout = Layout::new();
            let report = layout.compute(&tree, &Environment::default(), &mut NoText);
            assert!(!report.unsettled);
            assert_eq!(layout.memo_materialization(), [0, 0, 0], "unused memo payloads at scale {count}");
            for id in 0..count {
                assert_eq!(layout.node(id).unwrap().frame.size(), Size::new(20.0, 8.0));
            }
        }
    }

    #[test]
    fn completed_layout_drops_memo_payloads_it_no_longer_uses() {
        for count in [32, 256, 2_048] {
            let mut tree = fixed_roots(count);
            tree.style_mut(0).unwrap().height = SizeValue::Fit;
            let mut layout = Layout::new();
            layout.compute(&tree, &Environment::default(), &mut NoText);
            assert!(
                layout.memo_materialization().into_iter().any(|slots| slots > 0),
                "fit must request a real memo input"
            );
            tree.style_mut(0).unwrap().height = SizeValue::px(8.0);
            layout.compute(&tree, &Environment::default(), &mut NoText);
            assert_eq!(
                layout.memo_materialization(),
                [0, 0, 0],
                "old memo payloads retained at scale {count}"
            );
            let before = desen_counting_allocator::held();
            layout.compute(&tree, &Environment::default(), &mut NoText);
            assert_eq!(
                desen_counting_allocator::held(),
                before,
                "quiet exact inputs allocated new cache payloads"
            );
            assert_eq!(layout.memo_materialization(), [0, 0, 0]);
        }
    }
}

#[cfg(test)]
mod group_index_tests {
    use super::*;
    use crate::layout::{NoText, SizeValue};

    fn groups(count: u32, shared: bool) -> LayoutTree {
        let mut tree = LayoutTree::new();
        tree.insert_root(
            0,
            Style {
                width: SizeValue::px(200.0),
                height: SizeValue::px(100.0),
                scroll: Some(Scroll { virtualization: true, ..Scroll::default() }),
                ..Style::DEFAULT
            },
        )
        .unwrap();
        for id in 1..=count {
            tree.insert_child(
                0,
                id,
                Style {
                    width: SizeValue::px(20.0),
                    each_group: Some(if shared { id % 3 } else { id }),
                    ..Style::DEFAULT
                },
            )
            .unwrap();
            tree.insert_child(
                id,
                count + id,
                Style {
                    width: SizeValue::px(20.0),
                    height: SizeValue::px(if shared { f64::from(id % 7 + 1) * 0.1 } else { 8.0 }),
                    ..Style::DEFAULT
                },
            )
            .unwrap();
        }
        tree
    }

    fn check_group_storage_bounds(count: u32) {
        use crate::base::bytes::Count;
        let before = desen_counting_allocator::held();
        let tree = groups(count, false);
        let mut layout = Layout::new();
        layout.compute(&tree, &Environment::default(), &mut NoText);
        let held = usize::try_from(desen_counting_allocator::held() - before).unwrap();
        let mut seen = crate::base::hash::WordSet::default();
        let least = tree.retained_heap_bytes(Count::Least, &mut seen)
            + layout.retained_heap_bytes(Count::Least, &mut seen);
        seen.clear();
        let most = tree.retained_heap_bytes(Count::Most, &mut seen)
            + layout.retained_heap_bytes(Count::Most, &mut seen);
        assert!(least <= held && held <= most, "group/index allocation {held} outside {least}..={most}");
    }

    fn equal(fast: &Layout, full: &Layout, capacity: usize) {
        for id in 0..capacity as NodeId {
            assert_eq!(fast.node(id), full.node(id), "group-average layout slot {id}");
            if let (Some(a), Some(b)) = (fast.node(id), full.node(id)) {
                assert_eq!(
                    [
                        a.frame.x.to_bits(),
                        a.frame.y.to_bits(),
                        a.frame.width.to_bits(),
                        a.frame.height.to_bits()
                    ],
                    [
                        b.frame.x.to_bits(),
                        b.frame.y.to_bits(),
                        b.frame.width.to_bits(),
                        b.frame.height.to_bits()
                    ],
                    "f64 operation order changed at {id}"
                );
            }
        }
    }

    #[test]
    fn virtual_group_averages_scan_a_parent_once_per_solve() {
        for count in [32, 128, 512] {
            let tree = groups(count, false);
            let env = Environment::default();
            let mut fast = Layout::new();
            let mut full = Layout::reference(Reference::Plain);
            take_group_sibling_visits();
            let report = fast.compute(&tree, &env, &mut NoText);
            let visits = take_group_sibling_visits();
            assert_eq!(visits, count as usize, "each group rescanned all siblings at scale {count}");
            assert_eq!(report, full.compute(&tree, &env, &mut NoText));
            equal(&fast, &full, tree.capacity());
            check_group_storage_bounds(count);
        }
        // Preserve canonical f64 additions and evolving real measurements,
        // including groups interleaved in authored sibling order.
        let tree = groups(64, true);
        let mut fast = Layout::new();
        let mut full = Layout::reference(Reference::Plain);
        for _ in 0..3 {
            for id in 1..=64 {
                fast.lay_out(id);
                full.lay_out(id);
            }
            assert_eq!(
                fast.compute(&tree, &Environment::default(), &mut NoText),
                full.compute(&tree, &Environment::default(), &mut NoText)
            );
            equal(&fast, &full, tree.capacity());
        }
    }
}

#[cfg(test)]
mod anchor_path_storage_tests {
    use super::*;
    use crate::layout::{NoText, SizeValue};

    fn list(rows: u32, nested: bool) -> LayoutTree {
        let mut tree = LayoutTree::new();
        tree.insert_root(
            0,
            Style {
                width: SizeValue::px(300.0),
                height: SizeValue::px(200.0),
                scroll: Some(Scroll { virtualization: true, ..Scroll::default() }),
                ..Style::DEFAULT
            },
        )
        .unwrap();
        for row in 0..rows {
            let id = row + 1;
            tree.insert_child(
                0,
                id,
                Style {
                    width: SizeValue::px(300.0),
                    height: SizeValue::px(20.0),
                    each_group: Some(1),
                    ..Style::DEFAULT
                },
            )
            .unwrap();
            if nested {
                tree.insert_child(
                    id,
                    rows + id,
                    Style { width: SizeValue::px(300.0), height: SizeValue::px(20.0), ..Style::DEFAULT },
                )
                .unwrap();
            }
        }
        tree
    }

    #[test]
    fn scroll_anchor_retains_only_its_active_ancestor_path() {
        for rows in [32, 128, 512] {
            for nested in [false, true] {
                let mut tree = list(rows, nested);
                let mut layout = Layout::new();
                let env = Environment { viewport: Size::new(300.0, 200.0), ..Environment::default() };
                assert!(!layout.compute(&tree, &env, &mut NoText).unsettled);
                let first = layout.node(0).unwrap().anchor.unwrap();
                assert_eq!(first.id, if nested { rows + 1 } else { 1 });
                assert_eq!(first.world, Point::ZERO);
                // The genuine retained traversal owner, not a fabricated
                // counter or product budget. BASE first enqueues all rows.
                assert!(
                    layout.scratch.anchor_stack.capacity() < rows as usize / 2,
                    "anchor traversal retains sibling-sized storage for {rows} rows: {}",
                    layout.scratch.anchor_stack.capacity()
                );

                let at = rows / 2;
                let offset = f64::from(at) * 20.0;
                tree.style_mut(0).unwrap().scroll.as_mut().unwrap().offset = Some(Point::new(0.0, offset));
                layout.skip_anchoring(0);
                assert!(!layout.compute(&tree, &env, &mut NoText).unsettled);
                let anchor = layout.node(0).unwrap().anchor.unwrap();
                assert_eq!(anchor.id, if nested { rows + at + 1 } else { at + 1 });
                assert_eq!(anchor.world, Point::new(0.0, offset));
                for row in 0..rows {
                    assert_eq!(
                        layout.node(row + 1).unwrap().frame,
                        Rect::new(0.0, f64::from(row) * 20.0, 300.0, 20.0)
                    );
                }
                assert!(layout.scratch.anchor_stack.capacity() < rows as usize / 2);
            }
        }
    }
}

#[cfg(test)]
mod indexed_window_tests {
    use super::*;
    use crate::layout::{Content, Flow, NoText, ScrollAxis, SizeValue};

    #[derive(Default)]
    struct Text {
        calls: usize,
        changed: Option<NodeId>,
    }
    impl Measure for Text {
        fn max_content_width(&mut self, node: NodeId) -> f64 {
            self.calls += 1;
            if self.changed == Some(node) { 30.0 } else { 20.0 }
        }
        fn height_for_width(&mut self, node: NodeId, _width: f64) -> f64 {
            self.calls += 1;
            if self.changed == Some(node) { 30.0 } else { 20.0 }
        }
        fn min_content_width(&mut self, _node: NodeId) -> f64 {
            0.0
        }
        fn min_content_height(&mut self, _node: NodeId, _width: f64) -> f64 {
            0.0
        }
        fn first_baseline(&mut self, _node: NodeId, _width: f64) -> Option<f64> {
            None
        }
    }

    fn forest(rows: u32, axis: Axis) -> LayoutTree {
        let mut tree = LayoutTree::new();
        tree.insert_root(
            0,
            Style {
                width: SizeValue::px(300.0),
                height: SizeValue::px(200.0),
                flow: match axis {
                    Axis::X => Flow::Horizontal,
                    Axis::Y => Flow::Vertical,
                },
                direction: (axis == Axis::X).then_some(Direction::Rtl),
                scroll: Some(Scroll {
                    axis: match axis {
                        Axis::X => ScrollAxis::Horizontal,
                        Axis::Y => ScrollAxis::Vertical,
                    },
                    offset: Some(Point::ZERO),
                    virtualization: true,
                    ..Scroll::default()
                }),
                ..Style::DEFAULT
            },
        )
        .unwrap();
        for id in 1..=rows {
            tree.insert_child(
                0,
                id,
                Style {
                    width: match axis {
                        Axis::X => SizeValue::Fit,
                        Axis::Y => SizeValue::px(300.0),
                    },
                    height: match axis {
                        Axis::X => SizeValue::px(200.0),
                        Axis::Y => SizeValue::Fit,
                    },
                    content: Content::Text,
                    each_group: Some(1),
                    ..Style::DEFAULT
                },
            )
            .unwrap();
        }
        tree
    }

    fn same(a: &Layout, b: &Layout, tree: &LayoutTree) {
        for id in 0..tree.capacity() as NodeId {
            assert_eq!(a.node(id), b.node(id), "indexed readout slot {id}");
            if let (Some(a), Some(b)) = (a.node(id), b.node(id)) {
                assert_eq!(
                    [
                        a.frame.x.to_bits(),
                        a.frame.y.to_bits(),
                        a.frame.width.to_bits(),
                        a.frame.height.to_bits()
                    ],
                    [
                        b.frame.x.to_bits(),
                        b.frame.y.to_bits(),
                        b.frame.width.to_bits(),
                        b.frame.height.to_bits()
                    ],
                    "canonical frame bits at {id}"
                );
            }
        }
    }

    #[test]
    fn indexed_visible_windows_reuse_real_sizes_and_preserve_source_invalidations() {
        for rows in [32, 128, 512] {
            for axis in [Axis::X, Axis::Y] {
                let mut tree = forest(rows, axis);
                let env = Environment { viewport: Size::new(300.0, 200.0), ..Environment::default() };
                let mut fast = Layout::new();
                let mut plain = Layout::reference(Reference::Plain);
                let mut text = Text::default();
                let mut reference = Text::default();
                // Existing public force-layout API produces real measurements
                // for every row. No estimate is admitted as an actual size.
                for id in 1..=rows {
                    fast.lay_out(id);
                    plain.lay_out(id);
                }
                assert_eq!(fast.compute(&tree, &env, &mut text), plain.compute(&tree, &env, &mut reference));
                same(&fast, &plain, &tree);
                assert!(text.calls > 0);
                for offset in [2.0, 4.0] {
                    tree.style_mut(0).unwrap().scroll.as_mut().unwrap().offset = Some(match axis {
                        Axis::X => Point::new(offset, 0.0),
                        Axis::Y => Point::new(0.0, offset),
                    });
                    fast.skip_anchoring(0);
                    plain.skip_anchoring(0);
                    text.calls = 0;
                    let report = fast.compute(&tree, &env, &mut text);
                    // BASE performs real text measurements again at each
                    // visible item; no missing/new API or fake work counter.
                    assert_eq!(text.calls, 0, "repeated actual measurement for {rows} rows / {axis:?}");
                    assert_eq!(report, plain.compute(&tree, &env, &mut reference));
                    same(&fast, &plain, &tree);
                }
                // Exercise kept/reveal while the exact prefix index is still
                // admissible, including the unchanged-source anchor shift.
                fast.lay_out(rows / 2);
                plain.lay_out(rows / 2);
                assert_eq!(fast.compute(&tree, &env, &mut text), plain.compute(&tree, &env, &mut reference));
                same(&fast, &plain, &tree);
                fast.reveal(rows / 2);
                plain.reveal(rows / 2);
                assert_eq!(fast.compute(&tree, &env, &mut text), plain.compute(&tree, &env, &mut reference));
                same(&fast, &plain, &tree);
                text.changed = Some(4);
                reference.changed = Some(4);
                tree.invalidate_measurement(4);
                text.calls = 0;
                assert_eq!(fast.compute(&tree, &env, &mut text), plain.compute(&tree, &env, &mut reference));
                assert!(text.calls > 0, "changed source reused a stale actual measurement");
                same(&fast, &plain, &tree);
                tree.style_mut(0).unwrap().width = SizeValue::px(350.0);
                assert_eq!(fast.compute(&tree, &env, &mut text), plain.compute(&tree, &env, &mut reference));
                same(&fast, &plain, &tree);
                // Own alignment/direction changes and relative offsets retain
                // the exact general solver; overlap is never guessed away.
                tree.style_mut(0).unwrap().direction = Some(Direction::Ltr);
                tree.style_mut(4).unwrap().x = super::super::style::Length::px(1.25);
                tree.style_mut(4).unwrap().y = super::super::style::Length::px(2.375);
                assert_eq!(fast.compute(&tree, &env, &mut text), plain.compute(&tree, &env, &mut reference));
                same(&fast, &plain, &tree);
                let reverse: Vec<_> = tree.children(0).iter().rev().copied().collect();
                tree.reorder_children(0, &reverse).unwrap();
                assert_eq!(fast.compute(&tree, &env, &mut text), plain.compute(&tree, &env, &mut reference));
                same(&fast, &plain, &tree);
                // Keep/reveal/anchor input remains owned by the same API.
                fast.lay_out(rows);
                plain.lay_out(rows);
                fast.reveal(rows);
                plain.reveal(rows);
                assert_eq!(fast.compute(&tree, &env, &mut text), plain.compute(&tree, &env, &mut reference));
                same(&fast, &plain, &tree);
                // Exact authored dimensions also support the ordinary cold
                // index path without requiring a font measurement.
                let mut fixed = LayoutTree::new();
                fixed
                    .insert_root(
                        0,
                        Style {
                            width: SizeValue::px(300.0),
                            height: SizeValue::px(200.0),
                            scroll: Some(Scroll { virtualization: true, ..Scroll::default() }),
                            ..Style::DEFAULT
                        },
                    )
                    .unwrap();
                for id in 1..=rows {
                    fixed
                        .insert_child(
                            0,
                            id,
                            Style {
                                width: SizeValue::px(300.0),
                                height: SizeValue::px(20.0),
                                each_group: Some(1),
                                ..Style::DEFAULT
                            },
                        )
                        .unwrap();
                }
                let mut fixed_layout = Layout::new();
                fixed_layout.compute(&fixed, &env, &mut NoText);
                fixed.style_mut(0).unwrap().scroll.as_mut().unwrap().offset = Some(Point::new(0.0, 40.0));
                fixed_layout.skip_anchoring(0);
                fixed_layout.compute(&fixed, &env, &mut NoText);
                assert_eq!(fixed_layout.node(3).unwrap().frame, Rect::new(0.0, 40.0, 300.0, 20.0));
            }
        }
    }

    #[test]
    fn changed_real_sizes_update_the_retained_window_index_without_rebuilding_unchanged_entries() {
        for rows in [32, 128, 512] {
            for axis in [Axis::X, Axis::Y] {
                let mut tree = forest(rows, axis);
                let env = Environment { viewport: Size::new(300.0, 200.0), ..Environment::default() };
                let mut fast = Layout::new();
                let mut plain = Layout::reference(Reference::Plain);
                let mut text = Text::default();
                let mut reference = Text::default();
                for id in 1..=rows {
                    fast.lay_out(id);
                    plain.lay_out(id);
                }
                assert_eq!(fast.compute(&tree, &env, &mut text), plain.compute(&tree, &env, &mut reference));
                same(&fast, &plain, &tree);
                let changed = rows / 2;
                for grow in [true, false, true] {
                    text.changed = grow.then_some(changed);
                    reference.changed = text.changed;
                    tree.invalidate_measurement(changed);
                    // The real kept item must be measured even outside the window.
                    fast.lay_out(changed);
                    plain.lay_out(changed);
                    super::super::window::take_work();
                    let report = fast.compute(&tree, &env, &mut text);
                    let work = super::super::window::take_work();
                    assert_eq!(report, plain.compute(&tree, &env, &mut reference));
                    assert_eq!(
                        work[0], 0,
                        "one changed source rebuilt unchanged interval entries at {rows}/{axis:?}: {work:?}"
                    );
                    assert!(
                        work[1] > 0 && work[1] <= 8 * (rows.ilog2() as usize + 2),
                        "actual prefix tree work: {work:?}"
                    );
                    assert!(work[2] <= 3, "actual native revision journal emissions: {work:?}");
                    // The index-only stage recorded this residual N loop.
                    // The local-solver stage now removes that actual owner;
                    // its stricter successor requires no full placement loop.
                    assert_eq!(work[3], 0, "a local measurement retained full placement: {work:?}");
                    same(&fast, &plain, &tree);
                    tree.style_mut(0).unwrap().scroll.as_mut().unwrap().offset = Some(match axis {
                        Axis::X => Point::new(2.0, 0.0),
                        Axis::Y => Point::new(0.0, 2.0),
                    });
                    fast.skip_anchoring(0);
                    plain.skip_anchoring(0);
                    assert_eq!(
                        fast.compute(&tree, &env, &mut text),
                        plain.compute(&tree, &env, &mut reference)
                    );
                    same(&fast, &plain, &tree);
                }
            }
        }
    }

    #[test]
    fn one_changed_measurement_reuses_topology_and_only_visits_its_live_window() {
        for rows in [32, 128, 512] {
            for axis in [Axis::X, Axis::Y] {
                let mut tree = forest(rows, axis);
                let env = Environment { viewport: Size::new(300.0, 200.0), ..Environment::default() };
                let (mut fast, mut plain) = (Layout::new(), Layout::reference(Reference::Plain));
                let (mut text, mut reference) = (Text::default(), Text::default());
                for id in 1..=rows {
                    fast.lay_out(id);
                    plain.lay_out(id);
                }
                assert_eq!(fast.compute(&tree, &env, &mut text), plain.compute(&tree, &env, &mut reference));
                same(&fast, &plain, &tree);
                // First retire the deliberately kept N-item initial frontier
                // and its old per-solve memo payloads. Their genuine work is
                // separate from one later local measurement source change.
                for _ in 0..2 {
                    assert_eq!(
                        fast.compute(&tree, &env, &mut text),
                        plain.compute(&tree, &env, &mut reference)
                    );
                    same(&fast, &plain, &tree);
                }
                let changed = rows / 2;
                for grow in [true, false, true] {
                    let mut frontier: std::collections::BTreeSet<_> =
                        (0..=rows).filter(|&id| fast.node(id).is_some_and(|n| n.seen && !n.culled)).collect();
                    frontier.extend([0, changed]);
                    text.changed = grow.then_some(changed);
                    reference.changed = text.changed;
                    tree.invalidate_measurement(changed);
                    fast.lay_out(changed);
                    plain.lay_out(changed);
                    let before_calls = text.calls;
                    begin_solver_owner_observation();
                    super::super::window::take_work();
                    let report = fast.compute(&tree, &env, &mut text);
                    let owners = take_solver_owner_observation();
                    let window = super::super::window::take_work();
                    assert_eq!(report, plain.compute(&tree, &env, &mut reference));
                    same(&fast, &plain, &tree);
                    assert!(text.calls > before_calls, "the invalidated actual item was not measured");
                    frontier
                        .extend((0..=rows).filter(|&id| fast.node(id).is_some_and(|n| n.seen && !n.culled)));
                    assert_eq!(
                        owners.counts[0], 0,
                        "stable topology reinitialized native slots at {rows}/{axis:?}: {owners:?}"
                    );
                    assert_eq!(
                        owners.counts[1], 0,
                        "stable topology walked child relationships at {rows}/{axis:?}: {owners:?}"
                    );
                    assert_eq!(
                        owners.counts[2], 0,
                        "a local measured leaf reread full flow children at {rows}/{axis:?}: {owners:?}"
                    );
                    assert_eq!(window[0], 0, "unchanged interval entries were rebuilt: {window:?}");
                    assert_eq!(window[3], 0, "full placement loop was retained: {window:?}");
                    assert!(
                        owners.node_mutations.iter().all(|id| frontier.contains(id)),
                        "unrelated native readout rows were eagerly rewritten at {rows}/{axis:?}: {owners:?}"
                    );
                    assert!(
                        owners.counts[3] <= frontier.len(),
                        "arrangement exceeded real old/new live+kept frontier: {owners:?}"
                    );
                    // Three existing memo owners may visit only this solve's
                    // actual old/new frontier; N retirement was not hidden
                    // in a selective prefix-only work counter.
                    assert!(
                        owners.counts[5] <= 3 * frontier.len(),
                        "memo payload retirement scanned unrelated owners: {owners:?}"
                    );
                }
            }
        }
    }
}
