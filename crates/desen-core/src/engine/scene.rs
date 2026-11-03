//! The scene: what the frame pipeline reads from the running package and
//! writes back to it (spec 07 §7).
//!
//! The runtime implements [`Scene`]; tests drive the pipeline with small
//! fakes. Each layout pass the pipeline lists the top layer's mounted
//! things in tree pre-order, reads their resolved leaves, lays them out and
//! writes the layout readouts back. Reads can evaluate expressions that call
//! parameterized readouts (`geometry.space.bounds(s)`, `content(s)`,
//! `geometry.space.convert(p, a, b)`), so every call that may evaluate gets
//! the [`Geometry`] of the last layout pass to answer them from (07 §7.2).

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::layout::{self, Layout, LayoutTree, NodeId, Point, Rect, Size, SpaceError, SpaceRef};
pub use crate::runtime::Reports;
use crate::runtime::{BindSource, ResolvedReads};
use crate::schema::Leaf;
use crate::value::{ThingRef, Value};

/// Names one mounting of a thing: the same while the thing stays mounted and
/// never reused afterwards (the runtime's mount serial, 07 §8.3). Layer and
/// part ids and every per-thing state of the engine follow it (09 §3.2
/// item 5).
pub type ThingId = u64;

/// Settled layout inputs and the current presentation phase.
pub struct FrameContext<'a> {
    pub reference: Size,
    pub environment: &'a layout::Environment,
    pub time: f64,
    pub settled: bool,
}

#[cfg(test)]
std::thread_local! {
    static BOUNDS_CALLS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The `Geometry::bounds` calls since the last call.
#[cfg(test)]
pub(super) fn take_bounds_calls() -> usize {
    BOUNDS_CALLS.with(|calls| calls.replace(0))
}

/// Whether two trackers (`Scene::take_touched`) are the same handles'.
pub fn same_tracker(a: Option<&Rc<()>>, b: Option<&Rc<()>>) -> bool {
    matches!((a, b), (Some(a), Some(b)) if Rc::ptr_eq(a, b))
}

/// Whether a scene that reads `now` may be the one last read with `last`:
/// both name the same runtime, or neither names one. A pipeline that reads
/// scenes naming no runtime cannot tell them apart, so their versions say
/// something only while it reads one of them.
pub fn same_scene(now: Option<&Rc<()>>, last: Option<&Rc<()>>) -> bool {
    match (now, last) {
        (None, None) => true,
        (now, last) => same_tracker(now, last),
    }
}

/// A mounted thing as the pipeline sees it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SceneThing {
    pub id: ThingId,
    /// The logical parent, listed before the thing; `None` for a layer root.
    pub parent: Option<ThingId>,
    /// For a copy made by a `structure.each`: a number naming that `each`,
    /// shared by its copies. Copies under a virtualizing scroller are its
    /// virtual items (schema/03 S7).
    pub each: Option<u32>,
}

/// The running package, as the frame pipeline reads and writes it.
pub trait Scene: AsScene {
    /// The actual top mounted layer; independent/fake scenes can have none.
    fn input_root(&self) -> Option<ThingId> {
        None
    }
    fn overlay_root(&self, _thing: ThingId) -> bool {
        false
    }
    fn overlay_trap_default(&mut self, _geometry: &Geometry<'_>, _thing: ThingId) -> Option<bool> {
        None
    }
    fn vector_document(
        &mut self,
        source: &Value,
    ) -> crate::eval::EvalResult<Option<Rc<crate::paint::svg::Document>>> {
        if source.is_none() {
            Ok(None)
        } else {
            Err(crate::eval::EvalError::not_implemented("Native SVG source ownership"))
        }
    }

