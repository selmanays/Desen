//! Edge and corner hit areas for authored direct manipulation (schema/03 M1).

use desen_frame::Cursor;

use crate::interaction::scroll::ScrollAxis;
use crate::layout::{Point, Rect};

use super::hit::{inside_clips, inside_node};
use super::pipeline::Pipeline;
use super::scene::{Space, ThingId};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HandleZone {
    Resize(ResizeZone),
    Rotate,
}

impl HandleZone {
    pub fn cursor(self, pipeline: &Pipeline, thing: ThingId) -> Option<Cursor> {
        match self {
            Self::Resize(zone) => zone.cursor(pipeline, thing),
            Self::Rotate => Some(Cursor::Rotate),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ResizeZone {
    Top,
    Bottom,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl ResizeZone {
    pub fn name(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
            Self::TopLeft => "top-left",
            Self::TopRight => "top-right",
            Self::BottomLeft => "bottom-left",
            Self::BottomRight => "bottom-right",
        }
    }

    /// Signed axes of the dragged edges; zero denotes an unchanged edge.
    pub fn axes(self) -> (f64, f64) {
        match self {
            Self::Top => (0.0, -1.0),
            Self::Bottom => (0.0, 1.0),
            Self::Left => (-1.0, 0.0),
            Self::Right => (1.0, 0.0),
            Self::TopLeft => (-1.0, -1.0),
            Self::TopRight => (1.0, -1.0),
            Self::BottomLeft => (-1.0, 1.0),
            Self::BottomRight => (1.0, 1.0),
        }
    }

    /// Native cursor orientation follows the actual transformed resize axes.
    pub fn cursor(self, pipeline: &Pipeline, thing: ThingId) -> Option<Cursor> {
        let (x, y) = self.axes();
        let direction = pipeline
            .geometry()
            .convert_vector(thing, Point::new(x, y), Space::Local, Space::Viewport)
            .ok()?;
        if direction.x == 0.0 && direction.y == 0.0 {
            return None;
        }
        let orientation = (direction.y.atan2(direction.x) * 4.0 / std::f64::consts::PI).round() as i32;
        Some(match orientation.rem_euclid(4) {
            0 => Cursor::ResizeHorizontal,
            1 => Cursor::ResizeDiagonalDown,
            2 => Cursor::ResizeVertical,
            _ => Cursor::ResizeDiagonalUp,
        })
    }

    /// The constrained motion of the edges in the gesture's local axes.
    pub fn offset(self, raw: Point, start: Rect, proportional: bool) -> Point {
        let (sx, sy) = self.axes();
        if proportional {
            let scale = if sx == 0.0 {
                1.0 + sy * raw.y / start.height
            } else if sy == 0.0 {
                1.0 + sx * raw.x / start.width
            } else {
                1.0 + (sx * raw.x * start.width + sy * raw.y * start.height)
                    / (start.width * start.width + start.height * start.height)
            };
            let growth = scale.max(0.0) - 1.0;
            return Point::new(
                start.width * growth * if sx == 0.0 { 1.0 } else { sx },
                start.height * growth * if sy == 0.0 { 1.0 } else { sy },
            );
        }
        Point::new(
            if sx == 0.0 { 0.0 } else { (start.width + sx * raw.x).max(0.0) * sx - start.width * sx },
            if sy == 0.0 { 0.0 } else { (start.height + sy * raw.y).max(0.0) * sy - start.height * sy },
        )
    }
}

/// The normal body hit and an authored resize zone, in the normative hit order.
/// A thing's zones precede its own descendants; later siblings stay above it.
pub(super) fn hit(pipeline: &Pipeline, point: Point, density: f64) -> (Option<ThingId>, Option<HandleZone>) {
    let nodes = &pipeline.hits;
    let mut visited = vec![false; nodes.len()];
    let mut ancestors = Vec::new();
    for (index, node) in nodes.iter().enumerate().rev() {
        ancestors.clear();
        let mut at = Some(index);
        while let Some(i) = at {
            if visited[i] {
                break;
            }
            ancestors.push(i);
            at = nodes[i].parent;
        }
        for &i in ancestors.iter().rev() {
            visited[i] = true;
            let candidate = &nodes[i];
            if candidate.hittable
                && inside_clips(nodes, i, point)
                && let Some(zone) = zone(pipeline, candidate.id, point, density)
            {
                return (Some(candidate.id), Some(zone));
            }
        }
        if node.hittable && !node.passthrough && inside_node(node, point) && inside_clips(nodes, index, point)
        {
            return (Some(node.id), None);
        }
    }
    (pipeline.overlay_hit_fallback(), None)
}

fn zone(pipeline: &Pipeline, thing: ThingId, point: Point, density: f64) -> Option<HandleZone> {
    let entry = pipeline.entry_of(thing)?;
    if !entry.facts.editable_subtree || !entry.facts.active {
        return None;
    }
    if let Some(axis) = entry.facts.resizable
        && let Some(size) = entry.facts.resize_hit_size
        && let Some(zone) = zone_for(pipeline, thing, point, density, axis, size)
    {
        return Some(HandleZone::Resize(zone));
    }
    if entry.facts.rotatable && rotate_zone(pipeline, thing, point, density) {
        return Some(HandleZone::Rotate);
    }
    None
}

pub(super) fn rotate_zone(pipeline: &Pipeline, thing: ThingId, point: Point, density: f64) -> bool {
    let Some(entry) = pipeline.entry_of(thing) else { return false };
    let Some(size) = entry.facts.rotate_hit_size else { return false };
    let inset = entry.facts.rotate_hit_offset;
    let geometry = pipeline.geometry();
    let Ok(local) = geometry.painted_point(thing, point, Space::Viewport, Space::Local) else { return false };
    let Ok(bounds) = geometry.painted_local_bounds(thing) else { return false };
    let Ok(x) = geometry.painted_vector(thing, Point::new(1.0, 0.0), Space::Local, Space::Viewport) else {
        return false;
    };
    let Ok(y) = geometry.painted_vector(thing, Point::new(0.0, 1.0), Space::Local, Space::Viewport) else {
        return false;
    };
    let determinant = (x.x * y.y - x.y * y.x).abs();
    if determinant <= 0.0 || density <= 0.0 {
        return false;
    }
    let dx = (inset + size) / density * y.x.hypot(y.y) / determinant;
    let dy = (inset + size) / density * x.x.hypot(x.y) / determinant;
    let inner_x = inset / density * y.x.hypot(y.y) / determinant;
    let inner_y = inset / density * x.x.hypot(x.y) / determinant;
    // The outside part of a square ring surrounds each corner. Requiring
    // both axes to clear the inner boundary leaves gaps on shallow paths.
    if local.x > bounds.x && local.x < bounds.right() && local.y > bounds.y && local.y < bounds.bottom() {
        return false;
    }
    [bounds.x, bounds.right()].into_iter().any(|cx| {
        [bounds.y, bounds.bottom()].into_iter().any(|cy| {
            let x = (local.x - cx).abs();
            let y = (local.y - cy).abs();
            x <= dx && y <= dy && (x >= inner_x || y >= inner_y)
        })
    })
}

pub(super) fn zone_for(
    pipeline: &Pipeline,
    thing: ThingId,
    point: Point,
    density: f64,
    axis: ScrollAxis,
    size: f64,
) -> Option<ResizeZone> {
    if !size.is_finite() || size <= 0.0 {
        return None;
    }
    let geometry = pipeline.geometry();
    let local = geometry.painted_point(thing, point, Space::Viewport, Space::Local).ok()?;
    let bounds = geometry.painted_local_bounds(thing).ok()?;
    let x = geometry.painted_vector(thing, Point::new(1.0, 0.0), Space::Local, Space::Viewport).ok()?;
    let y = geometry.painted_vector(thing, Point::new(0.0, 1.0), Space::Local, Space::Viewport).ok()?;
    let determinant = (x.x * y.y - x.y * y.x).abs();
    if determinant <= 0.0 {
        return None;
    }
    let density = if density.is_finite() && density > 0.0 { density } else { 1.0 };
    let half = size / (2.0 * density);
    let dx = half * y.x.hypot(y.y) / determinant;
    let dy = half * x.x.hypot(x.y) / determinant;
    let left = (local.x - bounds.x).abs() <= dx;
    let right = (local.x - bounds.right()).abs() <= dx;
    let top = (local.y - bounds.y).abs() <= dy;
    let bottom = (local.y - bounds.bottom()).abs() <= dy;
    if axis == ScrollAxis::Both {
        match (left, right, top, bottom) {
            (true, _, true, _) => return Some(ResizeZone::TopLeft),
            (_, true, true, _) => return Some(ResizeZone::TopRight),
            (true, _, _, true) => return Some(ResizeZone::BottomLeft),
            (_, true, _, true) => return Some(ResizeZone::BottomRight),
            _ => {}
        }
    }
    if axis.horizontal() && local.y >= bounds.y && local.y <= bounds.bottom() {
        if left {
            return Some(ResizeZone::Left);
        }
        if right {
            return Some(ResizeZone::Right);
        }
    }
    if axis.vertical() && local.x >= bounds.x && local.x <= bounds.right() {
        if top {
            return Some(ResizeZone::Top);
        }
        if bottom {
            return Some(ResizeZone::Bottom);
        }
    }
    None
}
