//! The faces one engine instance shapes with, each under a stable `u32`
//! id: the id a shaped glyph carries into paint, where
//! [`crate::paint::GlyphSource`] turns (face id, glyph id) back into an
//! outline (spec 09 §3.2 items 7–8).
//!
//! Ids follow BUNDLED_FONTS order, then one synthetic oblique (TX3) per
//! upright face whose weight has no italic face, in the same order. They are
//! part of the engine version: the same face has the same id on every
//! platform.

use super::bundled::{BUNDLED_FONTS, BundledFamily, BundledFonts, Style, choose_face};
use super::face::Face;
use super::font::{FontError, GlyphId};
use crate::paint::{GlyphOutline, GlyphSource};

/// A face's id in a [`FontRegistry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FaceId(pub u32);

/// One registered face and what TX2 and TX3 know it by.
#[derive(Debug, Clone)]
pub struct RegisteredFace {
    pub family: BundledFamily,
    pub weight: u16,
    pub style: Style,
    pub face: Face,
}

#[derive(Debug, Clone)]
pub struct FontRegistry {
    faces: Vec<RegisteredFace>,
}

impl FontRegistry {
    /// The BUNDLED_FONTS faces and their synthetic obliques.
    pub fn bundled() -> Result<FontRegistry, FontError> {
        let fonts = BundledFonts::load()?;
        let mut faces: Vec<RegisteredFace> = fonts
            .faces()
            .map(|(bundled, face)| RegisteredFace {
                family: bundled.family,
                weight: bundled.weight,
                style: if bundled.italic { Style::Italic } else { Style::Upright },
                face: face.clone(),
            })
            .collect();
        let obliques: Vec<RegisteredFace> = faces
            .iter()
            .filter(|entry| entry.style == Style::Upright)
            .filter(|entry| {
                !BUNDLED_FONTS
                    .iter()
                    .any(|b| b.family == entry.family && b.weight == entry.weight && b.italic)
            })
            .map(|entry| RegisteredFace {
                family: entry.family,
                weight: entry.weight,
                style: Style::SyntheticOblique,
                face: entry.face.clone().with_synthetic_oblique(),
            })
            .collect();
        faces.extend(obliques);
        Ok(FontRegistry { faces })
    }

    /// Every face in id order.
    pub fn faces(&self) -> &[RegisteredFace] {
        &self.faces
    }

    pub fn face(&self, id: FaceId) -> Option<&Face> {
        self.entry(id).map(|entry| &entry.face)
    }

    pub fn entry(&self, id: FaceId) -> Option<&RegisteredFace> {
        usize::try_from(id.0).ok().and_then(|index| self.faces.get(index))
    }

    /// The face TX2 and TX3 select in `family` for a weight and italic flag,
    /// or `None` when the family has no faces.
    pub fn select(&self, family: BundledFamily, weight: f64, italic: bool) -> Option<FaceId> {
        let weights = |style: Style| -> Vec<u16> {
            self.faces.iter().filter(|e| e.family == family && e.style == style).map(|e| e.weight).collect()
        };
        let weight = if weight.is_finite() { weight } else { 400.0 };
        let choice = choose_face(&weights(Style::Upright), &weights(Style::Italic), weight, italic)?;
        let index = self
            .faces
            .iter()
            .position(|e| e.family == family && e.weight == choice.weight && e.style == choice.style)?;
        u32::try_from(index).ok().map(FaceId)
    }

    /// The outline of a glyph in em units, y down, the synthetic oblique
    /// applied; empty for an unknown face or glyph.
    pub fn outline(&self, face: u32, glyph: u32) -> GlyphOutline {
        let (Some(face), Ok(glyph)) = (self.face(FaceId(face)), u16::try_from(glyph)) else {
            return GlyphOutline::default();
        };
        match face.outline(GlyphId(glyph)) {
            Ok(commands) => GlyphOutline { commands, color_layers: None },
            Err(_) => GlyphOutline::default(),
        }
    }
}

impl GlyphSource for &FontRegistry {
    fn outline(&mut self, face: u32, glyph: u32) -> GlyphOutline {
        FontRegistry::outline(self, face, glyph)
    }
}
