//! Decoder-to-renderer pixels: no new engine Frame and no media bytes in core.

use super::{Mat3, PixelRect, RenderError, RenderReport, Renderer, Skipped};
use desen_frame::{Frame, ImageResource, Layer, PartKind, Rect, Resource, Size};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaError {
    UnknownResource(u64),
    SizeMismatch { resource: u64, expected: Size, actual: Size },
    InvalidPixels(u64),
    NoCurrentFrame,
    Render(RenderError),
}

impl Renderer {
    /// Repaints the caller's retained current scene after a decoder update.
    /// `frame` is the last core Frame already rendered, not a newly minted
    /// Frame. This does not replay its resource-add/remove deltas.
    /// Removed media ids reject late decoder frames before changing pixels.
    pub fn render_media(
        &mut self,
        frame: &Frame,
        image: ImageResource,
        pixels: &mut [u8],
    ) -> Result<RenderReport, MediaError> {
        let id = image.id;
        let expected = self.media.get(&id).copied().ok_or(MediaError::UnknownResource(id))?;
        let actual = Size { width: image.width, height: image.height };
        if actual != expected {
            return Err(MediaError::SizeMismatch { resource: id, expected, actual });
        }
        let bytes = (image.width as usize).checked_mul(image.height as usize).and_then(|n| n.checked_mul(4));
        if image.width == 0 || image.height == 0 || bytes != Some(image.pixels.len()) {
            return Err(MediaError::InvalidPixels(id));
        }
        if self.last_size != Some(frame.size) {
            return Err(MediaError::NoCurrentFrame);
        }
        let damage = media_damage(frame, id);
        self.images.insert(id, image);
        self.skipped = Skipped::NONE;
        self.opaque.clear();
        let result = self.paint_frame_damage(frame, pixels, &damage);
        if result.is_err() {
            self.last_size = None;
        }
        result.map_err(MediaError::Render)
    }
}

/// Conservative dependency damage. A plain media quad damages only its
/// projected footprint. Spatial effects or masks require the complete
/// dependent scene until their precise sampling bounds are available.
fn media_damage(frame: &Frame, id: u64) -> Vec<Rect> {
    let full = || vec![Rect::new(0.0, 0.0, frame.size.width as f32, frame.size.height as f32)];
    let extent = PixelRect::new(
        0,
        0,
        frame.size.width.min(i32::MAX as u32) as i32,
        frame.size.height.min(i32::MAX as u32) as i32,
    );
    let mut pending: Vec<(&Layer, Mat3)> = vec![(&frame.root, Mat3::IDENTITY)];
    let mut damage = Vec::new();
    let mut spatial = false;
    let mut referenced = false;
    let mut unbounded = false;
    while let Some((layer, parent)) = pending.pop() {
        let m = parent.mul(&Mat3::from_frame(&layer.transform));
        spatial |= layer.mask.is_some() || layer.blur > 0.0 || layer.backdrop.is_some();
        if let Some(mask) = layer.mask.as_deref() {
            pending.push((mask, m));
        }
        for part in &layer.parts {
            match &part.kind {
                PartKind::Layer(child) => pending.push((child, m)),
                PartKind::Image(image) if image.image == id => {
                    referenced = true;
                    let d = image.dest;
                    match m.box_bounds([
                        f64::from(d.x),
                        f64::from(d.y),
                        f64::from(d.x) + f64::from(d.width),
                        f64::from(d.y) + f64::from(d.height),
                    ]) {
                        Some(rect) => {
                            let rect = rect.intersect(&extent);
                            if !rect.is_empty() {
                                damage.push(Rect::new(
                                    rect.x0 as f32,
                                    rect.y0 as f32,
                                    rect.width() as f32,
                                    rect.height() as f32,
                                ));
                            }
                        }
                        None => unbounded = true,
                    }
                }
                _ => {}
            }
        }
    }
    if referenced && (spatial || unbounded) { full() } else { damage }
}

/// Resource metadata is owned by the renderer, not the decoder. A platform
/// must stop/cancel its decoder on Release; this registry also rejects a
/// frame that arrives after that cancellation.
pub(super) fn register(renderer: &mut Renderer, resource: &Resource) {
    if let Resource::Media(media) = resource {
        renderer.media.insert(media.id, Size { width: media.width, height: media.height });
    }
}
