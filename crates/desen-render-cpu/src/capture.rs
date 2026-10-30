//! One requested, already-painted isolated layer. Pixels come from the normal
//! window traversal after its resources, backdrop, filters, blur and mask;
//! nothing replays a subtree against a guessed or transparent backdrop.

use super::{PixelRect, RenderError, RenderReport, Renderer};
use crate::composite::{Surface, composite_layer};
use crate::paint::div255;
use crate::raster::Mask;
use desen_frame::{Blend, Frame};

/// A real layer's premultiplied RGBA8, before it composites into its parent.
/// Bounds are physical window/device pixels; bitmap row zero is bounds.y0.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerSnapshot {
    pub layer: u64,
    pub bounds: PixelRect,
    pub pixels: Vec<u8>,
}

#[derive(Debug)]
pub(super) struct Request {
    pub layer: u64,
    pub bounds: PixelRect,
    pub sample: Option<PixelRect>,
    pub visited: bool,
    pub snapshot: Option<LayerSnapshot>,
    pub projection: bool,
}

impl Renderer {
    /// Captures a detached real projection immediately after its ordinary
    /// window Frame was rendered. Resource deltas are never replayed. Its
    /// actual parent backdrop is the completed window, as for the final M2
    /// preview layer; only the detached root's final composite is suppressed.
    /// The visible target, damage/opaque state and media lifetime stay intact.
    pub fn capture_projection(
        &mut self,
        frame: &Frame,
        pixels: &mut [u8],
        layer: &desen_frame::Layer,
        bounds: PixelRect,
    ) -> Result<Option<LayerSnapshot>, RenderError> {
        if self.last_size != Some(frame.size)
            || self.capture.is_some()
            || !self.skipped.is_empty()
            || bounds.is_empty()
        {
            return Ok(None);
        }
        let expected = (frame.size.width as usize)
            .checked_mul(frame.size.height as usize)
            .and_then(|length| length.checked_mul(4))
            .ok_or(RenderError::TooLarge)?;
        if pixels.len() != expected {
            return Err(RenderError::BufferSize { expected, actual: pixels.len() });
        }
        super::effects::surface_len(bounds).map_err(|()| RenderError::TooLarge)?;
        let previous_sample = self.sample_rect;
        let previous_skipped = self.skipped;
        self.skipped = crate::Skipped::NONE;
        self.capture = Some(Box::new(Request {
            layer: layer.id,
            bounds,
            sample: None,
            visited: false,
            snapshot: None,
            projection: true,
        }));
        let result = {
            let mut targets = super::Targets {
                frame: Surface { data: pixels, rect: self.frame_rect, opaque: None, excess: None },
                layers: Vec::new(),
            };
            let mut open = Vec::new();
            self.paint_tree(layer, bounds, &mut targets, &mut open, None)
        };
        let snapshot = self.capture.take().and_then(|request| request.snapshot);
        let complete = self.skipped.is_empty();
        self.skipped = previous_skipped;
        self.sample_rect = previous_sample;
        result.map(|()| if complete { snapshot } else { None })
    }

    /// Renders the actual next window frame and captures one existing isolated
    /// layer from that same traversal. The caller keeps the normal window
    /// buffer and stream: resources/damage are consumed only once.
    ///
    /// The explicit request repaints the complete current target once so a
    /// previously undamaged layer has its real backdrop and decoder pixels.
    /// `bounds` is the caller's actual pre-window-clipped visual/effect extent.
    /// Only that isolation surface extends past the viewport; the normal
    /// parent/window composite retains its original clip.
    /// It neither changes normal render calls nor forces plain layers into a
    /// new isolation group. Missing, unpainted, nonisolated, empty or unavailable
    /// capture returns None; the normal window render/report still succeeds.
    pub fn render_capture(
        &mut self,
        frame: &Frame,
        pixels: &mut [u8],
        layer: u64,
        bounds: PixelRect,
    ) -> Result<(RenderReport, Option<LayerSnapshot>), RenderError> {
        self.capture = (!bounds.is_empty() && super::effects::surface_len(bounds).is_ok()).then(|| {
            Box::new(Request {
                layer,
                bounds,
                sample: None,
                visited: false,
                snapshot: None,
                projection: false,
            })
        });
        self.last_size = None;
        let rendered = self.render(frame, pixels);
        let snapshot = self.capture.take().and_then(|request| {
            if let Some(previous) = request.sample {
                self.sample_rect = previous;
            }
            request.snapshot
        });
        rendered.map(|report| {
            // A partial renderer result is not a successful portable image.
            let snapshot = if report.skipped.is_empty() { snapshot } else { None };
            (report, snapshot)
        })
    }

    pub(super) fn finish_capture_layer(&mut self, layer: u64) {
        if let Some(request) = self.capture.as_mut()
            && request.layer == layer
            && let Some(previous) = request.sample.take()
        {
            self.sample_rect = previous;
        }
    }
}

pub(super) struct Source<'a> {
    pub surface: Surface<'a>,
    pub area: PixelRect,
    pub clip: Option<&'a Mask>,
    pub opacity: u8,
}

pub(super) fn snapshot(layer: u64, source: Source<'_>) -> Option<LayerSnapshot> {
    let area = source.area.intersect(&source.surface.rect);
    let mut bounds = PixelRect::EMPTY;
    // Only the real source/clip/opacity determines the result's extent. This
    // avoids a second full-window allocation or copying unrelated siblings.
    for y in area.y0..area.y1 {
        for x in area.x0..area.x1 {
            let offset = (y - source.surface.rect.y0) as usize * source.surface.rect.width() as usize
                + (x - source.surface.rect.x0) as usize;
            let coverage = source.clip.map_or(source.opacity, |mask| {
                div255(u32::from(mask.at(x, y)) * u32::from(source.opacity)) as u8
            });
            if div255(u32::from(source.surface.data[offset * 4 + 3]) * u32::from(coverage)) != 0 {
                bounds = bounds.union(&PixelRect::new(x, y, x + 1, y + 1));
            }
        }
    }
    if bounds.is_empty() {
        return None;
    }
    // Same physical target bounds and fallible allocation as the actual
    // renderer. Capture has no component-specific size/tolerance exception.
    let length = bounds.area().checked_mul(4)?;
    let mut pixels = Vec::new();
    pixels.try_reserve_exact(length).ok()?;
    pixels.resize(length, 0);
    let mut output = Surface { data: &mut pixels, rect: bounds, opaque: None, excess: None };
    // Reuse the renderer's existing compositing owner for exact clip/opacity
    // rounding and actual backdrop replacement coverage. This is a copy of
    // one real intermediate, not another renderer or source composition.
    composite_layer(&mut output, &source.surface, bounds, source.clip, source.opacity, Blend::Normal);
    Some(LayerSnapshot { layer, bounds, pixels })
}
