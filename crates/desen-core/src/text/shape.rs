//! Shaping a run: text in one face at one size → positioned glyphs and a
//! cluster map for carets and hit testing.
//!
//! Each character maps to one glyph through `cmap` (`.notdef` when
//! unmapped); `GPOS` kerning and mark attachment, or the `kern` table,
//! position them. Glyphs come out in logical order, laid left to right.
//! Clusters are the caller's (grapheme clusters from UAX #29) or, by
//! default, single characters.

use super::face::Face;
use super::font::{FontError, GlyphId, PosGlyph, Positioner, Tag};

/// One positioned glyph, in px. The pen advances by `advance`; the glyph
/// is drawn at the pen plus (`x_offset`, `y_offset`), y growing downward.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShapedGlyph {
    pub glyph: GlyphId,
    /// Byte offset in the text where this glyph's cluster starts.
    pub cluster: usize,
    /// Actual originating scalar byte offset, before grapheme grouping.
    pub source: usize,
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
    /// Component geometry comes from physical increasing-coordinate GDEF
    /// positions, rather than logical unligated component measurements.
    pub physical_carets: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ShapedRun {
    /// Pixels per em.
    pub size: f64,
    /// A typed shaping fault; a faulty run never supplies substitute glyphs.
    pub error: Option<FontError>,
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

/// Whether all grapheme cuts in this exact, already-shaped input preserve
/// the glyphs and positioning of retained source. The certificate refers
/// to real cmap identities and the same active font programs as `shape`.
/// It never substitutes a successful sample or glyph-name heuristic.
pub(crate) fn independent_boundaries(face: &Face, text: &str, script: Tag) -> bool {
    let mut positioned: Vec<_> = text
        .chars()
        .map(|ch| {
            let glyph = face.glyph_index(ch).unwrap_or(GlyphId::NOTDEF);
            PosGlyph {
                glyph,
                class: face.glyph_class(glyph),
                advance: 0.0,
                x_offset: 0.0,
                y_offset: 0.0,
                attach: None,
            }
        })
        .collect();
    if face
        .font()
        .gsub
        .as_ref()
        .is_some_and(|gsub| !gsub.inactive_for(face.font(), positioned.iter().map(|g| g.glyph), script))
    {
        return false;
    }
    Positioner { font: face.font(), gdef_store: face.gdef_store() }
        .independent_boundaries(&mut positioned, script)
}

// Neutral source-work observation; identical on BASE and GREEN.
#[cfg(test)]
std::thread_local! {
    static SHAPE_SOURCE_LENGTHS: std::cell::RefCell<Option<Vec<usize>>> = const { std::cell::RefCell::new(None) };
}
#[cfg(test)]
pub(crate) fn begin_shape_source_lengths() {
    SHAPE_SOURCE_LENGTHS.with(|value| *value.borrow_mut() = Some(Vec::new()));
}
#[cfg(test)]
pub(crate) fn take_shape_source_lengths() -> Vec<usize> {
    SHAPE_SOURCE_LENGTHS.with(|value| value.borrow_mut().take().unwrap_or_default())
}

/// Shapes `text` in `face` at `size` px per em.
pub fn shape(face: &Face, size: f64, text: &str, options: &ShapeOptions<'_>) -> ShapedRun {
    #[cfg(test)]
    SHAPE_SOURCE_LENGTHS.with(|value| {
        if let Some(lengths) = value.borrow_mut().as_mut() {
            lengths.push(text.chars().count());
        }
    });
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
    let mut glyph_sources: Vec<usize> = Vec::with_capacity(text.len());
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
        glyph_sources.push(offset);
    }
    if let Some(gsub) = &face.font().gsub {
        let input: Vec<_> = glyphs.iter().zip(&glyph_sources).map(|(g, &c)| (g.glyph, c)).collect();
        let substituted = match gsub.substitute(face.font(), &input, options.script) {
            Ok(glyphs) => glyphs,
            Err(error) => {
                return ShapedRun {
                    size,
                    error: Some(error),
                    glyphs: Vec::new(),
                    clusters: Vec::new(),
                    advance: 0.0,
                };
            }
        };
        glyphs.clear();
        glyph_clusters.clear();
        glyph_sources.clear();
        for (glyph, cluster) in substituted {
            glyphs.push(PosGlyph {
                glyph,
                class: face.glyph_class(glyph),
                advance: face.advance(glyph),
                x_offset: 0.0,
                y_offset: 0.0,
                attach: None,
            });
            glyph_sources.push(cluster);
            let grapheme = starts.partition_point(|&start| start <= cluster).saturating_sub(1);
            glyph_clusters.push(starts.get(grapheme).copied().unwrap_or(0));
        }
        // Keep the caller's actual grapheme boundaries. Glyph source clusters
        // remain merged; GDEF or measured component geometry places carets.
    }
    Positioner { font: face.font(), gdef_store: face.gdef_store() }.position(&mut glyphs, options.script);

    let shaped: Vec<ShapedGlyph> = glyphs
        .iter()
        .zip(&glyph_clusters)
        .zip(&glyph_sources)
        .map(|((g, &cluster), &source)| ShapedGlyph {
            glyph: g.glyph,
            cluster,
            source,
            advance: g.advance * scale,
            x_offset: g.x_offset * scale,
            // Adding +0 turns a negated zero into +0 (spec 07 §14.7).
            y_offset: -g.y_offset * scale + 0.0,
        })
        .collect();

    let mut clusters = Vec::with_capacity(starts.len());
    let mut pen = 0.0;
    let mut first = 0;
    let mut glyph_start = 0;
    while first < starts.len() {
        let start = starts[first];
        let mut glyph_end = glyph_start;
        let mut advance = 0.0;
        while let Some(g) = shaped.get(glyph_end).filter(|g| g.cluster == start) {
            advance += g.advance;
            glyph_end += 1;
        }
        let next_source = shaped.get(glyph_end).map_or(text.len(), |g| g.cluster);
        let mut last = first + 1;
        while last < starts.len() && starts[last] < next_source {
            last += 1;
        }
        let components = last - first;
        let mut carets = None;
        let mut physical_carets = false;
        if components > 1 {
            // A real covered ligature may coexist with zero-advance marks.
            let actual =
                shaped[glyph_start..glyph_end].iter().filter(|g| g.advance != 0.0).collect::<Vec<_>>();
            if actual.len() == 1 {
                match face.ligature_carets(actual[0].glyph, size) {
                    Ok(Some(mut values)) if values.len() + 1 == components => {
                        for value in &mut values {
                            *value += actual[0].x_offset;
                        }
                        // OpenType specifies increasing coordinates, not a
                        // fabricated 0..advance restriction. Preserve authored
                        // coordinates, including equal/overhanging positions.
                        if values.windows(2).any(|w| w[0] > w[1]) {
                            return ShapedRun {
                                size,
                                error: Some(FontError::Malformed("GDEF caret order")),
                                glyphs: Vec::new(),
                                clusters: Vec::new(),
                                advance: 0.0,
                            };
                        }
                        carets = Some(values);
                        physical_carets = true;
                    }
                    Err(error) => {
                        return ShapedRun {
                            size,
                            error: Some(error),
                            glyphs: Vec::new(),
                            clusters: Vec::new(),
                            advance: 0.0,
                        };
                    }
                    _ => {}
                }
            }
            if carets.is_none() {
                let mut component_advances = Vec::with_capacity(components);
                for k in first..last {
                    let end = starts.get(k + 1).copied().unwrap_or(text.len());
                    // A single actual grapheme prevents recursion across its
                    // own scalar marks, while preserving real GSUB/GPOS inside.
                    let run = shape(
                        face,
                        size,
                        &text[starts[k]..end],
                        &ShapeOptions { script: options.script, clusters: &[0] },
                    );
                    if let Some(error) = run.error {
                        return ShapedRun {
                            size,
                            error: Some(error),
                            glyphs: Vec::new(),
                            clusters: Vec::new(),
                            advance: 0.0,
                        };
                    }
                    component_advances.push(run.advance);
                }
                let total: f64 = component_advances.iter().sum();
                let mut at = 0.0;
                let values = component_advances
                    .into_iter()
                    .take(components - 1)
                    .map(|part| {
                        at += part;
                        if total != 0.0 { advance * at / total } else { 0.0 }
                    })
                    .collect();
                carets = Some(values);
            }
        }
        let mut left = 0.0;
        for k in first..last {
            let right = if k + 1 == last {
                advance
            } else {
                carets.as_ref().and_then(|v| v.get(k - first)).copied().unwrap_or(advance)
            };
            let own_start = if k == first { glyph_start } else { glyph_end };
            clusters.push(Cluster {
                start: starts[k],
                end: starts.get(k + 1).copied().unwrap_or(text.len()),
                glyph_start: own_start,
                glyph_end,
                x: pen + left,
                advance: right - left,
                physical_carets,
            });
            left = right;
        }
        pen += advance;
        first = last;
        glyph_start = glyph_end;
    }
    ShapedRun { size, error: None, glyphs: shaped, clusters, advance: pen }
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
