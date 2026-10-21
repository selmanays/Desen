//! Touch text-selection endpoints and hits from the last painted geometry.

use crate::interaction::constants::{TOUCH_SELECTION_HANDLE_VIEWPORT_PX, TOUCH_SELECTION_TARGET_VIEWPORT_PX};
use crate::layout::{Matrix, Point, Rect};
use crate::paint::Rect64;

use super::hit::{HitNode, hit_test, inside_clips, inside_node};
use super::pipeline::Pipeline;
use super::scene::ThingId;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct HandleHit {
    pub thing: ThingId,
    pub end: bool,
    /// The endpoint caret's middle, in viewport px. Dragging preserves the
    /// finger's offset from this point rather than hitting the next line.
    pub caret: Point,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct TextCaret {
    thing: ThingId,
    caret: Point,
    hit_index: usize,
    rect: Rect,
    inverse: Matrix,
    corners: [Point; 4],
}

impl TextCaret {
    pub fn new(
        thing: ThingId,
        caret: Rect64,
        matrix: Matrix,
        clip: Rect64,
        hit_index: usize,
    ) -> Option<Self> {
        let sent = Matrix(matrix.0.map(|value| f64::from(value as f32)));
        let inverse = matrix.inverse()?;
        sent.inverse()?;
        let left = caret.x.max(clip.x);
        let top = caret.y.max(clip.y);
        let right = caret.right().min(clip.right());
        let bottom = caret.bottom().min(clip.bottom());
        if right <= left || bottom <= top {
            return None;
        }
        let visible = Rect::new(left, top, right - left, bottom - top);
        Some(Self {
            thing,
            caret: matrix.apply(Point::new(caret.x + caret.width / 2.0, caret.y + caret.height / 2.0))?,
            hit_index,
            rect: visible,
            inverse,
            corners: [
                matrix.apply(Point::new(left, top))?,
                matrix.apply(Point::new(right, top))?,
                matrix.apply(Point::new(right, bottom))?,
                matrix.apply(Point::new(left, bottom))?,
            ],
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct TextHandle {
    pub thing: ThingId,
    pub end: bool,
    pub caret: Point,
    pub bounds: Rect,
    pub hit_index: usize,
    pub text_origin: Point,
    text_clip: Rect,
}

impl TextHandle {
    pub fn new(
        thing: ThingId,
        end: bool,
        caret: Rect64,
        matrix: Matrix,
        density: f64,
        clip: Rect64,
    ) -> Option<Self> {
        let sent = Matrix(matrix.0.map(|value| f64::from(value as f32)));
        if caret.height <= 0.0
            || matrix.inverse().is_none()
            || sent.inverse().is_none()
            || !density.is_finite()
            || density <= 0.0
        {
            return None;
        }
        let middle = Point::new(caret.x + caret.width / 2.0, caret.y + caret.height / 2.0);
        if !Rect::new(clip.x, clip.y, clip.width, clip.height).contains(middle) {
            return None;
        }
        let top = matrix.apply(Point::new(middle.x, caret.y))?;
        let bottom = matrix.apply(Point::new(middle.x, caret.bottom()))?;
        let (dx, dy) = (bottom.x - top.x, bottom.y - top.y);
        let length = dx.hypot(dy);
        if !length.is_finite() || length <= 0.0 {
            return None;
        }
        let caret = matrix.apply(middle)?;
        let diameter = TOUCH_SELECTION_HANDLE_VIEWPORT_PX;
        let radius = diameter / 2.0;
        let (anchor, offset) = if end { (bottom, radius) } else { (top, -radius) };
        let center = Point::new(anchor.x + dx / length * offset, anchor.y + dy / length * offset);
        let snap = |x: f64| (x * density + 0.5).floor() / density;
        let bounds = Rect::new(snap(center.x - radius), snap(center.y - radius), diameter, diameter);
        if ![bounds.x, bounds.y, diameter].iter().all(|n| n.is_finite()) || diameter <= 0.0 {
            return None;
        }
        Some(Self {
            thing,
            end,
            caret,
            bounds,
            hit_index: 0,
            text_origin: Point::new(clip.x, clip.y),
            text_clip: Rect::new(clip.x, clip.y, clip.width, clip.height),
        })
    }

    pub fn survives_clips(&self, nodes: &[HitNode<ThingId>], point: Point) -> bool {
        let Some(node) = nodes.get(self.hit_index).filter(|node| node.id == self.thing && node.hittable)
        else {
            return false;
        };
        inside_clips(nodes, self.hit_index, point) && (node.clip.is_none() || inside_node(node, point))
    }

    fn covers_text_row(&self, pipeline: &Pipeline, point: Point) -> bool {
        let Some(node) = pipeline.hits.get(self.hit_index) else { return false };
        let local = node.shape.map_or(Some(point), |shape| shape.inverse.apply(point));
        let Some(local) = local.filter(|p| self.text_clip.contains(*p)) else { return false };
        let Some(entry) = pipeline.entry_of(self.thing) else { return false };
        let Some(paragraph) = pipeline.measurer.as_ref().and_then(|m| m.paragraph(entry.node)) else {
            return false;
        };
        let y = local.y - self.text_origin.y;
        // The whole editable row accepts caret taps, including an empty
        // line and space after its last glyph. Only the visible circle may
        // take priority there; the extra finger target must not steal it.
        paragraph.lines().any(|line| line.visible && y >= line.top && y < line.top + line.height)
    }
}

pub(super) fn hit(pipeline: &Pipeline, position: Point) -> Option<HandleHit> {
    if !position.x.is_finite() || !position.y.is_finite() {
        return None;
    }
    let radius = TOUCH_SELECTION_TARGET_VIEWPORT_PX / 2.0;
    pipeline
        .live
        .text_handles
        .iter()
        .flatten()
        .filter_map(|handle| {
            let center = Point::new(
                handle.bounds.x + handle.bounds.width / 2.0,
                handle.bounds.y + handle.bounds.height / 2.0,
            );
            let distance = (position.x - center.x).powi(2) + (position.y - center.y).powi(2);
            let visible_radius = handle.bounds.width / 2.0;
            let halo = distance > visible_radius * visible_radius;
            if distance > radius * radius
                || !handle.survives_clips(&pipeline.hits, position)
                || (halo && !handle.survives_clips(&pipeline.hits, center))
            {
                return None;
            }
            if halo && handle.covers_text_row(pipeline, position) {
                return None;
            }
            // Selection circles occupy the shared interaction plane above
            // normal content; their owner's real clipping still applies.
            Some((handle, distance))
        })
        .min_by(|(a, da), (b, db)| da.total_cmp(db).then_with(|| a.end.cmp(&b.end)))
        .map(|(handle, _)| HandleHit { thing: handle.thing, end: handle.end, caret: handle.caret })
}

/// A caret press remains an ordinary tap until it crosses touch SLOP.
/// Its larger finger target cannot take a neighboring Thing's press.
pub(super) fn caret_hit(pipeline: &Pipeline, position: Point) -> Option<HandleHit> {
    if !position.x.is_finite() || !position.y.is_finite() {
        return None;
    }
    let caret = pipeline.live.text_caret?;
    let node = pipeline.hits.get(caret.hit_index).filter(|node| node.id == caret.thing && node.hittable)?;
    if hit_test(&pipeline.hits, position) != Some(caret.thing)
        || !inside_clips(&pipeline.hits, caret.hit_index, position)
        || (node.clip.is_some() && !inside_node(node, position))
    {
        return None;
    }
    let radius = TOUCH_SELECTION_TARGET_VIEWPORT_PX / 2.0;
    let within = caret.inverse.apply(position).is_some_and(|p| caret.rect.contains(p))
        || (0..4).any(|edge| {
            let a = caret.corners[edge];
            let b = caret.corners[(edge + 1) % 4];
            let (dx, dy) = (b.x - a.x, b.y - a.y);
            let length = dx * dx + dy * dy;
            let along =
                if length > 0.0 { ((position.x - a.x) * dx + (position.y - a.y) * dy) / length } else { 0.0 }
                    .clamp(0.0, 1.0);
            let source = Point::new(a.x + along * dx, a.y + along * dy);
            // Only a visible caret edge can grow a larger finger target.
            (position.x - source.x).powi(2) + (position.y - source.y).powi(2) <= radius * radius
                && inside_clips(&pipeline.hits, caret.hit_index, source)
                && (node.clip.is_none() || inside_node(node, source))
        });
    within.then_some(HandleHit { thing: caret.thing, end: true, caret: caret.caret })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circles_keep_viewport_size_under_zoom_and_density() {
        let caret = Rect64::new(10.0, 20.0, 2.0, 16.0);
        let clip = Rect64::new(0.0, 0.0, 100.0, 100.0);
        for density in [1.0, 2.0, 3.0] {
            let matrix = Matrix::translate(7.0, 9.0).then_apply(&Matrix::scale(4.0, 2.0));
            let handle = TextHandle::new(3, true, caret, matrix, density, clip).unwrap();
            assert_eq!(handle.bounds.width, 12.0);
            assert_eq!(handle.bounds.height, 12.0);
            assert_eq!(handle.caret, Point::new(51.0, 65.0));
        }
    }

    #[test]
    fn circles_attach_to_opposite_outer_ends_of_a_rotated_caret() {
        let caret = Rect64::new(10.0, 20.0, 2.0, 16.0);
        let clip = Rect64::new(0.0, 0.0, 100.0, 100.0);
        let matrix = Matrix([0.0, -2.0, 7.0, 3.0, 0.0, 9.0, 0.0, 0.0, 1.0]);
        for density in [1.0, 2.0, 3.0] {
            let start = TextHandle::new(3, false, caret, matrix, density, clip).unwrap();
            let end = TextHandle::new(3, true, caret, matrix, density, clip).unwrap();
            // The caret points left after rotation: its upper circle is
            // on the right, and its lower circle is on the left.
            assert_eq!(start.bounds, Rect::new(-33.0, 36.0, 12.0, 12.0));
            assert_eq!(end.bounds, Rect::new(-77.0, 36.0, 12.0, 12.0));
            assert_eq!(start.caret, end.caret);
        }
    }

    #[test]
    fn endpoints_outside_text_clip_and_singular_transforms_have_no_handle() {
        let clip = Rect64::new(0.0, 0.0, 40.0, 20.0);
        let caret = Rect64::new(50.0, 0.0, 2.0, 16.0);
        assert!(TextHandle::new(3, true, caret, Matrix::IDENTITY, 1.0, clip).is_none());
        let caret = Rect64::new(5.0, 0.0, 2.0, 16.0);
        assert!(TextHandle::new(3, true, caret, Matrix::scale(0.0, 1.0), 1.0, clip).is_none());
        let rounded_singular = Matrix([1.0, 1.0, 0.0, 1.0, 1.0 + 1e-8, 0.0, 0.0, 0.0, 1.0]);
        assert!(rounded_singular.inverse().is_some());
        assert!(TextHandle::new(3, true, caret, rounded_singular, 1.0, clip).is_none());
    }

    #[test]
    fn interaction_plane_targets_take_priority_over_content_and_respect_real_clips() {
        let mut pipeline = Pipeline::new();
        let mut input = HitNode {
            id: 3,
            parent: None,
            rect: Rect::new(0.0, 0.0, 100.0, 40.0),
            shape: None,
            radii: [0.0; 4],
            hittable: true,
            passthrough: false,
            clip: None,
            fixed: false,
        };
        pipeline.hits.push(input.clone());
        let handle = TextHandle::new(
            3,
            true,
            Rect64::new(20.0, 20.0, 2.0, 16.0),
            Matrix::IDENTITY,
            1.0,
            Rect64::new(0.0, 0.0, 100.0, 40.0),
        )
        .unwrap();
        pipeline.live.text_handles[1] = Some(handle);
        let center = Point::new(handle.bounds.x + 6.0, handle.bounds.y + 6.0);
        assert_eq!(hit(&pipeline, center), Some(HandleHit { thing: 3, end: true, caret: handle.caret }));
        let near = Point::new(center.x + 18.0, center.y);
        assert_eq!(hit(&pipeline, near), hit(&pipeline, center));
        assert!(hit(&pipeline, Point::new(center.x + 23.0, center.y)).is_none());
        input.id = 4;
        input.rect = handle.bounds;
        pipeline.hits.push(input);
        assert!(hit(&pipeline, center).is_some(), "the circle paints above normal content");
        assert!(hit(&pipeline, near).is_some(), "its finger target shares the interaction plane");
        pipeline.hits.pop();
        let mut cover = pipeline.hits[0].clone();
        cover.id = 4;
        cover.rect = Rect::new(near.x - 1.0, near.y - 1.0, 2.0, 2.0);
        pipeline.hits.push(cover);
        assert!(hit(&pipeline, center).is_some());
        assert!(hit(&pipeline, near).is_some(), "the approved target has priority over normal content");
        pipeline.hits.pop();
        pipeline.hits[0].clip = Some((pipeline.hits[0].rect, [0.0; 4]));
        assert!(hit(&pipeline, center).is_none(), "the real owner clip still cuts the circle");
        let visible = Point::new(center.x, 38.0);
        assert!(hit(&pipeline, visible).is_some(), "the clipped circle's visible part remains grabbable");
        pipeline.hits[0].clip = None;
        let mut cover = pipeline.hits[0].clone();
        cover.id = 4;
        cover.rect = Rect::new(center.x - 1.0, center.y - 1.0, 2.0, 2.0);
        pipeline.hits.push(cover);
        assert!(hit(&pipeline, center).is_some());
        assert!(hit(&pipeline, visible).is_some(), "the uncovered circle's visible part remains grabbable");
        assert!(hit(&pipeline, near).is_some(), "normal content cannot cover the interaction circle");
        pipeline.hits.pop();
        pipeline.live.text_handles = [None; 2];
        assert!(hit(&pipeline, center).is_none());
    }
}