    fn take_exits(&mut self) -> Vec<crate::motion::exit::Change> {
        Vec::new()
    }
    fn restore_exit(
        &mut self,
        _geometry: &Geometry<'_>,
        _id: ThingId,
        _from: Vec<(Leaf, Value)>,
        _exit: &crate::motion::exit::Exit,
    ) {
    }
    fn motion_error(&mut self, _code: &'static str, _message: &str) {}

    /// Compose intrinsic inputs using this running scene's real allocation
    /// owner. A standalone/fake scene has an independent lifetime.
    fn combine_content(
        &mut self,
        a: layout::Content,
        b: layout::Content,
        previous: Option<&layout::Content>,
    ) -> layout::Content {
        a.combine(b, previous, &crate::base::memory::Memory::default())
    }

    fn finish_image_paint(&mut self, _painted: &[ThingId]) {}
    fn take_image_requests(&mut self) -> Vec<desen_frame::Request> {
        Vec::new()
    }
    fn image_revision(&self) -> u64 {
        0
    }

    fn video(&mut self, _owner: ThingId) -> Option<(u64, u32, u32)> {
        None
    }
    fn has_video(&self, _owner: ThingId) -> bool {
        false
    }

    fn canvas_picture(
        &mut self,
        source: &Value,
        _density: f64,
    ) -> Result<Option<crate::raster::Resolved>, crate::raster::DecodeError> {
        if source.is_none() { Ok(None) } else { Err(crate::raster::DecodeError::Unsupported) }
    }

    fn image(
        &mut self,
        _owner: ThingId,
        _leaf: Leaf,
        source: &Value,
        _density: f64,
    ) -> Result<Option<crate::paint::images::ResolvedImage>, crate::paint::images::DecodeError> {
        if matches!(source, Value::None) {
            Ok(None)
        } else {
            Err(crate::paint::images::DecodeError::Unsupported)
        }
    }

    /// The listed mounting named by a thing-valued leaf.
    fn thing_id(&self, _thing: ThingRef) -> Option<ThingId> {
        None
    }

    /// Replaces `out` with the mounted things of the top layer in tree
    /// pre-order (07 §1): every parent before its children, siblings in
    /// child order. None is deeper than THING_DEPTH (07 §8.7); the pipeline
    /// leaves out a deeper one with its subtree and reports it (R7214).
    fn things(&mut self, out: &mut Vec<SceneThing>);

    /// A thing's resolved leaf (03 §11): the schema default when nothing
    /// sets it or when the thing is not mounted.
    fn leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> Value;

    /// The native M3 selected readout, separate from assignable property leaves.
    fn selected(&mut self, _geometry: &Geometry<'_>, _thing: ThingId) -> bool {
        false
    }

    /// TX13's native range is a readout, never an assignable Leaf.
    fn text_selection_range(
        &mut self,
        _geometry: &Geometry<'_>,
        _thing: ThingId,
    ) -> Option<crate::text::selection::PaintRange> {
        None
    }
    fn set_text_selection_range(
        &mut self,
        _geometry: &Geometry<'_>,
        _thing: ThingId,
        _range: Option<crate::text::selection::Range>,
    ) -> bool {
        false
    }

    /// The resolved value and whether retained input must track it.
    /// A scene without an immutability proof tracks every read.
    fn read_leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> (Value, bool) {
        (self.leaf(geometry, thing, leaf), true)
    }

    /// Value presented to layout/paint. Source reads above stay resolved.
    fn read_presented_leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> (Value, bool) {
        self.read_leaf(geometry, thing, leaf)
    }
    fn resolve_presented_reads(&mut self, thing: ThingId, leaves: &[Leaf]) -> Option<ResolvedReads> {
        self.resolve_read_leaves(thing, leaves)
    }
    fn retain_presented_reads(&self, thing: ThingId, leaves: &mut Vec<Leaf>) {
        self.retain_read_leaves(thing, leaves);
    }

    /// Immutable native input captured before this source mounting closes.
    fn native_values_enabled(&self, _thing: ThingId) -> bool {
        false
    }
    fn navigation_snapshot_owner(&self, _thing: ThingId) -> bool {
        false
    }
    fn capture_native_values(
        &mut self,
        _geometry: &Geometry<'_>,
        _thing: ThingId,
        _bindings: &[(Leaf, Option<Value>)],
        _previous: Option<&crate::runtime::native_values::NativeValues>,
        _painted: crate::runtime::native_values::NativeGeometry,
    ) -> Option<Rc<crate::runtime::native_values::NativeValues>> {
        None
    }

    /// The painted frame, independent of settled layout and readouts.
    fn painted_frame(
        &mut self,
        _geometry: &Geometry<'_>,
        _thing: ThingId,
        frame: Rect,
        _context: FrameContext<'_>,
    ) -> Rect {
        frame
    }

    /// Native destination presentation never writes authored/settled geometry.
    fn navigation_projection(&mut self, _thing: ThingId, frame: Rect, _rtl: bool, _now: f64) -> (Rect, f64) {
        (frame, 1.0)
    }
    fn navigation_covered(&self, _thing: ThingId) -> bool {
        false
    }
    fn navigation_visible(&mut self, _geometry: &Geometry<'_>, _thing: ThingId) -> bool {
        true
    }

    /// Whether this mounted thing's frame or transform has running presentation motion.
    fn physical_in_motion(&self, _thing: ThingId) -> bool {
        false
    }

    /// Whether a presentation transform itself is moving, separately from the frame box.
    fn transform_in_motion(&self, _thing: ThingId) -> bool {
        false
    }

    /// Writes an engine-maintained readout of a thing (07 §7.2); returns
    /// whether its value changed.
    fn set_readout(&mut self, geometry: &Geometry<'_>, thing: ThingId, path: &str, value: Value) -> bool;

    /// Laid-out geometry changed: every value that read a layout readout
    /// computes again on its next read (07 §7.2 item 4). Returns whether a
    /// `logic.when` test or a maintenance input read the geometry, so a
    /// layout task must settle it (07 §7.3).
    fn layout_changed(&mut self, geometry: &Geometry<'_>) -> bool;

    /// Initial presentation follows the pipeline's real visible window.
    fn prepare_appearances(&mut self, _geometry: &Geometry<'_>, _things: &[ThingId]) {}
    fn appearance_painted(&mut self, _thing: ThingId) {}

    /// Finalizes source-owned initial layout baselines at convergence.
    /// True means the ordinary remaining-pass loop must validate changed inputs.
    fn layout_settled(&mut self, _geometry: &Geometry<'_>) -> bool {
        false
    }

    /// An existing laid-out thing changed its real border box in its
    /// parent's space. Returns whether its update needs a layout task.
    fn layout_updated(&mut self, _thing: ThingId) -> bool {
        false
    }

    /// Visits the exact native target owners of border-box update handlers.
    /// False means unknown: the caller keeps the complete reference route.
    fn layout_update_targets(&mut self, _visit: &mut dyn FnMut(ThingId)) -> bool {
        false
    }

    /// The last pass changed a thing's on-screen state (07 §7.2–3).
    /// Returns whether its lifecycle event needs a layout task.
    fn set_on_screen(&mut self, _thing: ThingId, _shown: bool) -> bool {
        false
    }

    /// A parameterized readout's source changed independently of layout.
    fn readout_changed(&mut self, _path: &str) {}

    /// A number that changes whenever a leaf may read differently; `None`
    /// when the scene cannot tell, so the pipeline reads it every frame.
    /// Two scenes' numbers say nothing about each other (`read_tracker`).
    fn version(&self) -> Option<u64> {
        None
    }

    /// Which runtime's values the scene reads now, as `take_touched`
    /// returns it, without taking any report; `None` when it cannot tell.
    fn read_tracker(&self) -> Option<Rc<()>> {
        None
    }

    /// Whether every leaf of `thing` the pipeline read before would read
    /// the same now. `false` when the scene cannot tell.
    fn unchanged(&self, _thing: ThingId) -> bool {
        false
    }

    /// A mark of the scene's present for [`Scene::unchanged_since`];
    /// `None` when the scene cannot tell.
    fn mark(&self) -> Option<u64> {
        None
    }

    /// Whether `things` lists now what it listed at `mark`. `false` when
    /// the scene cannot tell.
    fn structure_unchanged_since(&self, _mark: u64) -> bool {
        false
    }

    /// Whether every leaf of `thing` reads now what it read at `mark`, even
    /// when others read it in between. `false` when the scene cannot tell.
    fn unchanged_since(&self, _thing: ThingId, _mark: u64) -> bool {
        false
    }

    /// Whether the leaves read by one consumer kept their values since `mark`.
    /// Other consumers' reads must not invalidate that consumer's retained input.
    fn unchanged_leaves_since(&self, thing: ThingId, _leaves: &[Leaf], mark: u64) -> bool {
        self.unchanged_since(thing, mark)
    }

    /// Optional handles prepared after a consumer resolved its retained inputs.
    fn resolve_read_leaves(&mut self, _thing: ThingId, _leaves: &[Leaf]) -> Option<ResolvedReads> {
        None
    }

    /// Replaces `out` with every listed thing some of whose resolved
    /// handles (`resolve_read_leaves`) may read differently since the
    /// consumer's last call, and returns which handles it reports for.
    /// Handles of a thing it leaves out keep their values, so they need no
    /// check; a thing it names may still read as before. `None` when the
    /// scene cannot tell.
    /// The tracker it returns stays valid while held, so no other
    /// handles can be mistaken for them.
    fn take_touched(&mut self, _reports: &Reports, out: &mut Vec<ThingId>) -> Option<Rc<()>> {
        out.clear();
        None
    }

    /// A retained handle set stays valid only in the scene that prepared it.
    fn resolved_reads_unchanged_since(&self, _thing: ThingId, _reads: &ResolvedReads, _mark: u64) -> bool {
        false
    }

    /// The leaves whose path starts with `prefix` that some line of
    /// `thing` may set; each other such leaf that is not a bind leaf reads
    /// its schema default. `None` when the scene cannot tell.
    fn assigned(&self, _thing: ThingId, _prefix: &str) -> Option<Vec<Leaf>> {
        None
    }

    /// Keeps the leaves whose results this consumer must validate later.
    /// Without stronger evidence, only unassigned non-bind defaults are fixed.
    fn retain_read_leaves(&self, thing: ThingId, leaves: &mut Vec<Leaf>) {
        if let Some(assigned) = self.assigned(thing, "") {
            leaves.retain(|leaf| leaf.is_bind() || assigned.contains(leaf));
        }
    }

    /// Where a bind leaf of `thing` takes its value from (schema/00 §9.2).
    /// A scene without lines leaves every bind leaf uncontrolled.
    fn bind_source(&mut self, _geometry: &Geometry<'_>, _thing: ThingId, _leaf: Leaf) -> BindSource {
        BindSource::Uncontrolled
    }
}

/// A view of any scene, sized or not, as `dyn Scene`.
pub trait AsScene {
    fn as_scene(&mut self) -> &mut dyn Scene;
}

impl<S: Scene> AsScene for S {
    fn as_scene(&mut self) -> &mut dyn Scene {
        self
    }
}

/// `desen::SpaceRef` with things named by [`ThingId`] (schema/01 G13).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Space {
    Screen,
    Viewport,
    World,
    Local,
    Thing(ThingId),
}

/// Why a space readout has no value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GeometryError {
    /// The thing is not mounted or was never laid out (R7011).
    NotLaidOut(ThingId),
    /// The transform chain is singular.
    Singular,
}

/// The engine's pointer and caret, for the readouts that report them.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Live {
    /// The pointer in viewport px while it is in the window.
    pub pointer: Option<Point>,
    /// Its movement at the last move, in viewport px.
    pub pointer_delta: Point,
    /// The focused input's caret box in its local px.
    pub caret: Option<(ThingId, Rect)>,
    /// At most two touch selection circles from the last paint.
    pub(super) text_handles: [Option<super::text_handles::TextHandle>; 2],
    /// The touch caret's last painted vertical segment; it has no circle.
    pub(super) text_caret: Option<super::text_handles::TextCaret>,
}

/// The settled geometry of the last layout pass (07 §7.2).
/// Only an actual differing painted box retains an extra matrix and bounds.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PaintedBox {
    pub matrix: layout::Matrix,
    pub local: Rect,
    pub bounds: Rect,
    pub scroll: Option<crate::paint::Scroll>,
}

