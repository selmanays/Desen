//! Edge and corner hit areas for authored direct manipulation (schema/03 M1).

use desen_frame::Cursor;

use crate::interaction::constants::RESIZE_ZONE_SCREEN_PX;
use crate::interaction::scroll::ScrollAxis;
use crate::layout::{Point, Rect};

use super::hit::{inside_clips, inside_rounded};
use super::pipeline::Pipeline;
use super::scene::{Space, ThingId};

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
pub(super) fn hit(pipeline: &Pipeline, point: Point, density: f64) -> (Option<ThingId>, Option<ResizeZone>) {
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
        if node.hittable
            && !node.passthrough
            && inside_rounded(node.rect, node.radii, point)
            && inside_clips(nodes, index, point)
        {
            return (Some(node.id), None);
        }
    }
    (None, None)
}

fn zone(pipeline: &Pipeline, thing: ThingId, point: Point, density: f64) -> Option<ResizeZone> {
    let entry = pipeline.entry_of(thing)?;
    if !entry.facts.editable_subtree || !entry.facts.active {
        return None;
    }
    let axis = entry.facts.resizable?;
    zone_for(pipeline, thing, point, density, axis)
}

pub(super) fn zone_for(
    pipeline: &Pipeline,
    thing: ThingId,
    point: Point,
    density: f64,
    axis: ScrollAxis,
) -> Option<ResizeZone> {
    let geometry = pipeline.geometry();
    let local = geometry.convert_point(thing, point, Space::Viewport, Space::Local).ok()?;
    let bounds = geometry.bounds(thing, Space::Local).ok()?;
    let x = geometry.convert_vector(thing, Point::new(1.0, 0.0), Space::Local, Space::Viewport).ok()?;
    let y = geometry.convert_vector(thing, Point::new(0.0, 1.0), Space::Local, Space::Viewport).ok()?;
    let determinant = (x.x * y.y - x.y * y.x).abs();
    if determinant <= 0.0 {
        return None;
    }
    let density = if density.is_finite() && density > 0.0 { density } else { 1.0 };
    let half = RESIZE_ZONE_SCREEN_PX / (2.0 * density);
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
