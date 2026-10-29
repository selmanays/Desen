//! Glyph resources and a cache of rasterized glyph coverage.
//!
//! Glyphs are rasterized at their exact positions: the renderer never snaps
//! (09 §3.4). A cached mask is a pure function of its key (glyph, layer,
//! device pixels per em and the exact fraction of the device origin), so a
//! hit and a miss draw the same pixels.

use crate::geom::Mat3;
use crate::path::{Flattener, command_bounds};
use crate::raster::{Mask, Rasterizer};
use desen_frame::{Command, FillRule, GlyphResource};
use std::collections::BTreeMap;

/// Larger glyphs are drawn as paths every time.
const MAX_MASK_AREA: usize = 256 * 256;
/// The cache is emptied when its masks would exceed this many bytes.
const BUDGET_BYTES: usize = 16 << 20;
/// Glyph origins beyond this are outside any frame.
const MAX_ORIGIN: f64 = (1 << 24) as f64;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct GlyphKey {
    pub(crate) glyph: u64,
    /// 0 for the outline, `i + 1` for colour layer `i`.
    pub(crate) layer: u32,
    ppem_bits: u64,
    fraction_x_bits: u64,
    fraction_y_bits: u64,
}

/// A glyph origin in device space split into whole pixels and the fraction
/// in `[0, 1]` that the coverage is rasterized at.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Placement {
    pub(crate) x: i32,
    pub(crate) y: i32,
    fraction_x: f64,
    fraction_y: f64,
}

pub(crate) fn place(x: f64, y: f64) -> Option<Placement> {
    let split = |v: f64| -> Option<(i32, f64)> {
        if !v.is_finite() || v.abs() > MAX_ORIGIN {
            return None;
        }
        let whole = v.floor();
        Some((whole as i32, v - whole))
    };
    let (x, fraction_x) = split(x)?;
    let (y, fraction_y) = split(y)?;
    Some(Placement { x, y, fraction_x, fraction_y })
}

impl GlyphKey {
    pub(crate) fn new(glyph: u64, layer: u32, ppem: f64, at: Placement) -> GlyphKey {
        GlyphKey {
            glyph,
            layer,
            ppem_bits: ppem.to_bits(),
            fraction_x_bits: at.fraction_x.to_bits(),
            fraction_y_bits: at.fraction_y.to_bits(),
        }
    }
}

#[derive(Debug)]
pub(crate) enum Entry {
    /// Coverage relative to the glyph's whole-pixel origin.
    Mask(Mask),
    /// Too large to cache; drawn as a path.
    TooLarge,
}

#[derive(Debug, Default)]
pub(crate) struct GlyphCache {
    entries: BTreeMap<GlyphKey, Entry>,
    bytes: usize,
}

impl GlyphCache {
    /// The entry for `key`, rasterizing `outline` on a miss.
    pub(crate) fn get_or_insert(
        &mut self,
        key: GlyphKey,
        outline: &Outline<'_>,
        flattener: &mut Flattener,
        raster: &mut Rasterizer,
    ) -> &Entry {
        if !self.entries.contains_key(&key) {
            let entry = render(key, outline, flattener, raster);
            let size = match &entry {
                Entry::Mask(m) => m.data.len() + 64,
                Entry::TooLarge => 64,
            };
            if self.bytes + size > BUDGET_BYTES {
                self.entries.clear();
                self.bytes = 0;
            }
            self.bytes += size;
            self.entries.insert(key, entry);
        }
        self.entries.get(&key).unwrap_or(&Entry::TooLarge)
    }

    pub(crate) fn remove_glyph(&mut self, glyph: u64) {
        let mut freed = 0;
        self.entries.retain(|k, e| {
            let keep = k.glyph != glyph;
            if !keep {
                freed += match e {
                    Entry::Mask(m) => m.data.len() + 64,
                    Entry::TooLarge => 64,
                };
            }
            keep
        });
        self.bytes = self.bytes.saturating_sub(freed);
    }

    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.entries.len()
    }
}

fn render(key: GlyphKey, outline: &Outline<'_>, flattener: &mut Flattener, raster: &mut Rasterizer) -> Entry {
    let ppem = f64::from_bits(key.ppem_bits);
    let m = Mat3::scale_translate(
        ppem,
        ppem,
        f64::from_bits(key.fraction_x_bits),
        f64::from_bits(key.fraction_y_bits),
    );
    let Some(bounds) = m.box_bounds(outline.em) else { return Entry::TooLarge };
    if bounds.area() > MAX_MASK_AREA || bounds.width() > 4096 || bounds.height() > 4096 {
        return Entry::TooLarge;
    }
    flattener.begin(&m, bounds);
    flattener.commands(outline.commands);
    if flattener.failed() {
        return Entry::TooLarge;
    }
    let mut mask = Mask::default();
    raster.fill(&flattener.edges, flattener.extent(), FillRule::NonZero, bounds, &mut mask);
    Entry::Mask(mask)
}