#[derive(Debug, Clone, Copy)]
pub struct Geometry<'a> {
    tree: &'a LayoutTree,
    layout: &'a Layout,
    painted: Option<&'a BTreeMap<NodeId, PaintedBox>>,
    ghosts: Option<&'a super::ghost::Ghosts>,
    nodes: &'a BTreeMap<ThingId, NodeId>,
    /// The parents of the listed things, laid out or not.
    parents: &'a BTreeMap<ThingId, ThingId>,
    live: Live,
}

/// The last settled geometry of a covered destination. Its things share
/// one snapshot until their destination becomes visible again or unmounts.
#[derive(Debug)]
pub(crate) struct GeometrySnapshot {
    tree: LayoutTree,
    layout: Layout,
    nodes: BTreeMap<ThingId, NodeId>,
    parents: BTreeMap<ThingId, ThingId>,
}

impl GeometrySnapshot {
    pub(crate) fn geometry(&self, current: &Geometry<'_>) -> Geometry<'_> {
        Geometry::new(&self.tree, &self.layout, &self.nodes, &self.parents, current.live)
    }
}

/// Settled geometry for one authored pagination trigger. `visible` and
/// `bounds` use the same local scroller space, including its child's zoom.
#[derive(Debug, Clone, Copy)]
pub(crate) struct PaginationGeometry {
    pub scroller: Option<ThingId>,
    pub bounds: Rect,
    pub visible: Rect,
    pub offset: Point,
    pub size: layout::Size,
    pub horizontal: bool,
}

impl<'a> Geometry<'a> {
    pub(crate) fn pagination(&self, thing: ThingId) -> Option<PaginationGeometry> {
        let node = self.node(thing).ok()?;
        if !self.layout.node(node).is_some_and(|laid| laid.seen) {
            return None;
        }
        let mut ancestor = Some(node);
        let mut scroller = None;
        // Effective visibility follows every ancestor, including a fixed
        // thing's logical ancestors; scroll selection includes the thing.
        while let Some(at) = ancestor {
            let style = self.tree.style(at)?;
            if !style.visible {
                return None;
            }
            if scroller.is_none() && style.scroll.is_some() {
                scroller = Some(at);
            }
            ancestor = self.tree.parent(at);
        }
        if let Some(at) = scroller {
            let laid = self.layout.node(at)?;
            let state = laid.scroll?;
            let mut id = thing;
            while self.node(id).ok() != Some(at) {
                id = *self.parents.get(&id)?;
            }
            let visible = Rect::new(0.0, 0.0, laid.frame.width, laid.frame.height);
            let bounds = self.bounds(thing, Space::Thing(id)).ok()?;
            let horizontal = self.tree.style(at)?.scroll?.axis == layout::ScrollAxis::Horizontal;
            Some(PaginationGeometry {
                scroller: Some(id),
                bounds,
                visible,
                offset: state.offset,
                size: layout::Size::new(visible.width / state.zoom, visible.height / state.zoom),
                horizontal,
            })
        } else {
            let viewport = self.layout.environment().viewport;
            Some(PaginationGeometry {
                scroller: None,
                bounds: self.bounds(thing, Space::Viewport).ok()?,
                visible: Rect::new(0.0, 0.0, viewport.width, viewport.height),
                offset: Point::ZERO,
                size: viewport,
                horizontal: false,
            })
        }
    }

