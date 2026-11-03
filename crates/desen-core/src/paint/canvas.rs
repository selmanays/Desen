//! Resolved canvas draws; shapes are content parts, never mounted things.
use super::images::Image;
use super::{Glyph, Paint, TextStroke, Vector};
#[cfg(test)]
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub struct Label {
    pub(crate) glyphs: Vec<Glyph>,
    pub(crate) size: f64,
    pub(crate) baseline: f64,
    pub(crate) paint_origin: super::Point64,
    pub(crate) paint: Paint,
    pub(crate) stroke: Option<TextStroke>,
}
#[derive(Debug, Clone, PartialEq)]
pub enum Kind {
    Path(Vector),
    Label(Label),
    Picture(Image),
}
#[derive(Debug, Clone, PartialEq)]
pub struct Shape {
    pub(crate) opacity: f64,
    pub(crate) kind: Option<Kind>,
}
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Drawing {
    pub(crate) shapes: Vec<Shape>,
}

#[cfg(test)]
impl Drawing {
    pub(crate) fn shared_heap(
        drawing: &Rc<Self>,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        use std::mem::size_of;
        let Some(header) = count.shared(
            Rc::as_ptr(drawing) as usize,
            Rc::strong_count(drawing),
            2 * size_of::<usize>() + size_of::<Self>(),
            seen,
        ) else {
            return 0;
        };
        let paint = |paint: &Paint| match paint {
            Paint::Solid(_) => 0,
            Paint::Gradient(g) => {
                std::mem::size_of_val(&**g) + g.stops.capacity() * size_of::<super::GradientStop>()
            }
        };
        header
            + drawing.shapes.capacity() * size_of::<Shape>()
            + drawing
                .shapes
                .iter()
                .map(|shape| match &shape.kind {
                    Some(Kind::Path(vector)) => vector.heap_bytes(count, seen),
                    Some(Kind::Label(label)) => {
                        label.glyphs.capacity() * size_of::<Glyph>()
                            + paint(&label.paint)
                            + label.stroke.as_ref().map_or(0, |stroke| paint(&stroke.paint))
                    }
                    // Raster bytes carry the existing Catalog allocation owner.
                    Some(Kind::Picture(_)) | None => 0,
                })
                .sum::<usize>()
    }
}
