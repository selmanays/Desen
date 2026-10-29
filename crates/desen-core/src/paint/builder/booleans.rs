//! VE3 shares the ordinary placement/effect/scroll walk and final PathPart.
use super::*;
use crate::paint::booleans::Retained;
impl Walk<'_> {
    pub(super) fn emit_boolean(
        &mut self,
        key: u64,
        paint: &crate::paint::booleans::BooleanPaint,
        origin: Point64,
    ) {
        let Some(shape) = &paint.shape else { return };
        let layer = self.stack.iter().fold(IDENTITY, |matrix, open| multiply(&matrix, &open.matrix));
        let device = multiply(&layer, &translation(origin));
        let Some(inverse) = inverse(&layer) else {
            self.vector_errors
                .push((key, "The vector boolean owner's actual paint matrix is singular".into()));
            return;
        };
        let slot = self.slots.entry(key).or_default();
        if slot.boolean.as_ref().is_none_or(|old| !old.matches(shape, &device, &inverse)) {
            match Retained::prepare(shape.clone(), device, inverse) {
                Ok(prepared) => slot.boolean = Some(Box::new(prepared)),
                Err(error) => {
                    slot.boolean = None;
                    self.vector_errors.push((key, error));
                    return;
                }
            }
        }
        let Some(boundary) = slot.boolean.as_ref() else { return };
        let Some(bounds) = boundary.bounds else { return };
        let commands = boundary.commands();
        let (fill, stroke) = paint.style.paints(bounds);
        let paint_origin = Point64::new(bounds.x, bounds.y);
        let fill = fill.as_ref().map(|p| frame_paint(p, paint_origin));
        let stroke = stroke.map(|s| frame::Stroke {
            paint: frame_paint(&s.paint, paint_origin),
            width: f32_of(s.width),
            cap: s.cap,
            join: s.join,
            miter: f32_of(s.miter),
            dash: s.dash.into_iter().map(f32_of).collect(),
            offset: 0.0,
        });
        if fill.is_none() && stroke.is_none() {
            return;
        }
        let reach = stroke.as_ref().map_or(0.0, |s| f64::from(s.width) * 0.5 * f64::from(s.miter).max(2.0));
        let id = self.part_id(key, PartSlot::Vector);
        self.emit(
            id,
            PartKind::Path(PathPart { commands, fill_rule: paint.style.winding, fill, stroke }),
            Some(Aabb::of(bounds).expand(reach)),
        );
    }
}
