//! Image placement into actual paint bounds (IM2–IM3).
use super::Rect64;
pub use crate::raster::{DecodeError, Pixels, Resolved as ResolvedImage};
pub use crate::runtime::images::Catalog;
use crate::value::Value;
use desen_frame::Sampling;
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq)]
pub enum ImageContent {
    Pixels(Rc<Pixels>),
    /// Only native decoder identity and dimensions cross Core's paint path.
    Media {
        id: u64,
        width: u32,
        height: u32,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Image {
    pub content: ImageContent,
    pub source: Rect64,
    pub dest: Rect64,
    pub sampling: Sampling,
    pub addressing: desen_frame::ImageAddress,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fit {
    Cover,
    Contain,
    Stretch,
    Natural,
    Tile,
}

impl ResolvedImage {
    /// Crop is a fractional source rectangle. Alignment is already mirrored
    /// from logical start/end into physical fractions by the caller.
    pub fn place(
        &self,
        box_rect: Rect64,
        crop: Option<Rect64>,
        fit: Fit,
        alignment: [f64; 2],
        sampling: Sampling,
    ) -> Option<Image> {
        if box_rect.width <= 0.0 || box_rect.height <= 0.0 {
            return None;
        }
        if fit == Fit::Tile {
            let width = f64::from(self.pixels.width);
            let height = f64::from(self.pixels.height);
            let scale = [width / self.natural_width, height / self.natural_height];
            let anchor = [
                (box_rect.width - self.natural_width) * alignment[0].clamp(0.0, 1.0),
                (box_rect.height - self.natural_height) * alignment[1].clamp(0.0, 1.0),
            ];
            return Some(Image {
                content: ImageContent::Pixels(self.pixels.clone()),
                source: Rect64::new(
                    (-anchor[0] * scale[0]).rem_euclid(width),
                    (-anchor[1] * scale[1]).rem_euclid(height),
                    box_rect.width * scale[0],
                    box_rect.height * scale[1],
                ),
                dest: box_rect,
                sampling,
                addressing: desen_frame::ImageAddress::Repeat,
            });
        }
        let crop = crop.unwrap_or(Rect64::new(0.0, 0.0, 1.0, 1.0));
        if ![crop.x, crop.y, crop.width, crop.height].iter().all(|v| v.is_finite()) {
            return None;
        }
        let (x, y) = (crop.x.clamp(0.0, 1.0), crop.y.clamp(0.0, 1.0));
        let (w, h) = (crop.width.max(0.0).min(1.0 - x), crop.height.max(0.0).min(1.0 - y));
        if w == 0.0 || h == 0.0 {
            return None;
        }
        let source = Rect64::new(
            x * f64::from(self.pixels.width),
            y * f64::from(self.pixels.height),
            w * f64::from(self.pixels.width),
            h * f64::from(self.pixels.height),
        );
        let (nw, nh) = (self.natural_width * w, self.natural_height * h);
        let (source, dest) = place_rect(source, (nw, nh), box_rect, fit, alignment)?;
        Some(Image {
            content: ImageContent::Pixels(self.pixels.clone()),
            source,
            dest,
            sampling,
            addressing: desen_frame::ImageAddress::Clamp,
        })
    }
}

pub fn crop(value: &Value) -> Option<Rect64> {
    let Value::Record(record) = value else {
        return None;
    };
    let field = |key| match record.get(key) {
        Some(Value::Number(n)) if n.is_finite() => Some(*n),
        _ => None,
    };
    Some(Rect64::new(field("x")?, field("y")?, field("width")?, field("height")?))
}
impl ResolvedImage {
    pub fn cropped_size(&self, crop: Option<Rect64>) -> (f64, f64) {
        let crop = crop.unwrap_or(Rect64::new(0.0, 0.0, 1.0, 1.0));
        let x = crop.x.clamp(0.0, 1.0);
        let y = crop.y.clamp(0.0, 1.0);
        (
            self.natural_width * crop.width.max(0.0).min(1.0 - x),
            self.natural_height * crop.height.max(0.0).min(1.0 - y),
        )
    }
}

fn place_rect(
    mut source: Rect64,
    natural: (f64, f64),
    box_rect: Rect64,
    fit: Fit,
    alignment: [f64; 2],
) -> Option<(Rect64, Rect64)> {
    if !box_rect.has_area() || natural.0 <= 0.0 || natural.1 <= 0.0 {
        return None;
    }
    let (nw, nh) = natural;
    let scale = match fit {
        Fit::Cover => (box_rect.width / nw).max(box_rect.height / nh),
        Fit::Contain => (box_rect.width / nw).min(box_rect.height / nh),
        Fit::Natural | Fit::Tile => 1.0,
        Fit::Stretch => 0.0,
    };
    let (dw, dh) =
        if fit == Fit::Stretch { (box_rect.width, box_rect.height) } else { (nw * scale, nh * scale) };
    let ax = alignment[0].clamp(0.0, 1.0);
    let ay = alignment[1].clamp(0.0, 1.0);
    let mut dest = Rect64::new(
        box_rect.x + (box_rect.width - dw) * ax,
        box_rect.y + (box_rect.height - dh) * ay,
        dw,
        dh,
    );
    // Every image clips to its content box, including natural/cover.
    let clipped = Rect64::new(
        dest.x.max(box_rect.x),
        dest.y.max(box_rect.y),
        (dest.right().min(box_rect.right()) - dest.x.max(box_rect.x)).max(0.0),
        (dest.bottom().min(box_rect.bottom()) - dest.y.max(box_rect.y)).max(0.0),
    );
    if !clipped.has_area() {
        return None;
    }
    source.x += (clipped.x - dest.x) / dest.width * source.width;
    source.y += (clipped.y - dest.y) / dest.height * source.height;
    source.width *= clipped.width / dest.width;
    source.height *= clipped.height / dest.height;
    dest = clipped;
    Some((source, dest))
}

impl Image {
    pub(crate) fn media(
        id: u64,
        width: u32,
        height: u32,
        box_rect: Rect64,
        fit: Fit,
        alignment: [f64; 2],
    ) -> Option<Self> {
        if width == 0 || height == 0 || fit == Fit::Tile {
            return None;
        }
        let source = Rect64::new(0.0, 0.0, f64::from(width), f64::from(height));
        let (source, dest) =
            place_rect(source, (f64::from(width), f64::from(height)), box_rect, fit, alignment)?;
        Some(Self {
            content: ImageContent::Media { id, width, height },
            source,
            dest,
            sampling: Sampling::Smooth,
            addressing: desen_frame::ImageAddress::Clamp,
        })
    }
}
