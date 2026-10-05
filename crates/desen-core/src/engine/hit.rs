//! Hit-testing on painted geometry (spec 06 §4.12).
//!
//! The engine lists the top layer's things in paint order with their
//! painted boxes in viewport space; `hit_test` walks them in reverse paint
//! order, children before their parent, and returns the first thing the
//! point hits. The core does this itself: renderers never hit-test (09 §3.2
//! item 4).

use crate::layout::{Matrix, Point, Rect};

/// The exact painted shape in local space, including its ancestor transforms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HitShape {
    pub inverse: Matrix,
    pub rect: Rect,
    pub radii: [f64; 4],
}

/// One thing as painted. `parent` indexes an earlier entry.
#[derive(Debug, Clone, PartialEq)]
pub struct HitNode<Id> {
    pub id: Id,
    pub parent: Option<usize>,
    /// The painted border box in viewport px.
    pub rect: Rect,
    /// Exact local shape; the viewport box is only its bounding rectangle.
    pub shape: Option<HitShape>,
    /// Physical corner radii (top-left, top-right, bottom-right,
    /// bottom-left), already fitted to the box (PA1).
    pub radii: [f64; 4],
    /// Mounted, not exiting, effectively visible, painted in the last frame
    /// and not a culled virtual item (§4.12 item 3).
    pub hittable: bool,
    /// `interaction.pointer.passthrough`: the thing itself is skipped, its
    /// descendants are still tested.
    pub passthrough: bool,
    /// The thing clips its descendants (`appearance.clipping` or a
    /// scroller), to `clip` in viewport px.
    pub clip: Option<(Rect, [f64; 4])>,
    /// A `fixed` thing ignores its logical ancestors' clips.
    pub fixed: bool,
}

/// The first thing hit at `point`, or `None` (§4.12 items 1–6).
pub fn hit_test<Id: Copy>(nodes: &[HitNode<Id>], point: Point) -> Option<Id> {
    // Children paint after their parent, so walking the list backwards
    // meets every child before the thing that contains it.
    nodes.iter().enumerate().rev().find_map(|(index, node)| {
        let hits = node.hittable
            && !node.passthrough
            && inside_node(node, point)
            && inside_clips(nodes, index, point);
        hits.then_some(node.id)
    })
}

/// Whether `point` survives the clips of the node's ancestors.
pub(super) fn inside_clips<Id>(nodes: &[HitNode<Id>], index: usize, point: Point) -> bool {
    let Some(node) = nodes.get(index) else { return false };
    if node.fixed {
        return true;
    }
    let mut parent = node.parent;
    let mut steps = 0;
    while let Some(p) = parent {
        // A malformed list could loop; the depth of a real tree is bounded.
        steps += 1;
        if steps > nodes.len() {
            return false;
        }
        let Some(ancestor) = nodes.get(p) else { return false };
        if let Some((rect, radii)) = ancestor.clip
            && !ancestor
                .shape
                .map_or_else(|| inside_rounded(rect, radii, point), |shape| inside_shape(shape, point))
        {
            return false;
        }
        if ancestor.fixed {
            return true;
        }
        parent = ancestor.parent;
    }
    true
}

pub(super) fn inside_node<Id>(node: &HitNode<Id>, point: Point) -> bool {
    node.shape
        .map_or_else(|| inside_rounded(node.rect, node.radii, point), |shape| inside_shape(shape, point))
}

fn inside_shape(shape: HitShape, point: Point) -> bool {
    shape.inverse.apply(point).is_some_and(|p| inside_rounded(shape.rect, shape.radii, p))
}