    pub(crate) fn contains(&self, thing: ThingId) -> bool {
        !self.ghosts.is_some_and(|ghosts| ghosts.detached(thing))
            && (self.nodes.contains_key(&thing) || self.parents.contains_key(&thing))
    }

    pub(crate) fn listed(&self) -> impl Iterator<Item = ThingId> + '_ {
        self.nodes
            .keys()
            .chain(self.parents.keys())
            .copied()
            .filter(|thing| !self.ghosts.is_some_and(|ghosts| ghosts.detached(*thing)))
    }

    pub(crate) fn snapshot(&self) -> GeometrySnapshot {
        GeometrySnapshot {
            tree: self.tree.clone(),
            layout: self.layout.readout_snapshot(),
            nodes: self.nodes.clone(),
            parents: self.parents.clone(),
        }
    }
    pub(crate) fn new(
        tree: &'a LayoutTree,
        layout: &'a Layout,
        nodes: &'a BTreeMap<ThingId, NodeId>,
        parents: &'a BTreeMap<ThingId, ThingId>,
        live: Live,
    ) -> Self {
        Geometry { tree, layout, nodes, parents, live, painted: None, ghosts: None }
    }

    pub(crate) fn with_ghosts(mut self, ghosts: &'a super::ghost::Ghosts) -> Self {
        self.ghosts = Some(ghosts);
        self
    }

