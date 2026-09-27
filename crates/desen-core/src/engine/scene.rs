//! The scene: what the frame pipeline reads from the running package and
//! writes back to it (spec 07 §7).
//!
//! The runtime implements [`Scene`]; tests drive the pipeline with small
//! fakes. Each layout pass the pipeline lists the top layer's mounted
//! things in tree pre-order, reads their resolved leaves, lays them out and
//! writes the layout readouts back. Reads can evaluate expressions that call
//! parameterized readouts (`geometry.space.bounds(s)`,
//! `geometry.space.convert(p, a, b)`), so every call that may evaluate gets
//! the [`Geometry`] of the last layout pass to answer them from (07 §7.2).

use std::collections::BTreeMap;

use crate::layout::{self, Layout, LayoutTree, NodeId, Point, Rect, SpaceError, SpaceRef};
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
pub trait Scene {
    /// Replaces `out` with the mounted things of the top layer in tree
    /// pre-order (07 §1): every parent before its children, siblings in
    /// child order.
    fn things(&mut self, out: &mut Vec<SceneThing>);

    /// A thing's resolved leaf (03 §11): the schema default when nothing
    /// sets it, when the path is unknown or when the thing is not mounted.
    fn leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, path: &str) -> Value;

    /// Writes an engine-maintained readout of a thing (07 §7.2); returns
    /// whether its value changed.
    fn set_readout(&mut self, geometry: &Geometry<'_>, thing: ThingId, path: &str, value: Value) -> bool;

    /// Laid-out geometry changed: every value that read a layout readout
    /// computes again on its next read (07 §7.2 item 4).
    fn layout_changed(&mut self);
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

/// The settled geometry of the last layout pass (07 §7.2).
#[derive(Debug, Clone, Copy)]
pub struct Geometry<'a> {
    tree: &'a LayoutTree,
    layout: &'a Layout,
    nodes: &'a BTreeMap<ThingId, NodeId>,
}

impl<'a> Geometry<'a> {
    pub(crate) fn new(
        tree: &'a LayoutTree,
        layout: &'a Layout,
        nodes: &'a BTreeMap<ThingId, NodeId>,
    ) -> Self {
        Geometry { tree, layout, nodes }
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

    /// `geometry.space.bounds(space)` read on `thing`.
    pub fn bounds(&self, thing: ThingId, space: Space) -> Result<Rect, GeometryError> {
        let node = self.node(thing)?;
        let space_ref = self.space(space)?;
        self.layout.bounds(self.tree, node, space_ref).map_err(|e| self.error(e, thing, &[space]))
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
