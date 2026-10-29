//! Native frame snapshots keep the actual live immutable resource catalogue.

#[cfg(test)]
pub(super) mod bytes;

use super::geom::{Aabb, sent_matrix};
use super::{FrameIds, Matrix, Rect64};
use desen_frame::{Frame, Layer, PartKind, Resource, Size};
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Debug)]
pub enum CaptureError {
    Owner,
    MissingResource(u64),
}

#[derive(Clone, Debug)]
pub(crate) struct ResourceEntry {
    pub resource: Rc<Resource>,
    pub bounds: Option<Aabb>,
}

impl ResourceEntry {
    fn new(resource: Resource) -> Self {
        let bounds = match &resource {
            Resource::Glyph(glyph) => {
                let mut bounds = super::glyphs::bounds(&glyph.commands);
                for layer in glyph.color_layers.iter().flatten() {
                    if let Some(layer) = super::glyphs::bounds(&layer.commands) {
                        bounds = Some(Aabb::union_opt(bounds, layer));
                    }
                }
                bounds
            }
            _ => None,
        };
        Self { resource: Rc::new(resource), bounds }
    }
}

pub(crate) type Catalogue = BTreeMap<u64, ResourceEntry>;

#[derive(Clone, Debug)]
pub struct FrameSnapshot {
    pub root: Rc<Layer>,
    pub size: Size,
    pub density: f64,
    pub(crate) ids: FrameIds,
    pub(crate) resources: Rc<Catalogue>,
}

impl PartialEq for FrameSnapshot {
    fn eq(&self, other: &Self) -> bool {
        self.ids.same(&other.ids)
            && Rc::ptr_eq(&self.root, &other.root)
            && self.size == other.size
            && self.density == other.density
    }
}

#[derive(Debug, Default)]
pub(crate) struct FrameStore {
    resources: Rc<Catalogue>,
}

impl FrameStore {
    pub(crate) fn capture(
        &mut self,
        frame: Frame,
        density: f64,
        ids: FrameIds,
    ) -> Result<FrameSnapshot, CaptureError> {
        let mut resources = self.resources.clone();
        if !frame.resources.add.is_empty() || !frame.resources.remove.is_empty() {
            let next = Rc::make_mut(&mut resources);
            for resource in frame.resources.add {
                next.insert(resource.id(), ResourceEntry::new(resource));
            }
            for id in frame.resources.remove {
                next.remove(&id);
            }
        }
        for id in references(&frame.root) {
            if !resources.contains_key(&id) {
                return Err(CaptureError::MissingResource(id));
            }
        }
        self.resources = resources.clone();
        Ok(FrameSnapshot { root: Rc::new(frame.root), size: frame.size, density, ids, resources })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FrameContent {
    pub frame: FrameSnapshot,
    /// The owner's actual content box, in its native local space.
    pub rect: Rect64,
}

/// Maps a native logical viewport into the final window's device space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FrameContext {
    pub matrix: Matrix,
    /// Every transform in the actual inherited chain is at rest.
    pub snap: bool,
}

impl FrameContext {
    pub(crate) fn then(self, local: Self) -> Self {
        Self { matrix: super::geom::multiply(&self.matrix, &local.matrix), snap: self.snap && local.snap }
    }

    pub(crate) fn root(density: f64) -> Self {
        let density = normalized_density(density);
        Self { matrix: sent_matrix(&[density, 0.0, 0.0, 0.0, density, 0.0, 0.0, 0.0, 1.0]), snap: true }
    }
}

pub(crate) fn normalized_density(density: f64) -> f64 {
    if density.is_finite() && density > 0.0 { density } else { 1.0 }
}

pub(crate) fn references(root: &Layer) -> std::collections::BTreeSet<u64> {
    let mut resources = std::collections::BTreeSet::new();
    let mut todo = vec![root];
    while let Some(layer) = todo.pop() {
        if let Some(mask) = &layer.mask {
            todo.push(mask);
        }
        for part in &layer.parts {
            match &part.kind {
                PartKind::Layer(layer) => todo.push(layer),
                PartKind::Text(text) => resources.extend(text.glyphs.iter().map(|glyph| glyph.glyph)),
                PartKind::Image(image) => {
                    resources.insert(image.image);
                }
                _ => {}
            }
        }
    }
    resources
}

/// Bounds come from actual frame payloads; absent outlines draw no pixels.
pub(crate) fn part_bounds(part: &PartKind, resources: &Catalogue) -> Option<Aabb> {
    let rect = |rect: desen_frame::Rect| {
        Aabb::of(Rect64::new(
            f64::from(rect.x),
            f64::from(rect.y),
            f64::from(rect.width),
            f64::from(rect.height),
        ))
    };
    match part {
        PartKind::Rect(value) => {
            let mut bounds = rect(value.bounds);
            for shadow in value.shadows.iter().filter(|shadow| !shadow.inset) {
                let reach = f64::from(shadow.spread)
                    + if shadow.blur > 0.0 {
                        super::builder::blur_reach(f64::from(shadow.blur))
                    } else {
                        0.0
                    };
                let shifted = Rect64::new(
                    f64::from(value.bounds.x) + f64::from(shadow.x),
                    f64::from(value.bounds.y) + f64::from(shadow.y),
                    f64::from(value.bounds.width),
                    f64::from(value.bounds.height),
                );
                bounds = bounds.union(Aabb::of(shifted).expand(reach));
            }
            Some(bounds)
        }
        PartKind::Image(value) => Some(rect(value.dest)),
        PartKind::Text(value) => {
            let mut bounds = None;
            for glyph in &value.glyphs {
                if let Some(em) = resources.get(&glyph.glyph).and_then(|resource| resource.bounds) {
                    let size = f64::from(value.size);
                    let (x, y) = (f64::from(glyph.x), f64::from(glyph.y));
                    let glyph = Aabb {
                        x0: x + em.x0 * size,
                        y0: y + em.y0 * size,
                        x1: x + em.x1 * size,
                        y1: y + em.y1 * size,
                    };
                    bounds = Some(Aabb::union_opt(bounds, glyph));
                }
            }
            if let Some(stroke) = &value.stroke {
                bounds = bounds.map(|bounds| bounds.expand(2.0 * f64::from(stroke.width)));
            }
            bounds
        }
        PartKind::Path(value) => {
            let mut bounds = super::glyphs::bounds(&value.commands);
            if let Some(stroke) = &value.stroke {
                let mut reach = 0.5 * f64::from(stroke.width);
                if stroke.join == desen_frame::LineJoin::Miter {
                    reach *= f64::from(stroke.miter).max(1.0);
                }
                if stroke.cap == desen_frame::LineCap::Square {
                    reach = reach.max(0.5 * f64::from(stroke.width) * std::f64::consts::SQRT_2);
                }
                bounds = bounds.map(|bounds| bounds.expand(reach));
            }
            bounds
        }
        PartKind::Layer(_) => None,
    }
}