    /// Payloads and physical consumers use the last painted chain. Ordinary
    /// geometry and pointer readouts keep their settled conversion (06 §4.2).
    pub(crate) fn with_painted(mut self, painted: &'a BTreeMap<NodeId, PaintedBox>) -> Self {
        self.painted = Some(painted);
        self
    }

    fn painted_local(
        &self,
        reader: ThingId,
        node: NodeId,
        space: Space,
    ) -> Result<layout::Matrix, GeometryError> {
        if let Some(painted) = self.painted.and_then(|boxes| boxes.get(&node)) {
            return Ok(painted.matrix);
        }
        self.layout.local_to_viewport(self.tree, node).map_err(|error| self.error(error, reader, &[space]))
    }

    fn painted_space(&self, reader: ThingId, space: Space) -> Result<layout::Matrix, GeometryError> {
        let node = self.node(reader)?;
        let resolved = self.space(space)?;
        let result = match resolved {
            SpaceRef::Thing(node) => {
                if !self.layout.has_geometry(self.tree, node) {
                    return Err(self.error(SpaceError::NotLaidOut(node), reader, &[space]));
                }
                return self.painted_local(reader, node, space);
            }
            SpaceRef::Space(layout::Space::Local) => return self.painted_local(reader, node, space),
            SpaceRef::Space(layout::Space::World) => {
                let mut at = Some(node);
                while let Some(node) = at {
                    if let Some(scroll) = self
                        .painted
                        .and_then(|boxes| boxes.get(&node))
                        .and_then(|painted| painted.scroll)
                        .or_else(|| {
                            self.layout.node(node).and_then(|laid| laid.scroll).map(|scroll| {
                                crate::paint::Scroll {
                                    offset: crate::paint::Point64::new(scroll.offset.x, scroll.offset.y),
                                    zoom: scroll.zoom,
                                }
                            })
                        })
                    {
                        let content = layout::Matrix::scale(scroll.zoom, scroll.zoom)
                            .then_apply(&layout::Matrix::translate(-scroll.offset.x, -scroll.offset.y));
                        return Ok(self.painted_local(reader, node, space)?.then_apply(&content));
                    }
                    at = self.tree.parent(node);
                }
                return Ok(layout::Matrix::IDENTITY);
            }
            _ => self.layout.space_to_viewport(self.tree, node, resolved),
        };
        result.map_err(|error| self.error(error, reader, &[space]))
    }

