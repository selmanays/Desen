//! BUNDLED_FONTS (spec 07 §17) and face selection by weight and style
//! (schema/02 TX2, TX3).

use super::face::Face;
use super::font::{Font, FontError, Tag};

/// Google Sans, upright, variable (`opsz`, `wght` 400–700, `GRAD`).
pub const SANS_UPRIGHT_BYTES: &[u8] = include_bytes!("../../fonts/google-sans.ttf");
/// Google Sans, italic, variable (`opsz`, `wght` 400–700, `GRAD`).
pub const SANS_ITALIC_BYTES: &[u8] = include_bytes!("../../fonts/google-sans-italic.ttf");
/// Liberation Mono 1.04, regular.
pub const MONO_REGULAR_BYTES: &[u8] = include_bytes!("../../fonts/liberation-mono.ttf");

/// An engine font family (TX1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum BundledFamily {
    Sans,
    Mono,
}

impl BundledFamily {
    pub fn name(self) -> &'static str {
        match self {
            BundledFamily::Sans => "sans",
            BundledFamily::Mono => "mono",
        }
    }

    pub fn from_name(name: &str) -> Option<BundledFamily> {
        match name {
            "sans" => Some(BundledFamily::Sans),
            "mono" => Some(BundledFamily::Mono),
            _ => None,
        }
    }
}

/// One face of BUNDLED_FONTS: a font file at a `wght` instance.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BundledFace {
    pub family: BundledFamily,
    pub weight: u16,
    pub italic: bool,
    pub bytes: &'static [u8],
}

const fn face(family: BundledFamily, weight: u16, italic: bool, bytes: &'static [u8]) -> BundledFace {
    BundledFace { family, weight, italic, bytes }
}

/// The faces the engine carries. `mono` 700 is not bundled yet (see
/// fonts/FONTS.md); TX2 then resolves `mono` 700 to 400.
pub const BUNDLED_FONTS: [BundledFace; 9] = [
    face(BundledFamily::Sans, 400, false, SANS_UPRIGHT_BYTES),
    face(BundledFamily::Sans, 500, false, SANS_UPRIGHT_BYTES),
    face(BundledFamily::Sans, 600, false, SANS_UPRIGHT_BYTES),
    face(BundledFamily::Sans, 700, false, SANS_UPRIGHT_BYTES),
    face(BundledFamily::Sans, 400, true, SANS_ITALIC_BYTES),
    face(BundledFamily::Sans, 500, true, SANS_ITALIC_BYTES),
    face(BundledFamily::Sans, 600, true, SANS_ITALIC_BYTES),
    face(BundledFamily::Sans, 700, true, SANS_ITALIC_BYTES),
    face(BundledFamily::Mono, 400, false, MONO_REGULAR_BYTES),
];

/// How the chosen face draws the requested style.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Style {
    Upright,
    Italic,
    /// The upright face sheared by SYNTHETIC_OBLIQUE (TX3).
    SyntheticOblique,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct FaceChoice {
    pub weight: u16,
    pub style: Style,
}

/// TX2: the weight among a family's upright faces that CSS font matching
/// picks for `requested`, or `None` when there are no faces.
pub fn match_weight(upright: &[u16], requested: f64) -> Option<u16> {
    let w = requested;
    let at_or_above = |from: f64, to: f64| {
        upright.iter().copied().filter(|&v| f64::from(v) >= from && f64::from(v) <= to).min()
    };
    let below = |limit: f64| upright.iter().copied().filter(|&v| f64::from(v) < limit).max();
    let at_or_below = |limit: f64| upright.iter().copied().filter(|&v| f64::from(v) <= limit).max();
    let above = |limit: f64| upright.iter().copied().filter(|&v| f64::from(v) > limit).min();
    if (400.0..=500.0).contains(&w) {
        at_or_above(w, 500.0).or_else(|| below(w)).or_else(|| above(500.0))
    } else if w < 400.0 {
        at_or_below(w).or_else(|| above(w))
    } else {
        at_or_above(w, f64::INFINITY).or_else(|| below(w))
    }
}

/// TX2 then TX3: the face for a weight and italic flag, given the weights
/// of a family's upright and italic faces.
pub fn choose_face(upright: &[u16], italic: &[u16], weight: f64, want_italic: bool) -> Option<FaceChoice> {
    let weight = match_weight(upright, weight)?;
    let style = match (want_italic, italic.contains(&weight)) {
        (false, _) => Style::Upright,
        (true, true) => Style::Italic,
        (true, false) => Style::SyntheticOblique,
    };
    Some(FaceChoice { weight, style })
}

