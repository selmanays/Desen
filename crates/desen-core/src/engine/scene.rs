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

use crate::layout::{self, Layout, LayoutTree, NodeId, Point, Rect, SpaceError, SpaceRef};
use crate::runtime::BindSource;
use crate::schema::Leaf;
use crate::value::Value;

/// Names one mounting of a thing: the same while the thing stays mounted and
/// never reused afterwards (the runtime's mount serial, 07 §8.3). Layer and
/// part ids and every per-thing state of the engine follow it (09 §3.2
/// item 5).
pub type ThingId = u64;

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
    /// Replaces `out` with the mounted things of the top layer in tree
    /// pre-order (07 §1): every parent before its children, siblings in
    /// child order. None is deeper than THING_DEPTH (07 §8.7); the pipeline
    /// leaves out a deeper one with its subtree and reports it (R7214).
    fn things(&mut self, out: &mut Vec<SceneThing>);

    /// A thing's resolved leaf (03 §11): None when nothing
    /// sets it or when the thing is not mounted.
    fn leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> Value;

    /// Report an incomplete capability through the program's diagnostics.
    fn missing(&mut self, _thing: ThingId, _capability: &str, _paths: &[&str]) {}

    fn unsupported(&mut self, _thing: ThingId, _feature: &str) {}

    /// Writes an engine-maintained readout of a thing (07 §7.2); returns
    /// whether its value changed.
    fn set_readout(&mut self, geometry: &Geometry<'_>, thing: ThingId, path: &str, value: Value) -> bool;

    /// Laid-out geometry changed: every value that read a layout readout
    /// computes again on its next read (07 §7.2 item 4). Returns whether a
    /// `logic.when` test or a maintenance input read the geometry, so a
    /// layout task must settle it (07 §7.3).
    fn layout_changed(&mut self, geometry: &Geometry<'_>) -> bool;

    /// A number that changes whenever a leaf may read differently; `None`
    /// when the scene cannot tell, so the pipeline reads it every frame.
    fn version(&self) -> Option<u64> {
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

    /// Whether every leaf of `thing` reads now what it read at `mark`, even
    /// when others read it in between. `false` when the scene cannot tell.
    fn unchanged_since(&self, _thing: ThingId, _mark: u64) -> bool {
        false
    }

    /// The leaves whose path starts with `prefix` that some line of
    /// `thing` may set; each other such leaf that is not a bind leaf reads
    /// `Value::None`. `None` when the scene cannot tell.
    fn assigned(&self, _thing: ThingId, _prefix: &str) -> Option<Vec<Leaf>> {
        None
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
    /// The endpoints of its last dispatched move, in viewport px.
    pub pointer_delta: Option<(Point, Point)>,
    /// The focused input's caret box in its local px.
    pub caret: Option<(ThingId, Rect)>,
}

/// Membership in the input controller's current observed state. Empty
/// membership means false, including for a newly mounted thing.
#[derive(Debug, Clone, Default)]
pub(super) struct Observed {
    pub globals: BTreeMap<&'static str, Value>,
    pub hovered: Vec<ThingId>,
    pub captured: Vec<ThingId>,
    pub pressed: Vec<ThingId>,
    pub focus_within: Vec<ThingId>,
    pub focus_visible: Option<ThingId>,
    pub editing: Option<ThingId>,
}

impl Observed {
    fn readout(&self, thing: Option<ThingId>, path: &str) -> Option<Value> {
        let member = |members: &[ThingId]| thing.is_some_and(|t| members.contains(&t));
        let active = |target: Option<ThingId>| thing.is_some() && target == thing;
        let value = match path {
            "interaction.pointer.hovered" => member(&self.hovered),
            "interaction.pointer.captured" => member(&self.captured),
            "interaction.pointer.pressed" => member(&self.pressed),
            "interaction.focus.focus-within" => member(&self.focus_within),
            "interaction.focus.focus-visible" => active(self.focus_visible),
            "content.text.editing" => active(self.editing),
            _ => return None,
        };
        Some(Value::Boolean(value))
    }
}

/// The settled geometry of the last layout pass (07 §7.2).
#[derive(Debug, Clone, Copy)]
pub struct Geometry<'a> {
    tree: &'a LayoutTree,
    layout: &'a Layout,
    nodes: &'a BTreeMap<ThingId, NodeId>,
    observed: &'a Observed,
    live: Live,
}

impl<'a> Geometry<'a> {
    pub(super) fn new(
        tree: &'a LayoutTree,
        layout: &'a Layout,
        nodes: &'a BTreeMap<ThingId, NodeId>,
        observed: &'a Observed,
        live: Live,
    ) -> Self {
        Geometry { tree, layout, nodes, observed, live }
    }

    pub(super) fn readout(&self, thing: Option<ThingId>, path: &str) -> Option<Value> {
        self.observed.readout(thing, path)
    }

    pub(super) fn global_readout(&self, path: &str) -> Option<Value> {
        self.observed.globals.get(path).cloned()
    }

    pub(super) fn with_live(self, live: Live) -> Self {
        Self { live, ..self }
    }

    /// `interaction.pointer.position(space)` read on `reader`: `None` while
    /// the pointer is outside the window (06 §4.13 item 5).
    pub fn pointer_position(
        &self,
        reader: Option<ThingId>,
        space: Space,
    ) -> Option<Result<Point, GeometryError>> {
        let p = self.live.pointer?;
        if space == Space::Viewport {
            return Some(Ok(p));
        }
        let reader = reader.filter(|&id| self.laid_out(id))?;
        Some(self.convert_point(reader, p, Space::Viewport, space))
    }

    /// `interaction.pointer.delta(space)` read on `reader`: the last move
    /// as a vector in `space` (06 §4.2 item 5).
    pub fn pointer_delta(
        &self,
        reader: Option<ThingId>,
        space: Space,
    ) -> Option<Result<Point, GeometryError>> {
        let Some((from, to)) = self.live.pointer_delta else { return Some(Ok(Point::ZERO)) };
        let d = Point::new(to.x - from.x, to.y - from.y);
        if from == to || space == Space::Viewport {
            return Some(Ok(d));
        }
        let reader = reader.filter(|&id| self.laid_out(id))?;
        let result = self.convert_point(reader, from, Space::Viewport, space).and_then(|a| {
            self.convert_point(reader, to, Space::Viewport, space).map(|b| Point::new(b.x - a.x, b.y - a.y))
        });
        Some(result)
    }

    /// `input.caret.bounds(space)` read on `thing`: `None` unless it is the
    /// focused input.
    pub fn caret_bounds(&self, thing: ThingId, space: Space) -> Option<Result<Rect, GeometryError>> {
        let (input, rect) = self.live.caret.filter(|(t, _)| *t == thing)?;
        Some(self.convert_rect(input, rect, Space::Local, space))
    }

    fn node(&self, thing: ThingId) -> Result<NodeId, GeometryError> {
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

    /// The settled border box. The caller must distinguish an unmeasured
    /// reader from an invalid thing used as a space argument.
    pub fn bounds(&self, thing: ThingId, space: Space) -> Result<Rect, GeometryError> {
        if !self.laid_out(thing) {
            return Err(GeometryError::NotLaidOut(thing));
        }
        let node = self.node(thing)?;
        let space_ref = self.space(space)?;
        self.layout.bounds(self.tree, node, space_ref).map_err(|e| self.error(e, thing, &[space]))
    }

    /// The settled content box of a measured thing.
    pub fn content(&self, thing: ThingId, space: Space) -> Result<Rect, GeometryError> {
        if !self.laid_out(thing) {
            return Err(GeometryError::NotLaidOut(thing));
        }
        let node = self.node(thing)?;
        let space_ref = self.space(space)?;
        self.layout.content(self.tree, node, space_ref).map_err(|e| self.error(e, thing, &[space]))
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