    fn painted_conversion(
        &self,
        reader: ThingId,
        from: Space,
        to: Space,
    ) -> Result<layout::Matrix, GeometryError> {
        if self.painted.is_none_or(BTreeMap::is_empty) {
            let node = self.node(reader)?;
            return self
                .layout
                .conversion(self.tree, node, self.space(from)?, self.space(to)?)
                .map_err(|error| self.error(error, reader, &[from, to]));
        }
        let from = self.painted_space(reader, from)?;
        let to = self.painted_space(reader, to)?.inverse().ok_or(GeometryError::Singular)?;
        Ok(to.then_apply(&from))
    }

    pub(crate) fn painted_point(
        &self,
        reader: ThingId,
        point: Point,
        from: Space,
        to: Space,
    ) -> Result<Point, GeometryError> {
        self.painted_conversion(reader, from, to)?.apply(point).ok_or(GeometryError::Singular)
    }

    pub(crate) fn painted_vector(
        &self,
        reader: ThingId,
        point: Point,
        from: Space,
        to: Space,
    ) -> Result<Point, GeometryError> {
        let m = self.painted_conversion(reader, from, to)?.0;
        let point = Point::new(m[0] * point.x + m[1] * point.y, m[3] * point.x + m[4] * point.y);
        if point.x.is_finite() && point.y.is_finite() { Ok(point) } else { Err(GeometryError::Singular) }
    }

    pub(crate) fn painted_rect(
        &self,
        reader: ThingId,
        rect: Rect,
        from: Space,
        to: Space,
    ) -> Result<Rect, GeometryError> {
        self.painted_conversion(reader, from, to)?.apply_rect(&rect).ok_or(GeometryError::Singular)
    }

    pub(crate) fn painted_local_bounds(&self, thing: ThingId) -> Result<Rect, GeometryError> {
        let node = self.node(thing)?;
        match self.painted.and_then(|boxes| boxes.get(&node)) {
            Some(painted) => Ok(Rect::new(0.0, 0.0, painted.local.width, painted.local.height)),
            None => self.bounds(thing, Space::Local),
        }
    }

    /// `interaction.pointer.position(space)` read on `reader`: `None` while
    /// the pointer is outside the window (06 §4.13 item 5).
    pub fn pointer_position(&self, reader: ThingId, space: Space) -> Option<Result<Point, GeometryError>> {
        let p = self.live.pointer?;
        Some(self.convert_point(reader, p, Space::Viewport, space))
    }

    /// `interaction.pointer.delta(space)` read on `reader`: the last move
    /// as a vector in `space` (06 §4.2 item 5).
    pub fn pointer_delta(&self, reader: ThingId, space: Space) -> Result<Point, GeometryError> {
        let Some(to) = self.live.pointer else { return Ok(Point::ZERO) };
        let d = self.live.pointer_delta;
        let from = Point::new(to.x - d.x, to.y - d.y);
        let a = self.convert_point(reader, from, Space::Viewport, space)?;
        let b = self.convert_point(reader, to, Space::Viewport, space)?;
        Ok(Point::new(b.x - a.x, b.y - a.y))
    }

