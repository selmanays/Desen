//! Coordinate spaces (G13; spec 06 §4.2) and the `geometry.space.bounds`,
//! `geometry.space.content` and `geometry.space.convert` readouts over
//! settled geometry.
//!
//! - `viewport`: logical px of the window, origin top-left (G1).
//! - `screen`: device px of the window: viewport coordinates × density.
//! - `local` (and a thing value): the thing's border box inside its own
//!   transform, origin top-left; for a readout, the thing it is read on.
//! - `world`: the content space of the nearest ancestor-or-self scroller of
//!   the thing the readout is read on, in unzoomed content px whose origin is
//!   the scroller box's top-left at offset 0 (S2): a scroller-local point `p`
//!   shows world point `offset + p ÷ zoom`. With no scroller it is the
//!   viewport.

use super::engine::{Layout, content_box, physical_pads};
use super::geom::{Matrix, Point, Rect};
use super::style::{Direction, PositionMode, Style};
use super::tree::{LayoutTree, NodeId};

/// `desen::Space`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Space {
    Screen,
    Viewport,
    World,
    Local,
}

/// `desen::SpaceRef`: a space, or a thing meaning that thing's local space.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceRef {
    Space(Space),
    Thing(NodeId),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SpaceError {
    /// A thing that is detached, missing or has never been laid out (and is
    /// not a culled virtual item): R7011.
    NotLaidOut(NodeId),
    /// The transform chain is singular or projects the value to infinity.
    Singular,
}

impl Layout {
    /// `geometry.space.bounds(space)` read on `id`: its settled border box
    /// in `space`, or the bounding box of its corners when transformed.
    pub fn bounds(&self, tree: &LayoutTree, id: NodeId, space: SpaceRef) -> Result<Rect, SpaceError> {
        let to_viewport = self.local_to_viewport(tree, id)?;
        let into = self.space_to_viewport(tree, id, space)?.inverse().ok_or(SpaceError::Singular)?;
        let size = self.frame_of(tree, id).size();
        let bounds = Rect::from_origin_size(Point::ZERO, size);
        // The validated own-local mapping is identity; a viewport round
        // trip would make the box depend on ancestor zoom rounding.
        if space == SpaceRef::Space(Space::Local) || space == SpaceRef::Thing(id) {
            return Ok(bounds);
        }
        into.then_apply(&to_viewport).apply_rect(&bounds).ok_or(SpaceError::Singular)
    }

    /// `geometry.space.content(space)` read on `id`: its settled content box
    /// (L1) in `space`, or the bounding box of its corners when transformed.
    pub fn content(&self, tree: &LayoutTree, id: NodeId, space: SpaceRef) -> Result<Rect, SpaceError> {
        let to_viewport = self.local_to_viewport(tree, id)?;
        let into = self.space_to_viewport(tree, id, space)?.inverse().ok_or(SpaceError::Singular)?;
        let content = self.content_of(tree, id);
        if space == SpaceRef::Space(Space::Local) || space == SpaceRef::Thing(id) {
            return Ok(content);
        }
        into.then_apply(&to_viewport).apply_rect(&content).ok_or(SpaceError::Singular)
    }

    /// `geometry.space.convert(value, from, to)` read on `reader`, for a
    /// `Point`.
    pub fn convert_point(
        &self,
        tree: &LayoutTree,
        reader: NodeId,
        value: Point,
        from: SpaceRef,
        to: SpaceRef,
    ) -> Result<Point, SpaceError> {
        self.conversion(tree, reader, from, to)?.apply(value).ok_or(SpaceError::Singular)
    }

    /// `geometry.space.convert(value, from, to)` for a `Rect`: the bounding
    /// box of its converted corners.
    pub fn convert_rect(
        &self,
        tree: &LayoutTree,
        reader: NodeId,
        value: Rect,
        from: SpaceRef,
        to: SpaceRef,
    ) -> Result<Rect, SpaceError> {
        self.conversion(tree, reader, from, to)?.apply_rect(&value).ok_or(SpaceError::Singular)
    }

    /// The matrix from `from` to `to` as seen from `reader`.
    pub fn conversion(
        &self,
        tree: &LayoutTree,
        reader: NodeId,
        from: SpaceRef,
        to: SpaceRef,
    ) -> Result<Matrix, SpaceError> {
        let from_m = self.space_to_viewport(tree, reader, from)?;
        let to_m = self.space_to_viewport(tree, reader, to)?.inverse().ok_or(SpaceError::Singular)?;
        Ok(to_m.then_apply(&from_m))
    }

    /// The matrix mapping `space` (resolved for `reader`) to the viewport.
    pub fn space_to_viewport(
        &self,
        tree: &LayoutTree,
        reader: NodeId,
        space: SpaceRef,
    ) -> Result<Matrix, SpaceError> {
        match space {
            SpaceRef::Space(Space::Viewport) => Ok(Matrix::IDENTITY),
            SpaceRef::Space(Space::Screen) => {
                let d = self.env.density;
                Ok(Matrix::scale(1.0 / d, 1.0 / d))
            }
            SpaceRef::Space(Space::Local) => self.local_to_viewport(tree, reader),
            SpaceRef::Space(Space::World) => {
                if !tree.contains(reader) {
                    return Err(SpaceError::NotLaidOut(reader));
                }
                let mut cur = Some(reader);
                while let Some(id) = cur {
                    if let Some(scroll) = self.state(tree, id).and_then(|n| n.scroll) {
                        let local = self.local_to_viewport(tree, id)?;
                        let content = Matrix::scale(scroll.zoom, scroll.zoom)
                            .then_apply(&Matrix::translate(-scroll.offset.x, -scroll.offset.y));
                        return Ok(local.then_apply(&content));
                    }
                    cur = tree.parent(id);
                }
                Ok(Matrix::IDENTITY)
            }
            SpaceRef::Thing(thing) => {
                if !self.has_geometry(tree, thing) {
                    return Err(SpaceError::NotLaidOut(thing));
                }
                self.local_to_viewport(tree, thing)
            }
        }
    }

