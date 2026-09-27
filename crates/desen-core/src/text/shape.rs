//! Shaping a run: text in one face at one size → positioned glyphs and a
//! cluster map for carets and hit testing.
//!
//! Each character maps to one glyph through `cmap` (`.notdef` when
//! unmapped); `GPOS` kerning and mark attachment, or the `kern` table,
//! position them. Glyphs come out in logical order, laid left to right.
//! Clusters are the caller's (grapheme clusters from UAX #29) or, by
//! default, single characters.

use super::face::Face;
use super::font::{GlyphId, PosGlyph, Positioner, Tag};

/// One positioned glyph, in px. The pen advances by `advance`; the glyph
/// is drawn at the pen plus (`x_offset`, `y_offset`), y growing downward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapedGlyph {
    pub glyph: GlyphId,
    /// Byte offset in the text where this glyph's cluster starts.
    pub cluster: usize,
    pub advance: f64,
    pub x_offset: f64,
    pub y_offset: f64,
}

/// A cluster: the smallest unit carets stop at and hit testing returns.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Cluster {
    /// Byte range in the text.
    pub start: usize,
    pub end: usize,
    /// Range of glyph indices.
    pub glyph_start: usize,
    pub glyph_end: usize,
    /// Pen position at the start of the cluster and the cluster's advance,
    /// in px from the start of the run.
    pub x: f64,
    pub advance: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShapedRun {
    /// Pixels per em.
    pub size: f64,
    pub glyphs: Vec<ShapedGlyph>,
    pub clusters: Vec<Cluster>,
    /// Total advance in px.
    pub advance: f64,
}

impl ShapedRun {
    /// Each glyph's drawing position in px relative to the run's origin on
    /// the baseline, y growing downward.
    pub fn positions(&self) -> impl Iterator<Item = (GlyphId, f64, f64)> + '_ {
        self.glyphs.iter().scan(0.0, |pen, g| {
            let position = (g.glyph, *pen + g.x_offset, g.y_offset);
            *pen += g.advance;
            Some(position)
        })
    }

    /// The index of the cluster containing byte `offset`, if any.
    pub fn cluster_at(&self, offset: usize) -> Option<usize> {
        let index = self.clusters.partition_point(|c| c.end <= offset);
        self.clusters.get(index).filter(|c| c.start <= offset).map(|_| index)
    }

    /// The caret x in px before byte `offset`. An offset inside a cluster
    /// snaps to the cluster's start; the end of the text is the run's end.
    pub fn caret_x(&self, offset: usize) -> f64 {
        match self.cluster_at(offset) {
            Some(index) => self.clusters.get(index).map_or(self.advance, |c| c.x),
            None if self.clusters.first().is_some_and(|c| offset <= c.start) => 0.0,
            None => self.advance,
        }
    }

    /// The cluster boundary (byte offset) nearest to `x` px: a point on the
    /// first half of a cluster hits its start, on the second half its end.
    pub fn hit_test(&self, x: f64) -> usize {
        for cluster in &self.clusters {
            if x < cluster.x + cluster.advance / 2.0 {
                return cluster.start;
            }
        }
        self.clusters.last().map_or(0, |c| c.end)
    }
}

/// How to shape a run.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ShapeOptions<'a> {
    /// The run's OpenType script tag (`latn`, `grek`, `cyrl`, ...), from
    /// its Unicode script (UAX #24). It selects the language system whose
    /// `kern`, `mark` and `mkmk` features apply; a script the font lacks
    /// falls back to `DFLT`, then `latn`.
    pub script: Tag,
    /// Byte offsets where clusters start, ascending (grapheme cluster
    /// boundaries). Offset 0 always starts a cluster; offsets that are not
    /// character boundaries inside the text are ignored. Empty: every
    /// character is a cluster.
    pub clusters: &'a [usize],
}