    /// `input.caret.bounds(space)` read on `thing`: `None` unless it is the
    /// focused input.
    pub fn caret_bounds(&self, thing: ThingId, space: Space) -> Option<Result<Rect, GeometryError>> {
        let (input, rect) = self.live.caret.filter(|(t, _)| *t == thing)?;
        Some(self.convert_rect(input, rect, Space::Local, space))
    }

    fn node(&self, thing: ThingId) -> Result<NodeId, GeometryError> {
        if self.ghosts.is_some_and(|ghosts| ghosts.detached(thing)) {
            return Err(GeometryError::NotLaidOut(thing));
        }
        self.nodes
            .get(&thing)
            .copied()
            .filter(|&node| self.tree.contains(node))
            .ok_or(GeometryError::NotLaidOut(thing))
    }

    fn space(&self, space: Space) -> Result<SpaceRef, GeometryError> {
        Ok(match space {
            Space::Screen => SpaceRef::Space(layout::Space::Screen),
            Space::Viewport => SpaceRef::Space(layout::Space::Viewport),
            Space::World => SpaceRef::Space(layout::Space::World),
            Space::Local => SpaceRef::Space(layout::Space::Local),
            Space::Thing(thing) => SpaceRef::Thing(self.node(thing)?),
        })
    }

    /// Names the thing behind a layout error: the reader, or the thing a
    /// space argument names.
    fn error(&self, error: SpaceError, reader: ThingId, spaces: &[Space]) -> GeometryError {
        match error {
            SpaceError::Singular => GeometryError::Singular,
            SpaceError::NotLaidOut(node) => {
                let named = spaces.iter().find_map(|space| match space {
                    Space::Thing(thing) if self.nodes.get(thing) == Some(&node) => Some(*thing),
                    _ => None,
                });
                GeometryError::NotLaidOut(named.unwrap_or(reader))
            }
        }
    }

    /// Whether the thing has a usable local space: laid out at least once,
    /// or placed as a culled virtual item.
    pub fn laid_out(&self, thing: ThingId) -> bool {
        self.node(thing).is_ok_and(|node| self.layout.has_geometry(self.tree, node))
    }

    /// `geometry.space.bounds(space)` read on `thing`. A mounted thing that
    /// was never laid out is a zero-size rect at its parent's content box
    /// origin, or at the viewport origin when it is `fixed` (schema/00
    /// §10.7): the layout places it so when it is in the layout tree, and
    /// its nearest listed ancestor with a layout does when it is not.
    pub fn bounds(&self, thing: ThingId, space: Space) -> Result<Rect, GeometryError> {
        #[cfg(test)]
        BOUNDS_CALLS.with(|calls| calls.set(calls.get() + 1));
        if self.ghosts.is_some_and(|ghosts| ghosts.detached(thing)) {
            return Err(GeometryError::NotLaidOut(thing));
        }
        if let Ok(node) = self.node(thing) {
            let space_ref = self.space(space)?;
            return self
                .layout
                .bounds(self.tree, node, space_ref)
                .map_err(|e| self.error(e, thing, &[space]));
        }
        match self.parents.get(&thing) {
            Some(&parent) => self.at_child_origin(thing, parent, space),
            None => self.at_viewport_origin(space),
        }
    }

    /// The `bounds` of a mounted thing that is not listed yet, never laid
    /// out (schema/00 §10.7): a zero-size rect at the content box origin of
    /// `parent`, its nearest listed ancestor, or at the viewport origin
    /// for a thing with none, which is in a new tree's root.
    pub fn unlisted(&self, parent: Option<ThingId>, space: Space) -> Result<Rect, GeometryError> {
        match parent {
            Some(parent) => self.at_child_origin(parent, parent, space),
            None => self.at_viewport_origin(space),
        }
    }

    /// A zero-size rect at the viewport origin, in `space`: the `bounds` of
    /// a new tree's root that was never laid out.
    fn at_viewport_origin(&self, space: Space) -> Result<Rect, GeometryError> {
        match space {
            Space::Thing(thing) => {
                let node = self.node(thing)?;
                let to = self.space(space)?;
                let from = SpaceRef::Space(layout::Space::Viewport);
                let p = self
                    .layout
                    .convert_point(self.tree, node, Point::ZERO, from, to)
                    .map_err(|e| self.error(e, thing, &[space]))?;
                Ok(Rect::new(p.x, p.y, 0.0, 0.0))
            }
            // The viewport origin is the origin of every other space: a new
            // tree has no scroller for `world`.
            _ => Ok(Rect::ZERO),
        }
    }