    /// The settled chain from `id`'s local space to the viewport: its
    /// transform and frame, then each parent's (through a scroller's zoom
    /// and offset for its in-flow content), stopping at a root or at a
    /// `fixed` thing, which ancestors never transform (G2).
    pub fn local_to_viewport(&self, tree: &LayoutTree, id: NodeId) -> Result<Matrix, SpaceError> {
        if !tree.contains(id) {
            return Err(SpaceError::NotLaidOut(id));
        }
        let mut m = Matrix::IDENTITY;
        let mut cur = id;
        loop {
            let frame = self.frame_of(tree, cur);
            let transform =
                self.state(tree, cur).filter(|n| n.seen).map_or(Matrix::IDENTITY, |n| n.transform);
            m = Matrix::translate(frame.x, frame.y).then_apply(&transform).then_apply(&m);
            let position = tree.style(cur).map_or(PositionMode::Relative, |s| s.position);
            if position == PositionMode::Fixed {
                break;
            }
            let Some(parent) = tree.parent(cur) else { break };
            if position.in_flow()
                && let Some(scroll) = self.state(tree, parent).and_then(|n| n.scroll)
            {
                m = Matrix::scale(scroll.zoom, scroll.zoom)
                    .then_apply(&Matrix::translate(-scroll.offset.x, -scroll.offset.y))
                    .then_apply(&m);
            }
            cur = parent;
        }
        Ok(m)
    }

    /// Whether `id` names a usable space: laid out at least once, or placed
    /// (a culled virtual item, or a descendant of one, which sits at the
    /// item's origin, S7 step 6).
    pub fn has_geometry(&self, tree: &LayoutTree, id: NodeId) -> bool {
        if !tree.contains(id) {
            return false;
        }
        self.state(tree, id).is_some_and(|n| n.seen) || self.inside_culled(tree, id)
    }

    /// Whether the node was laid out (not culled) by the latest layout.
    pub fn laid_out_last(&self, tree: &LayoutTree, id: NodeId) -> bool {
        self.state(tree, id).is_some_and(|n| n.seen && !n.culled && n.last_pass() == self.last_pass())
    }

    fn inside_culled(&self, tree: &LayoutTree, id: NodeId) -> bool {
        let mut cur = tree.parent(id);
        while let Some(p) = cur {
            if self.state(tree, p).is_some_and(|n| n.culled) {
                return true;
            }
            cur = tree.parent(p);
        }
        false
    }

    /// The frame of `id`, or for a thing that has never been laid out a
    /// zero-size rect at its parent's content box origin (schema/00 §10.7);
    /// at the viewport origin for a `fixed` thing or a root, and at the
    /// parent's origin inside a culled virtual item (S7 step 6).
    fn frame_of(&self, tree: &LayoutTree, id: NodeId) -> Rect {
        if let Some(node) = self.state(tree, id).filter(|n| n.seen) {
            return node.frame;
        }
        let fixed = tree.style(id).is_some_and(|s| s.position == PositionMode::Fixed);
        let Some(parent) = tree.parent(id).filter(|_| !fixed) else { return Rect::ZERO };
        if self.inside_culled(tree, id) {
            return Rect::ZERO;
        }
        let origin = match self.state(tree, parent).filter(|n| n.seen) {
            Some(node) => node.content_box.origin(),
            None => {
                let fallback = Style::DEFAULT;
                let style = tree.style(parent).unwrap_or(&fallback);
                let pads = physical_pads(style, self.effective_direction(tree, parent));
                Point::new(pads.left, pads.top)
            }
        };
        Rect::from_origin_size(origin, Default::default())
    }

    /// The content box of `id` in its local space: as its latest layout
    /// arranged it; for a culled virtual item, its placed box's (S7 step 6);
    /// for a thing never laid out, the zero-size rect of its frame
    /// (schema/00 §10.7).
    fn content_of(&self, tree: &LayoutTree, id: NodeId) -> Rect {
        match self.state(tree, id).filter(|n| n.seen) {
            Some(node) if !node.culled => node.content_box,
            Some(node) => {
                let fallback = Style::DEFAULT;
                let style = tree.style(id).unwrap_or(&fallback);
                let direction = self.effective_direction(tree, id);
                content_box(node.frame.size(), physical_pads(style, direction), direction)
            }
            None => Rect::ZERO,
        }
    }

    fn effective_direction(&self, tree: &LayoutTree, id: NodeId) -> Direction {
        let mut cur = Some(id);
        while let Some(node) = cur {
            if let Some(direction) = tree.style(node).and_then(|s| s.direction) {
                return direction;
            }
            cur = tree.parent(node);
        }
        self.env.direction
    }
}