impl Default for ShapeOptions<'_> {
    /// Latin, the main script of BUNDLED_FONTS: in Google Sans `DFLT`
    /// carries only part of the Latin kerning.
    fn default() -> Self {
        ShapeOptions { script: Tag(*b"latn"), clusters: &[] }
    }
}

impl<'a> ShapeOptions<'a> {
    pub fn script(script: &[u8; 4]) -> Self {
        ShapeOptions { script: Tag(*script), clusters: &[] }
    }

    pub fn with_clusters(self, clusters: &'a [usize]) -> Self {
        ShapeOptions { clusters, ..self }
    }
}

/// Shapes `text` in `face` at `size` px per em.
pub fn shape(face: &Face, size: f64, text: &str, options: &ShapeOptions<'_>) -> ShapedRun {
    let boundaries = options.clusters;
    let size = if size.is_finite() && size > 0.0 { size } else { 0.0 };
    let scale = size / face.units_per_em();
    let per_char = boundaries.is_empty();
    let mut starts: Vec<usize> = Vec::new();
    let mut boundary =
        boundaries.iter().copied().filter(|&b| b > 0 && b < text.len() && text.is_char_boundary(b));
    let mut next_boundary = boundary.next();
    let mut glyphs: Vec<PosGlyph> = Vec::with_capacity(text.len());
    let mut glyph_clusters: Vec<usize> = Vec::with_capacity(text.len());
    for (offset, c) in text.char_indices() {
        if per_char || offset == 0 {
            starts.push(offset);
        } else {
            let mut starts_here = false;
            while let Some(b) = next_boundary.filter(|&b| b <= offset) {
                starts_here |= b == offset;
                next_boundary = boundary.next();
            }
            if starts_here && starts.last() != Some(&offset) {
                starts.push(offset);
            }
        }
        let glyph = face.glyph_index(c).unwrap_or(GlyphId::NOTDEF);
        glyphs.push(PosGlyph {
            glyph,
            class: face.glyph_class(glyph),
            advance: face.advance(glyph),
            x_offset: 0.0,
            y_offset: 0.0,
            attach: None,
        });
        glyph_clusters.push(starts.last().copied().unwrap_or(0));
    }
    Positioner { font: face.font(), gdef_store: face.gdef_store() }.position(&mut glyphs, options.script);

    let shaped: Vec<ShapedGlyph> = glyphs
        .iter()
        .zip(&glyph_clusters)
        .map(|(g, &cluster)| ShapedGlyph {
            glyph: g.glyph,
            cluster,
            advance: g.advance * scale,
            x_offset: g.x_offset * scale,
            // Adding +0 turns a negated zero into +0 (spec 07 §14.7).
            y_offset: -g.y_offset * scale + 0.0,
        })
        .collect();

    let mut clusters = Vec::with_capacity(starts.len());
    let mut pen = 0.0;
    let mut glyph_index = 0;
    for (k, &start) in starts.iter().enumerate() {
        let end = starts.get(k + 1).copied().unwrap_or(text.len());
        let glyph_start = glyph_index;
        let mut advance = 0.0;
        while let Some(g) = shaped.get(glyph_index).filter(|g| g.cluster == start) {
            advance += g.advance;
            glyph_index += 1;
        }
        clusters.push(Cluster { start, end, glyph_start, glyph_end: glyph_index, x: pen, advance });
        pen += advance;
    }
    ShapedRun { size, glyphs: shaped, clusters, advance: pen }
}

/// The advance of `text` in px, kerning included.
pub fn advance(face: &Face, size: f64, text: &str, options: &ShapeOptions<'_>) -> f64 {
    shape(face, size, text, options).advance
}

/// TX4: the index in `chain` of the first face whose `cmap` maps every
/// character of `cluster`; the first face (whose `.notdef` is drawn) when
/// none does.
pub fn fallback_face(cluster: &str, chain: &[&Face]) -> usize {
    chain.iter().position(|face| face.covers(cluster)).unwrap_or(0)
}