/// A glyph resource with the em boxes of its outline and colour layers.
#[derive(Debug)]
pub(crate) struct Glyph {
    pub(crate) resource: GlyphResource,
    pub(crate) outline: Shape,
    pub(crate) layers: Vec<Shape>,
}

impl Glyph {
    pub(crate) fn new(resource: GlyphResource) -> Glyph {
        let outline = Shape::of(&resource.commands);
        let layers = resource.color_layers.iter().flatten().map(|l| Shape::of(&l.commands)).collect();
        Glyph { resource, outline, layers }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Shape {
    /// No points: nothing to draw.
    Empty,
    /// A point is not finite: the outline is not drawn.
    NonFinite,
    /// The em box `[x0, y0, x1, y1]` of every point.
    Box([f64; 4]),
}

impl Shape {
    fn of(commands: &[Command]) -> Shape {
        if let Some(b) = command_bounds(commands) {
            return Shape::Box(b);
        }
        let points = commands.iter().any(|c| !matches!(c, Command::Close));
        if points { Shape::NonFinite } else { Shape::Empty }
    }
}

/// Glyph commands with their em box.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Outline<'a> {
    pub(crate) commands: &'a [Command],
    pub(crate) em: [f64; 4],
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::PixelRect;

    #[test]
    fn placement_keeps_the_exact_fraction() {
        let p = place(10.3, -0.25).unwrap();
        assert_eq!((p.x, p.y, p.fraction_y), (10, -1, 0.75));
        // Whole pixels and a fraction add up to the origin: nothing snaps.
        assert_eq!(f64::from(p.x) + p.fraction_x, 10.3);
        let p = place(10.9, 0.0).unwrap();
        assert_eq!((p.x, p.y, p.fraction_y), (10, 0, 0.0));
        assert_eq!(f64::from(p.x) + p.fraction_x, 10.9);
        assert!(place(f64::NAN, 0.0).is_none());
        assert!(place(1e30, 0.0).is_none());
    }

    #[test]
    fn cache_keeps_one_mask_per_key_until_the_glyph_is_removed() {
        let p = |x, y| desen_frame::Point { x, y };
        let commands = [
            Command::Move(p(0.0, -1.0)),
            Command::Line(p(1.0, -1.0)),
            Command::Line(p(1.0, 0.0)),
            Command::Line(p(0.0, 0.0)),
        ];
        assert_eq!(Shape::of(&commands), Shape::Box([0.0, -1.0, 1.0, 0.0]));
        assert_eq!(Shape::of(&[Command::Close]), Shape::Empty);
        assert_eq!(Shape::of(&[Command::Line(p(f32::NAN, 0.0))]), Shape::NonFinite);
        let square = Outline { commands: &commands, em: [0.0, -1.0, 1.0, 0.0] };
        let mut cache = GlyphCache::default();
        let mut flattener = Flattener::default();
        let mut raster = Rasterizer::default();
        let at = place(3.0, 10.0).unwrap();
        let key = GlyphKey::new(5, 0, 12.0, at);
        match cache.get_or_insert(key, &square, &mut flattener, &mut raster) {
            Entry::Mask(mask) => {
                assert_eq!(mask.rect, PixelRect::new(0, -12, 12, 0));
                assert!(mask.data.iter().all(|c| *c == 255));
            }
            Entry::TooLarge => panic!("a 12 px glyph is cached"),
        }
        cache.get_or_insert(key, &square, &mut flattener, &mut raster);
        assert_eq!(cache.len(), 1);
        let shifted = GlyphKey::new(5, 0, 12.0, place(3.5, 10.0).unwrap());
        match cache.get_or_insert(shifted, &square, &mut flattener, &mut raster) {
            Entry::Mask(mask) => assert_eq!(mask.at(0, -1), 128),
            Entry::TooLarge => panic!("a 12 px glyph is cached"),
        }
        assert_eq!(cache.len(), 2);
        cache.remove_glyph(6);
        assert_eq!(cache.len(), 2);
        cache.remove_glyph(5);
        assert_eq!(cache.len(), 0);
    }
}
