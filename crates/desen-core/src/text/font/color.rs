//! COLR v0 layers and the default CPAL palette. References are checked at
//! load; a foreground layer stays a foreground reference until paint.
use super::reader::{u16_at, u32_at};
use super::{FontError, GlyphId};
use desen_frame::{LayerColor, Rgba8};

#[derive(Debug, Clone)]
pub(crate) struct ColorGlyphs {
    bases: Vec<(u16, usize, usize)>,
    layers: Vec<(u16, u16)>,
    palette: Vec<Rgba8>,
}
fn bad() -> FontError {
    FontError::Malformed("COLR/CPAL")
}
fn word(data: &[u8], at: usize) -> Result<u16, FontError> {
    u16_at(data, at).ok_or_else(bad)
}
fn offset(data: &[u8], at: usize) -> Result<usize, FontError> {
    usize::try_from(u32_at(data, at).ok_or_else(bad)?).map_err(|_| bad())
}
impl ColorGlyphs {
    pub(crate) fn parse(colr: &[u8], cpal: &[u8], glyphs: u16) -> Result<Self, FontError> {
        if word(colr, 0)? != 0 {
            return Err(FontError::Unsupported("COLR version"));
        }
        let version = word(cpal, 0)?;
        if version > 1 {
            return Err(FontError::Unsupported("CPAL version"));
        }
        let entries = usize::from(word(cpal, 2)?);
        let palettes = usize::from(word(cpal, 4)?);
        let records = usize::from(word(cpal, 6)?);
        let colors = offset(cpal, 8)?;
        if entries == 0 || palettes == 0 || records < entries {
            return Err(bad());
        }
        let end = colors.checked_add(records.checked_mul(4).ok_or_else(bad)?).ok_or_else(bad)?;
        if end > cpal.len() {
            return Err(bad());
        }
        for i in 0..palettes {
            let first = usize::from(word(cpal, 12 + i * 2)?);
            if first + entries > records {
                return Err(bad());
            }
        }
        if version == 1 {
            let at = 12 + palettes * 2;
            for (field, n, width) in [(0, palettes, 4), (4, palettes, 2), (8, entries, 2)] {
                let off = offset(cpal, at + field)?;
                if off != 0 && off.checked_add(n * width).is_none_or(|end| end > cpal.len()) {
                    return Err(bad());
                }
            }
        }
        let first = usize::from(word(cpal, 12)?);
        let mut palette = Vec::with_capacity(entries);
        for i in 0..entries {
            let p = colors + (first + i) * 4;
            let b = cpal.get(p..p + 4).ok_or_else(bad)?;
            palette.push(Rgba8 { r: b[2], g: b[1], b: b[0], a: b[3] });
        }
        let n = usize::from(word(colr, 2)?);
        let base = offset(colr, 4)?;
        let layer = offset(colr, 8)?;
        let layer_count = usize::from(word(colr, 12)?);
        if base.checked_add(n * 6).is_none_or(|end| end > colr.len())
            || layer.checked_add(layer_count * 4).is_none_or(|end| end > colr.len())
        {
            return Err(bad());
        }
        let mut bases = Vec::with_capacity(n);
        let mut last = None;
        for i in 0..n {
            let p = base + i * 6;
            let glyph = word(colr, p)?;
            let first = usize::from(word(colr, p + 2)?);
            let count = usize::from(word(colr, p + 4)?);
            if glyph >= glyphs || last.is_some_and(|g| g >= glyph) || first + count > layer_count {
                return Err(bad());
            }
            last = Some(glyph);
            bases.push((glyph, first, count));
        }
        let mut layers = Vec::with_capacity(layer_count);
        for i in 0..layer_count {
            let p = layer + i * 4;
            let glyph = word(colr, p)?;
            let index = word(colr, p + 2)?;
            if glyph >= glyphs || (index != 0xffff && usize::from(index) >= entries) {
                return Err(bad());
            }
            layers.push((glyph, index));
        }
        Ok(Self { bases, layers, palette })
    }
    pub(crate) fn layers(&self, glyph: GlyphId) -> Option<impl Iterator<Item = (GlyphId, LayerColor)> + '_> {
        let at = self.bases.binary_search_by_key(&glyph.0, |&(g, _, _)| g).ok()?;
        let (_, first, n) = self.bases[at];
        (n != 0).then(|| {
            self.layers[first..first + n].iter().map(|&(g, index)| {
                (
                    GlyphId(g),
                    if index == 0xffff {
                        LayerColor::Foreground
                    } else {
                        LayerColor::Rgba(self.palette[usize::from(index)])
                    },
                )
            })
        })
    }
    pub(crate) fn retained_heap_bytes(&self) -> usize {
        self.bases.capacity() * std::mem::size_of::<(u16, usize, usize)>()
            + self.layers.capacity() * std::mem::size_of::<(u16, u16)>()
            + self.palette.capacity() * std::mem::size_of::<Rgba8>()
    }
}
