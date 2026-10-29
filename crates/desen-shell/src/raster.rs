//! The renderer boundary (spec 09 §3) and the CPU renderer behind it.

#![forbid(unsafe_code)]

use desen_frame::{Frame, ImageResource};
use desen_render_cpu::Renderer;

/// A renderer (spec 09 §3).
pub trait Raster {
    /// Paints `frame` into `pixels`: premultiplied RGBA8, row-major,
    /// `frame.size` large. The buffer holds the previous frame of the same
    /// size, so only the damage needs painting.
    fn render(&mut self, frame: &Frame, pixels: &mut [u8]);

    /// A decoder-owned frame repaints the retained scene without a core
    /// message or new Frame. None explicitly means this renderer lacks it.
    fn media(
        &mut self,
        _frame: &Frame,
        _image: ImageResource,
        _pixels: &mut [u8],
    ) -> Option<crate::pixels::PixelRect> {
        None
    }

    /// True only when every pixel in the region is known to have alpha 255.
    fn pixels_opaque(&self, _rect: crate::pixels::PixelRect) -> bool {
        false
    }
}

impl Raster for Renderer {
    fn media(
        &mut self,
        frame: &Frame,
        image: ImageResource,
        pixels: &mut [u8],
    ) -> Option<crate::pixels::PixelRect> {
        let report = Renderer::render_media(self, frame, image, pixels).ok()?;
        let painted = report.painted;
        Some(crate::pixels::PixelRect {
            x: u32::try_from(painted.x0).ok()?,
            y: u32::try_from(painted.y0).ok()?,
            width: u32::try_from(painted.width()).ok()?,
            height: u32::try_from(painted.height()).ok()?,
        })
    }

    fn pixels_opaque(&self, rect: crate::pixels::PixelRect) -> bool {
        let Some(x1) = rect.x.checked_add(rect.width).and_then(|n| i32::try_from(n).ok()) else {
            return false;
        };
        let Some(y1) = rect.y.checked_add(rect.height).and_then(|n| i32::try_from(n).ok()) else {
            return false;
        };
        Renderer::pixels_opaque(self, desen_render_cpu::PixelRect::new(rect.x as i32, rect.y as i32, x1, y1))
    }

    fn render(&mut self, frame: &Frame, pixels: &mut [u8]) {
        // The host sizes the buffer from `frame.size`, so a size error is a
        // host bug; the renderer reports it without touching the pixels,
        // and the next frame repaints everything.
        if self.render(frame, pixels).is_err() {
            self.invalidate();
        }
    }
}

#[cfg(test)]
mod tests {
    use desen_frame::{
        Borders, Frame, Layer, NO_RADII, Paint, Part, PartKind, Rect, RectPart, Resources, Rgba8, Size,
    };

    use super::*;

    #[test]
    fn paints_through_the_raster_boundary() {
        let mut root = Layer::plain(1);
        root.parts.push(Part {
            id: 2,
            kind: PartKind::Rect(RectPart {
                bounds: Rect::new(0.0, 0.0, 2.0, 2.0),
                radii: NO_RADII,
                fill: Some(Paint::Solid(Rgba8::new(255, 0, 0, 255))),
                borders: Borders::none(),
                shadows: Vec::new(),
            }),
        });
        let frame = Frame {
            size: Size { width: 2, height: 2 },
            root,
            resources: Resources::default(),
            damage: vec![Rect::new(0.0, 0.0, 2.0, 2.0)],
        };
        let mut pixels = vec![0u8; 16];
        Raster::render(&mut Renderer::new(), &frame, &mut pixels);
        assert_eq!(&pixels[..4], &[255, 0, 0, 255]);
    }
}