/// The parsed BUNDLED_FONTS faces of one engine instance.
#[derive(Debug, Clone)]
pub struct BundledFonts {
    faces: Vec<(BundledFace, Face)>,
    /// Synthetic oblique variants of upright faces without an italic face.
    obliques: Vec<(BundledFamily, u16, Face)>,
}

impl BundledFonts {
    pub fn load() -> Result<BundledFonts, FontError> {
        let sans_upright = Font::from_static(SANS_UPRIGHT_BYTES)?;
        let sans_italic = Font::from_static(SANS_ITALIC_BYTES)?;
        let mono = Font::from_static(MONO_REGULAR_BYTES)?;
        let mut faces = Vec::with_capacity(BUNDLED_FONTS.len());
        for bundled in BUNDLED_FONTS {
            let font = match (bundled.family, bundled.italic) {
                (BundledFamily::Sans, false) => sans_upright.clone(),
                (BundledFamily::Sans, true) => sans_italic.clone(),
                (BundledFamily::Mono, _) => mono.clone(),
            };
            let face = Face::new(font, &[(Tag(*b"wght"), f64::from(bundled.weight))])?;
            faces.push((bundled, face));
        }
        let mut obliques = Vec::new();
        for (bundled, face) in &faces {
            let has_italic = faces
                .iter()
                .any(|(b, _)| b.family == bundled.family && b.weight == bundled.weight && b.italic);
            if !bundled.italic && !has_italic {
                obliques.push((bundled.family, bundled.weight, face.clone().with_synthetic_oblique()));
            }
        }
        Ok(BundledFonts { faces, obliques })
    }

    /// Every bundled face with its description.
    pub fn faces(&self) -> impl Iterator<Item = (&BundledFace, &Face)> {
        self.faces.iter().map(|(bundled, face)| (bundled, face))
    }

    fn weights(&self, family: BundledFamily, italic: bool) -> Vec<u16> {
        self.faces
            .iter()
            .filter(|(b, _)| b.family == family && b.italic == italic)
            .map(|(b, _)| b.weight)
            .collect()
    }

    /// The face TX2 and TX3 select for a weight and italic flag.
    pub fn select(&self, family: BundledFamily, weight: f64, italic: bool) -> Option<&Face> {
        let choice = choose_face(&self.weights(family, false), &self.weights(family, true), weight, italic)?;
        match choice.style {
            Style::Upright | Style::Italic => {
                let want_italic = choice.style == Style::Italic;
                self.faces
                    .iter()
                    .find(|(b, _)| b.family == family && b.weight == choice.weight && b.italic == want_italic)
                    .map(|(_, face)| face)
            }
            Style::SyntheticOblique => self
                .obliques
                .iter()
                .find(|(f, w, _)| *f == family && *w == choice.weight)
                .map(|(_, _, face)| face),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn weight_matching_follows_css() {
        let sans = [400, 500, 600, 700];
        assert_eq!(match_weight(&sans, 400.0), Some(400));
        assert_eq!(match_weight(&sans, 450.0), Some(500));
        assert_eq!(match_weight(&sans, 550.0), Some(600));
        assert_eq!(match_weight(&sans, 100.0), Some(400));
        assert_eq!(match_weight(&sans, 900.0), Some(700));
        assert_eq!(match_weight(&sans, 650.0), Some(700));
        let sparse = [300, 600];
        assert_eq!(match_weight(&sparse, 400.0), Some(300), "400..500 looks below before above 500");
        assert_eq!(match_weight(&sparse, 500.0), Some(300));
        assert_eq!(match_weight(&sparse, 350.0), Some(300));
        assert_eq!(match_weight(&sparse, 200.0), Some(300));
        assert_eq!(match_weight(&sparse, 501.0), Some(600));
        assert_eq!(match_weight(&[400], 700.0), Some(400));
        assert_eq!(match_weight(&[], 400.0), None);
    }

    #[test]
    fn italic_falls_back_to_synthetic_oblique() {
        assert_eq!(
            choose_face(&[400, 700], &[400], 700.0, true),
            Some(FaceChoice { weight: 700, style: Style::SyntheticOblique })
        );
        assert_eq!(
            choose_face(&[400, 700], &[400], 400.0, true),
            Some(FaceChoice { weight: 400, style: Style::Italic })
        );
        assert_eq!(
            choose_face(&[400], &[], 400.0, false),
            Some(FaceChoice { weight: 400, style: Style::Upright })
        );
    }
}
