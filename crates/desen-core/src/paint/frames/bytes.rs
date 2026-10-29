//! Native snapshot allocations, shared across every caller's one seen set.
use super::{Catalogue, FrameContent, FrameSnapshot, FrameStore, ResourceEntry};
use crate::base::bytes::Count;
use crate::base::hash::WordSet;
use desen_frame::{Layer, Paint, Part, PartKind, Resource};
use std::mem::size_of;
use std::rc::Rc;

fn catalogue_bytes(value: &Rc<Catalogue>, count: Count, seen: &mut WordSet<usize>) -> usize {
    let Some(inline) = count.shared(
        Rc::as_ptr(value) as usize,
        Rc::strong_count(value),
        2 * size_of::<usize>() + size_of::<Catalogue>(),
        seen,
    ) else {
        return 0;
    };
    inline
        + count.map(value.len(), size_of::<u64>(), size_of::<ResourceEntry>())
        + value.values().map(|entry| resource_bytes(&entry.resource, count, seen)).sum::<usize>()
}
fn resource_bytes(value: &Rc<Resource>, count: Count, seen: &mut WordSet<usize>) -> usize {
    let Some(inline) = count.shared(
        Rc::as_ptr(value) as usize,
        Rc::strong_count(value),
        2 * size_of::<usize>() + size_of::<Resource>(),
        seen,
    ) else {
        return 0;
    };
    inline
        + match value.as_ref() {
            Resource::Glyph(glyph) => {
                glyph.commands.capacity() * size_of::<desen_frame::Command>()
                    + glyph.color_layers.as_ref().map_or(0, |layers| {
                        layers.capacity() * size_of::<desen_frame::ColorLayer>()
                            + layers
                                .iter()
                                .map(|layer| layer.commands.capacity() * size_of::<desen_frame::Command>())
                                .sum::<usize>()
                    })
            }
            Resource::Image(image) => image.pixels.capacity(),
            Resource::Media(_) => 0,
        }
}
impl FrameStore {
    /// The store's catalogue and resources; its Box, if any, belongs to its caller.
    pub(crate) fn retained_heap_bytes(&self, count: Count, seen: &mut WordSet<usize>) -> usize {
        catalogue_bytes(&self.resources, count, seen)
    }
}
impl FrameSnapshot {
    pub(crate) fn retained_heap_bytes(&self, count: Count, seen: &mut WordSet<usize>) -> usize {
        let root = count
            .shared(
                Rc::as_ptr(&self.root) as usize,
                Rc::strong_count(&self.root),
                2 * size_of::<usize>() + size_of::<Layer>(),
                seen,
            )
            .map_or(0, |inline| inline + layer_heap_bytes(&self.root));
        root + catalogue_bytes(&self.resources, count, seen) + self.ids.retained_heap_bytes(count, seen)
    }
}
impl FrameContent {
    /// FrameContent's inline slot is already included by its arena/Vec owner.
    pub(crate) fn retained_heap_bytes(&self, count: Count, seen: &mut WordSet<usize>) -> usize {
        self.frame.retained_heap_bytes(count, seen)
    }
}
pub(crate) fn paint_heap_bytes(paint: &Paint) -> usize {
    match paint {
        Paint::Solid(_) => 0,
        Paint::Gradient(gradient) => gradient.stops.capacity() * size_of::<desen_frame::GradientStop>(),
    }
}
pub(crate) fn layer_heap_bytes(layer: &Layer) -> usize {
    layer.filters.capacity() * size_of::<desen_frame::Filter>()
        + layer.mask.as_ref().map_or(0, |mask| size_of::<Layer>() + layer_heap_bytes(mask))
        + layer.parts.capacity() * size_of::<Part>()
        + layer.parts.iter().map(|part| part_heap_bytes(&part.kind)).sum::<usize>()
}
pub(crate) fn part_heap_bytes(part: &PartKind) -> usize {
    match part {
        PartKind::Rect(rect) => {
            rect.shadows.capacity() * size_of::<desen_frame::Shadow>()
                + rect.fill.as_ref().map_or(0, paint_heap_bytes)
                + [&rect.borders.top, &rect.borders.right, &rect.borders.bottom, &rect.borders.left]
                    .into_iter()
                    .map(|border| paint_heap_bytes(&border.paint))
                    .sum::<usize>()
        }
        PartKind::Text(text) => {
            text.glyphs.capacity() * size_of::<desen_frame::PositionedGlyph>()
                + paint_heap_bytes(&text.paint)
                + text.stroke.as_ref().map_or(0, |stroke| paint_heap_bytes(&stroke.paint))
        }
        PartKind::Path(path) => {
            path.commands.capacity() * size_of::<desen_frame::Command>()
                + path.fill.as_ref().map_or(0, paint_heap_bytes)
                + path.stroke.as_ref().map_or(0, |stroke| {
                    paint_heap_bytes(&stroke.paint) + stroke.dash.capacity() * size_of::<f32>()
                })
        }
        PartKind::Layer(layer) => size_of::<Layer>() + layer_heap_bytes(layer),
        PartKind::Image(_) => 0,
    }
}

#[cfg(test)]
pub(crate) mod tests;
