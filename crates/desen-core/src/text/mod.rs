//! Fonts and shaping (schema/02 TX1–TX5, spec 02 §7.5–§7.6, 07 §17).
//!
//! - `font`: a TrueType parser with variable-font instancing.
//! - `face`: a font at one instance, its metrics and glyph outlines as
//!   Frame commands (em units, y down; spec 09 §3.2 item 8).
//! - `bundled`: BUNDLED_FONTS and face selection (TX2, TX3).
//! - `shape`: glyphs, positions and clusters for a run of text.

pub mod bundled;
pub mod face;
pub mod font;
pub mod shape;

pub use bundled::{
    BUNDLED_FONTS, BundledFace, BundledFamily, BundledFonts, FaceChoice, Style, choose_face, match_weight,
};
pub use face::{Face, FaceMetrics, LineMetrics, SYNTHETIC_OBLIQUE_SHEAR, outline_commands};
pub use font::{Axis, Font, FontError, FontMetrics, GlyphClass, GlyphId, OutlinePoint, RawOutline, Tag};
pub use shape::{Cluster, ShapeOptions, ShapedGlyph, ShapedRun, advance, fallback_face, shape};

#[cfg(test)]
mod tests;