    /// A zero-size rect where `parent` places a child that has no layout
    /// yet, in `space`; `thing` is the reader.
    fn at_child_origin(&self, thing: ThingId, parent: ThingId, space: Space) -> Result<Rect, GeometryError> {
        let Some((reader, origin, from)) = self.child_origin(parent)? else {
            return self.at_viewport_origin(space);
        };
        if space == Space::Local {
            return Ok(Rect::new(0.0, 0.0, 0.0, 0.0));
        }
        let to = self.space(space)?;
        let p = self
            .layout
            .convert_point(self.tree, reader, origin, from, to)
            .map_err(|e| self.error(e, thing, &[space]))?;
        Ok(Rect::new(p.x, p.y, 0.0, 0.0))
    }

    /// `geometry.space.content(space)` read on `thing`: the content box of
    /// what `bounds` reports. A mounted thing that was never laid out has
    /// the zero-size rect `bounds` gives (schema/00 §10.7).
    pub fn content(&self, thing: ThingId, space: Space) -> Result<Rect, GeometryError> {
        if let Ok(node) = self.node(thing) {
            let space_ref = self.space(space)?;
            return self
                .layout
                .content(self.tree, node, space_ref)
                .map_err(|e| self.error(e, thing, &[space]));
        }
        self.bounds(thing, space)
    }

    /// Where `parent` places a child that has no layout yet: its content box
    /// origin, in the space its children are placed in; for a parent that
    /// has no layout either, where its own parent would place it. `None`
    /// when no ancestor has a layout yet: the tree is new and its root is
    /// at the viewport origin (schema/00 §10.7).
    fn child_origin(&self, parent: ThingId) -> Result<Option<(NodeId, Point, SpaceRef)>, GeometryError> {
        let mut at = parent;
        for _ in 0..=self.nodes.len() {
            if let Ok(node) = self.node(at)
                && self.layout.has_geometry(self.tree, node)
                && let Some(laid) = self.layout.node(node)
            {
                // A scroller places its children in its world space (S2).
                let from = if laid.scroll.is_some() { layout::Space::World } else { layout::Space::Local };
                let origin = Point::new(laid.content_box.x, laid.content_box.y);
                return Ok(Some((node, origin, SpaceRef::Space(from))));
            }
            let Some(&up) = self.parents.get(&at) else { return Ok(None) };
            at = up;
        }
        Err(GeometryError::NotLaidOut(parent))
    }

    /// `geometry.space.convert(point, from, to)` read on `reader`.
    pub fn convert_point(
        &self,
        reader: ThingId,
        point: Point,
        from: Space,
        to: Space,
    ) -> Result<Point, GeometryError> {
        let node = self.node(reader)?;
        let (a, b) = (self.space(from)?, self.space(to)?);
        self.layout
            .convert_point(self.tree, node, point, a, b)
            .map_err(|e| self.error(e, reader, &[from, to]))
    }

    /// A payload delta uses only the transform's linear part (06 §4.2).
    /// Applying translations to two points first would lose precision.
    pub fn convert_vector(
        &self,
        reader: ThingId,
        point: Point,
        from: Space,
        to: Space,
    ) -> Result<Point, GeometryError> {
        let node = self.node(reader)?;
        let (a, b) = (self.space(from)?, self.space(to)?);
        let matrix =
            self.layout.conversion(self.tree, node, a, b).map_err(|e| self.error(e, reader, &[from, to]))?;
        let m = matrix.0;
        let point = Point::new(m[0] * point.x + m[1] * point.y, m[3] * point.x + m[4] * point.y);
        if point.x.is_finite() && point.y.is_finite() { Ok(point) } else { Err(GeometryError::Singular) }
    }

    /// `geometry.space.convert(rect, from, to)` read on `reader`.
    pub fn convert_rect(
        &self,
        reader: ThingId,
        rect: Rect,
        from: Space,
        to: Space,
    ) -> Result<Rect, GeometryError> {
        let node = self.node(reader)?;
        let (a, b) = (self.space(from)?, self.space(to)?);
        self.layout.convert_rect(self.tree, node, rect, a, b).map_err(|e| self.error(e, reader, &[from, to]))
    }
}
