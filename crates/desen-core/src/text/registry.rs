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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_follow_bundled_fonts_then_the_synthetic_obliques() {
        let fonts = FontRegistry::bundled().unwrap();
        let described: Vec<(BundledFamily, u16, Style)> =
            fonts.faces().iter().map(|e| (e.family, e.weight, e.style)).collect();
        let mut expected: Vec<(BundledFamily, u16, Style)> = BUNDLED_FONTS
            .iter()
            .map(|b| (b.family, b.weight, if b.italic { Style::Italic } else { Style::Upright }))
            .collect();
        expected.push((BundledFamily::Mono, 400, Style::SyntheticOblique));
        assert_eq!(described, expected);
        assert_eq!(fonts.select(BundledFamily::Sans, 400.0, false), Some(FaceId(0)));
        assert_eq!(fonts.select(BundledFamily::Sans, 600.0, true), Some(FaceId(6)));
        assert_eq!(
            fonts.select(BundledFamily::Mono, 700.0, false),
            Some(FaceId(8)),
            "TX2: mono has only 400"
        );
        assert_eq!(fonts.select(BundledFamily::Mono, 400.0, true), Some(FaceId(9)), "TX3: synthetic oblique");
        assert_eq!(fonts.select(BundledFamily::Sans, f64::NAN, false), Some(FaceId(0)));
        assert!(fonts.face(FaceId(9)).unwrap().is_synthetic_oblique());
        assert!(fonts.face(FaceId(10)).is_none());
    }

    #[test]
    fn outlines_come_from_the_face_and_are_empty_when_unknown() {
        let fonts = FontRegistry::bundled().unwrap();
        let face = fonts.face(FaceId(0)).unwrap();
        let a = face.glyph_index('a').unwrap();
        let mut source: &FontRegistry = &fonts;
        let outline = GlyphSource::outline(&mut source, 0, u32::from(a.0));
        assert_eq!(outline.commands, face.outline(a).unwrap());
        assert!(!outline.commands.is_empty() && outline.color_layers.is_none());
        // The oblique shears the upright outline.
        let oblique = fonts.outline(9, u32::from(fonts.face(FaceId(8)).unwrap().glyph_index('l').unwrap().0));
        let upright = fonts.outline(8, u32::from(fonts.face(FaceId(8)).unwrap().glyph_index('l').unwrap().0));
        assert_eq!(oblique.commands.len(), upright.commands.len());
        assert_ne!(oblique.commands, upright.commands);
        assert_eq!(fonts.outline(99, 1), GlyphOutline::default());
        assert_eq!(fonts.outline(0, 70_000), GlyphOutline::default());
        assert_eq!(fonts.outline(0, 60_000), GlyphOutline::default());
    }
}
