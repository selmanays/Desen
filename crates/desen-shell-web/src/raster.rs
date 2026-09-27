//! The CPU renderer behind the shell's [`Raster`] boundary.

#![forbid(unsafe_code)]

use desen_frame::Frame;
use desen_render_cpu::Renderer;

use crate::shell::Raster;

impl Raster for Renderer {
    fn render(&mut self, frame: &Frame, pixels: &mut [u8]) {
        // The shell sizes the buffer from `frame.size`, so a size error is a
        // shell bug; the renderer reports it without touching the pixels,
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