/// Whether `point` lies in `rect` minus the corners its radii cut off.
pub fn inside_rounded(rect: Rect, radii: [f64; 4], point: Point) -> bool {
    let (x0, y0) = (rect.x, rect.y);
    let (x1, y1) = (rect.x + rect.width, rect.y + rect.height);
    if !(point.x >= x0 && point.x < x1 && point.y >= y0 && point.y < y1) {
        return false;
    }
    let [tl, tr, br, bl] = radii;
    let corner = |cx: f64, cy: f64, r: f64| -> bool {
        if r <= 0.0 {
            return true;
        }
        let dx = point.x - cx;
        let dy = point.y - cy;
        dx * dx + dy * dy <= r * r
    };
    if tl > 0.0 && point.x < x0 + tl && point.y < y0 + tl {
        return corner(x0 + tl, y0 + tl, tl);
    }
    if tr > 0.0 && point.x > x1 - tr && point.y < y0 + tr {
        return corner(x1 - tr, y0 + tr, tr);
    }
    if br > 0.0 && point.x > x1 - br && point.y > y1 - br {
        return corner(x1 - br, y1 - br, br);
    }
    if bl > 0.0 && point.x < x0 + bl && point.y > y1 - bl {
        return corner(x0 + bl, y1 - bl, bl);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn node(id: u32, parent: Option<usize>, x: f64, y: f64, w: f64, h: f64) -> HitNode<u32> {
        HitNode {
            id,
            parent,
            rect: Rect { x, y, width: w, height: h },
            shape: None,
            radii: [0.0; 4],
            hittable: true,
            passthrough: false,
            clip: None,
            fixed: false,
        }
    }

    fn p(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    #[test]
    fn topmost_child_wins() {
        let nodes = vec![
            node(1, None, 0.0, 0.0, 100.0, 100.0),
            node(2, Some(0), 10.0, 10.0, 50.0, 50.0),
            node(3, Some(0), 40.0, 40.0, 50.0, 50.0),
        ];
        assert_eq!(hit_test(&nodes, p(45.0, 45.0)), Some(3));
        assert_eq!(hit_test(&nodes, p(15.0, 15.0)), Some(2));
        assert_eq!(hit_test(&nodes, p(95.0, 5.0)), Some(1));
        assert_eq!(hit_test(&nodes, p(150.0, 5.0)), None);
    }

    #[test]
    fn passthrough_and_hidden_things_are_skipped() {
        let mut nodes = vec![node(1, None, 0.0, 0.0, 100.0, 100.0), node(2, Some(0), 0.0, 0.0, 100.0, 100.0)];
        nodes[1].passthrough = true;
        assert_eq!(hit_test(&nodes, p(5.0, 5.0)), Some(1));
        nodes[1].passthrough = false;
        nodes[1].hittable = false;
        assert_eq!(hit_test(&nodes, p(5.0, 5.0)), Some(1));
    }

    #[test]
    fn a_passthrough_parent_still_lets_children_hit() {
        let mut nodes = vec![node(1, None, 0.0, 0.0, 100.0, 100.0), node(2, Some(0), 10.0, 10.0, 20.0, 20.0)];
        nodes[0].passthrough = true;
        assert_eq!(hit_test(&nodes, p(15.0, 15.0)), Some(2));
        assert_eq!(hit_test(&nodes, p(50.0, 50.0)), None);
    }

    #[test]
    fn clips_cut_descendants_but_fixed_things_escape() {
        let mut nodes = vec![node(1, None, 0.0, 0.0, 50.0, 50.0), node(2, Some(0), 40.0, 40.0, 40.0, 40.0)];
        nodes[0].clip = Some((Rect { x: 0.0, y: 0.0, width: 50.0, height: 50.0 }, [0.0; 4]));
        assert_eq!(hit_test(&nodes, p(45.0, 45.0)), Some(2));
        assert_eq!(hit_test(&nodes, p(70.0, 70.0)), None);
        nodes[1].fixed = true;
        assert_eq!(hit_test(&nodes, p(70.0, 70.0)), Some(2));
    }

    #[test]
    fn rotated_shapes_and_ancestor_clips_use_local_geometry() {
        let matrix = Matrix([1.0, -1.0, 50.0, 1.0, 1.0, 10.0, 0.0, 0.0, 1.0]);
        let local = Rect::new(0.0, 0.0, 20.0, 20.0);
        let bounds = matrix.apply_rect(&local).unwrap();
        let mut nodes = vec![node(1, None, bounds.x, bounds.y, bounds.width, bounds.height)];
        nodes[0].shape = Some(HitShape { inverse: matrix.inverse().unwrap(), rect: local, radii: [0.0; 4] });
        assert_eq!(hit_test(&nodes, p(50.0, 30.0)), Some(1));
        assert_eq!(hit_test(&nodes, p(31.0, 11.0)), None);
        nodes[0].clip = Some((bounds, [0.0; 4]));
        nodes.push(node(2, Some(0), 30.0, 10.0, 40.0, 40.0));
        assert_eq!(hit_test(&nodes, p(31.0, 11.0)), None);
        assert_eq!(hit_test(&nodes, p(50.0, 30.0)), Some(2));
    }

    #[test]
    fn rounded_corners_are_cut() {
        let mut nodes = vec![node(1, None, 0.0, 0.0, 100.0, 100.0)];
        nodes[0].radii = [20.0, 0.0, 0.0, 0.0];
        assert_eq!(hit_test(&nodes, p(1.0, 1.0)), None);
        assert_eq!(hit_test(&nodes, p(15.0, 15.0)), Some(1));
        assert_eq!(hit_test(&nodes, p(99.0, 1.0)), Some(1));
    }
}
