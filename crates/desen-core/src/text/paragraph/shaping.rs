//! Width-independent work: grapheme clusters, per-grapheme font fallback
//! (TX4), shaping per run of one face and script, the vertical metrics of
//! each face used (TX5), and the pen positions and line break opportunities
//! line breaking starts from.

use std::collections::BTreeMap;
use std::mem::size_of;
use std::rc::Rc;

use crate::text::bundled::BundledFamily;
use crate::text::font::{GlyphId, Tag};
use crate::text::registry::{FaceId, FaceLease, FontRegistry};
use crate::text::shape::{ShapeOptions, shape};
use crate::unicode::bidi::{self, Bidi};
use crate::unicode::{BreakKind, GeneralCategory, general_category, graphemes, line_break_opportunities};

use super::script::script_tags;
use super::style::{TextSpan, TextStyle};

/// The grapheme hangs past the line end at a soft wrap and does not count
/// toward fit (spaces other than no-break spaces, and tabs).
pub(super) const HANG: u8 = 1;
/// The grapheme is a word separator that `justify` stretches (TX8).
pub(super) const GAP: u8 = 2;
/// The grapheme is a line terminator (UAX #14 BK, CR, LF, NL): a hard break
/// that is never drawn.
pub(super) const TERMINATOR: u8 = 4;
/// No face of the chain covers the grapheme: it is drawn as one `.notdef`
/// of the requested family (TX4).
pub(super) const NOTDEF: u8 = 8;
/// Unicode Bidi_Control: participates in resolution, never a drawn glyph.
pub(super) const CONTROL: u8 = 16;

/// A face a paragraph uses, with its metrics at a styled range's size.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct UsedFace {
    pub id: FaceId,
    pub size: f64,
    pub ascent: f64,
    pub descent: f64,
    /// The half-leading box above and below the baseline (TX5).
    pub above: f64,
    pub below: f64,
    /// Top edge (down from the baseline) and thickness of the underline
    /// (`post`) and the strikethrough (`OS/2`) in px (TX7).
    pub underline: (f64, f64),
    pub strikeout: (f64, f64),
}

/// A glyph of a grapheme: `dx` from the grapheme's pen position and `dy`
/// from the baseline, down, in px.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct GlyphPiece {
    pub glyph: u16,
    pub mirrored: bool,
    pub dx: f64,
    pub dy: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Grapheme {
    /// Byte range in the text.
    pub start: usize,
    pub end: usize,
    /// Index into `Shaped::faces`.
    pub face: usize,
    pub style: usize,
    /// Range of `Shaped::glyphs`.
    pub glyph_start: usize,
    pub glyph_end: usize,
    pub advance: f64,
    pub flags: u8,
}

impl Grapheme {
    pub fn has(&self, flag: u8) -> bool {
        self.flags & flag != 0
    }
}

/// A short text shaped on its own: the ellipsis of TX10.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Piece {
    /// Index into `Shaped::faces`.
    pub face: usize,
    pub glyphs: Vec<GlyphPiece>,
    pub advance: f64,
}

/// What shaping reads of a style: the family, weight and italic flag that
/// choose the faces (TX1–TX4), the size, and the line height that sets each
/// face's line box (TX5). A text shapes the same in two styles whose
/// `ShapeStyle`s are equal, whatever their other leaves; numbers compare by
/// their bits, so equal `ShapeStyle`s are the same input. [`shape_text`]
/// sees the style only through it, so anything shaping comes to read (a
/// direction, font features) joins it and with it the shape cache's key.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(super) struct ShapeStyle {
    secure: bool,
    rtl: bool,
    family: BundledFamily,
    package_family: Option<crate::text::PackageFamilyId>,
    italic: bool,
    weight: u64,
    size: u64,
    line_height: Option<u64>,
}

impl ShapeStyle {
    pub fn of(style: &TextStyle) -> ShapeStyle {
        ShapeStyle {
            secure: style.secure,
            rtl: style.direction == crate::layout::Direction::Rtl,
            family: style.family,
            package_family: style.package_family,
            italic: style.italic,
            weight: style.weight.to_bits(),
            size: style.size.to_bits(),
            line_height: style.line_height.map(f64::to_bits),
        }
    }

    fn weight(&self) -> f64 {
        f64::from_bits(self.weight)
    }

    fn size(&self) -> f64 {
        f64::from_bits(self.size)
    }

    fn line_height(&self) -> Option<f64> {
        self.line_height.map(f64::from_bits)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ShapeRange {
    pub start: usize,
    pub end: usize,
    pub style: ShapeStyle,
}

pub(super) fn shape_ranges(spans: &[TextSpan], base: ShapeStyle) -> Vec<ShapeRange> {
    let mut ranges: Vec<ShapeRange> = Vec::new();
    for span in spans {
        let style = ShapeStyle::of(&span.style.sanitized());
        if style == base || span.start >= span.end {
            continue;
        }
        if let Some(last) = ranges.last_mut()
            && last.end == span.start
            && last.style == style
        {
            last.end = span.end;
        } else {
            ranges.push(ShapeRange { start: span.start, end: span.end, style });
        }
    }
    ranges
}

/// Text shaped with its base [`ShapeStyle`] and its range styles: everything that
/// depends neither on its box nor on the style leaves shaping does not
/// read. Paragraphs of the same text and shaping style can share one.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Shaped {
    pub error: Option<super::super::font::FontError>,
    pub secure: bool,
    pub text: Rc<str>,
    pub bidi: Bidi,
    pub visible_end: Vec<usize>,
    /// `faces[0]` is the requested family's face: it draws `.notdef`, sets
    /// the metrics of lines without drawn graphemes and gives decorations
    /// their metrics.
    pub faces: Vec<UsedFace>,
    pub face_leases: Vec<Option<FaceLease>>,
    pub ligatures: Vec<super::fragments::LigatureSpan>,
    pub graphemes: Vec<Grapheme>,
    pub glyphs: Vec<GlyphPiece>,
    /// "…" (U+2026) in the paragraph's style (TX10).
    pub ellipsis: Piece,
    pub ellipses: Vec<Piece>,
    /// The advance of a space: the width a selected line terminator shows.
    pub space: f64,
    /// `pen[i]`: the summed advances of the graphemes before `i`.
    pub pen: Vec<f64>,
    /// `fit_end[b]`: the boundary after the last grapheme before `b` that
    /// neither hangs nor terminates a line, or the paragraph start.
    pub fit_end: Vec<usize>,
    /// `next_word_break[b]`: the first boundary at or after `b` where
    /// UAX #14 allows a break, or `usize::MAX`.
    pub next_word_break: Vec<usize>,
}

impl Shaped {
    pub fn ellipsis_at(&self, g: usize) -> &Piece {
        self.graphemes.get(g).and_then(|g| self.ellipses.get(g.style)).unwrap_or(&self.ellipsis)
    }
    /// The bytes it takes: its own size, its text and its buffers'
    /// capacities.
    pub fn bytes(&self) -> usize {
        size_of::<Shaped>()
            + self.text.len()
            + self.bidi.bytes()
            + self.visible_end.capacity() * size_of::<usize>()
            + self.faces.capacity() * size_of::<UsedFace>()
            + self.face_leases.capacity() * size_of::<Option<FaceLease>>()
            + self.ligatures.capacity() * size_of::<super::fragments::LigatureSpan>()
            + self.graphemes.capacity() * size_of::<Grapheme>()
            + (self.glyphs.capacity()
                + self.ellipsis.glyphs.capacity()
                + self.ellipses.iter().map(|p| p.glyphs.capacity()).sum::<usize>())
                * size_of::<GlyphPiece>()
            + self.ellipses.capacity() * size_of::<Piece>()
            + self.pen.capacity() * size_of::<f64>()
            + (self.fit_end.capacity() + self.next_word_break.capacity()) * size_of::<usize>()
    }
}

/// UAX #14 classes BK, CR, LF and NL.
fn is_terminator(c: char) -> bool {
    matches!(c, '\n' | '\u{B}' | '\u{C}' | '\r' | '\u{85}' | '\u{2028}' | '\u{2029}')
}

/// Spaces that hang at a soft wrap: space separators except the no-break
/// spaces (UAX #14 GL), and the tab.
fn is_hanging(c: char) -> bool {
    c == '\t'
        || (general_category(c) == GeneralCategory::Zs && !matches!(c, '\u{A0}' | '\u{2007}' | '\u{202F}'))
}

/// The word-separator characters that `justify` stretches, as CSS Text 3
/// lists them.
fn is_word_separator(c: char) -> bool {
    matches!(c, ' ' | '\u{A0}' | '\u{1361}' | '\u{10100}' | '\u{10101}' | '\u{1039F}' | '\u{1091F}')
}

fn classify(cluster: &str) -> u8 {
    let Some(first) = cluster.chars().next() else { return 0 };
    if is_terminator(first) {
        return TERMINATOR;
    }
    let mut flags = 0;
    if cluster.chars().all(is_hanging) {
        flags |= HANG;
    }
    if is_word_separator(first) {
        flags |= GAP;
    }
    flags
}

fn used_face(fonts: &FontRegistry, id: FaceId, style: &ShapeStyle) -> UsedFace {
    let Some(face) = fonts.face(id) else {
        return UsedFace {
            id,
            size: style.size(),
            ascent: 0.0,
            descent: 0.0,
            above: 0.0,
            below: 0.0,
            underline: (0.0, 0.0),
            strikeout: (0.0, 0.0),
        };
    };
    let size = style.size();
    let line = face.line_metrics(size);
    let glyph_height = line.ascent + line.descent;
    let height = match style.line_height() {
        Some(multiple) => multiple * size,
        None => line.height(),
    };
    let half = (height - glyph_height) / 2.0;
    let metrics = face.metrics();
    let scale = if metrics.units_per_em > 0.0 { size / metrics.units_per_em } else { 0.0 };
    UsedFace {
        id,
        size,
        ascent: line.ascent,
        descent: line.descent,
        above: line.ascent + half,
        below: line.descent + half,
        underline: (-metrics.underline_position * scale + 0.0, metrics.underline_thickness * scale),
        strikeout: (-metrics.strikeout_position * scale + 0.0, metrics.strikeout_thickness * scale),
    }
}

struct Faces<'a> {
    error: Option<super::super::font::FontError>,
    fonts: &'a FontRegistry,
    style: &'a ShapeStyle,
    /// TX4's chain: requested family, then `sans`, then `emoji`.
    chain: Vec<FaceId>,
    used: Vec<UsedFace>,
    indices: BTreeMap<(FaceId, ShapeStyle), usize>,
}

impl Faces<'_> {
    fn index_of(&mut self, id: FaceId) -> usize {
        let key = (id, *self.style);
        if let Some(&index) = self.indices.get(&key) {
            return index;
        }
        let index = self.used.len();
        self.used.push(used_face(self.fonts, id, self.style));
        self.indices.insert(key, index);
        index
    }

    /// TX4: the first face of the chain whose `cmap` maps every code point
    /// of `cluster`, or `None` when none does.
    fn covering(&mut self, cluster: &str) -> Option<usize> {
        // Presentation is Unicode16 data, independent of this font's older
        // repertoire. A missing actual mapping still follows the normal chain.
        let emoji_first =
            cluster.contains('\u{FE0F}') || cluster.chars().any(crate::unicode::is_emoji_presentation);
        let emoji = emoji_first
            .then(|| self.fonts.select(BundledFamily::Emoji, self.style.weight(), self.style.italic))
            .flatten()
            .filter(|&id| self.fonts.face(id).is_some_and(|face| face.covers(cluster)));
        let id = emoji.or_else(|| {
            self.chain.iter().copied().find(|&id| self.fonts.face(id).is_some_and(|f| f.covers(cluster)))
        })?;
        Some(self.index_of(id))
    }
}

/// Shapes `text` alone as one run, for the ellipsis and the space.
fn shape_piece(faces: &mut Faces<'_>, text: &str) -> Piece {
    let face_index = faces.covering(text).unwrap_or(0);
    let mut piece = Piece { face: face_index, glyphs: Vec::new(), advance: 0.0 };
    let Some(face) = faces.used.get(face_index).and_then(|f| faces.fonts.face(f.id)) else {
        return piece;
    };
    let run = shape(face, faces.style.size(), text, &ShapeOptions::default());
    if faces.error.is_none() {
        faces.error = run.error.clone();
    }
    let mut pen = 0.0;
    for g in &run.glyphs {
        piece.glyphs.push(GlyphPiece {
            glyph: g.glyph.0,
            mirrored: false,
            dx: pen + g.x_offset,
            dy: g.y_offset,
        });
        pen += g.advance;
    }
    piece.advance = run.advance;
    piece
}

/// Shapes `text` in `style`, taken from a sanitized style, with the
/// registry's faces.
#[cfg(test)]
pub(super) fn shape_text(fonts: &FontRegistry, text: Rc<str>, style: &ShapeStyle) -> Shaped {
    shape_text_spans(fonts, text, style, &[])
}

fn face_chain(fonts: &FontRegistry, style: &ShapeStyle) -> Vec<FaceId> {
    let mut chain = Vec::with_capacity(3);
    let selected = match style.package_family {
        Some(family) => fonts.select_package(family, style.weight(), style.italic),
        None => fonts.select(style.family, style.weight(), style.italic),
    };
    // A missing registry family is not permission to silently substitute sans.
    if style.package_family.is_some() && selected.is_none() {
        return chain;
    }
    let requested = if style.package_family.is_some() {
        selected.into_iter().collect()
    } else {
        fonts.coverage_candidates(style.family, style.weight(), style.italic)
    };
    for id in requested
        .into_iter()
        .chain(fonts.coverage_candidates(BundledFamily::Sans, style.weight(), style.italic))
        .chain(fonts.coverage_candidates(BundledFamily::Emoji, style.weight(), style.italic))
    {
        if !chain.contains(&id) {
            chain.push(id);
        }
    }
    chain
}

pub(super) fn shape_text_spans(
    fonts: &FontRegistry,
    text: Rc<str>,
    style: &ShapeStyle,
    ranges: &[ShapeRange],
) -> Shaped {
    if style.secure {
        // Shape only bullets, including for whitespace and line terminators.
        // Restore source byte boundaries so editing and pointer geometry use
        // the original graphemes without ever shaping their characters (I8).
        let offsets: Vec<_> =
            graphemes(&text).map(|(start, cluster)| (start, start + cluster.len())).collect();
        let display = Rc::from("•".repeat(offsets.len()));
        let style = ShapeStyle { secure: false, ..*style };
        let ranges: Vec<_> = ranges
            .iter()
            .map(|range| ShapeRange { style: ShapeStyle { secure: false, ..range.style }, ..range.clone() })
            .collect();
        let mut shaped = shape_text_spans(fonts, display, &style, &ranges);
        for (grapheme, (start, end)) in shaped.graphemes.iter_mut().zip(offsets.iter().copied()) {
            grapheme.start = start;
            grapheme.end = end;
        }
        shaped.bidi.remap_bullets(&offsets);
        shaped.secure = true;
        shaped.text = text;
        return shaped;
    }
    let bidi = Bidi::new(&text, style.rtl);
    let mut styles = vec![*style];
    let mut style_indices = BTreeMap::from([(*style, 0)]);
    for range in ranges {
        style_indices.entry(range.style).or_insert_with(|| {
            let index = styles.len();
            styles.push(range.style);
            index
        });
    }
    let chain = face_chain(fonts, style);
    let primary = chain.first().copied().unwrap_or(FaceId(u32::MAX));
    let mut faces = Faces { fonts, style, chain, used: Vec::new(), indices: BTreeMap::new(), error: None };
    faces.index_of(primary);

    let mut clusters: Vec<Grapheme> = Vec::new();
    for (g, (start, cluster)) in graphemes(&text).enumerate() {
        let range_index = ranges.partition_point(|r| r.start <= g).checked_sub(1);
        let own_style =
            range_index.and_then(|i| ranges.get(i)).filter(|r| g < r.end).map_or(style, |r| &r.style);
        let style_index = style_indices.get(own_style).copied().unwrap_or(0);
        if faces.style != own_style {
            faces.style = own_style;
            faces.chain = face_chain(fonts, own_style);
        }
        let primary = faces.chain.first().copied().unwrap_or(FaceId(u32::MAX));
        let primary_index = faces.index_of(primary);
        let mut flags = classify(cluster);
        if cluster.chars().all(bidi::is_control) {
            flags |= CONTROL;
        }
        let face = if flags & (TERMINATOR | CONTROL) != 0 {
            primary_index
        } else {
            let display: String = cluster
                .char_indices()
                .map(|(at, ch)| if bidi.level_at(start + at) & 1 != 0 { bidi::mirror(ch) } else { ch })
                .collect();
            faces.covering(&display).unwrap_or_else(|| {
                flags |= NOTDEF;
                primary_index
            })
        };
        clusters.push(Grapheme {
            start,
            end: start + cluster.len(),
            face,
            style: style_index,
            glyph_start: 0,
            glyph_end: 0,
            advance: 0.0,
            flags,
        });
    }

    let tags = script_tags(&text, &clusters);
    let mut glyphs: Vec<GlyphPiece> = Vec::with_capacity(text.len());
    let mut ligatures = Vec::new();
    let mut starts: Vec<usize> = Vec::new();
    let mut ends = Vec::new();
    let mut mirror_sources = Vec::new();
    let mut run_text = String::new();
    let mut first = 0;
    while first < clusters.len() {
        let Some(head) = clusters.get(first).copied() else { break };
        let tag = tags.get(first).copied().unwrap_or(Tag(*b"latn"));
        if head.has(TERMINATOR | NOTDEF | CONTROL) {
            let size = styles.get(head.style).map_or(style.size(), ShapeStyle::size);
            let notdef = head.has(NOTDEF).then(|| notdef_advance(fonts, faces.used.get(head.face), size));
            if let Some(g) = clusters.get_mut(first) {
                g.glyph_start = glyphs.len();
                if let Some(advance) = notdef {
                    glyphs.push(GlyphPiece { glyph: 0, mirrored: false, dx: 0.0, dy: 0.0 });
                    g.advance = advance;
                }
                g.glyph_end = glyphs.len();
            }
            first += 1;
            continue;
        }
        let mut last = first + 1;
        while let Some(next) = clusters.get(last) {
            let same_tag = tags.get(last).is_some_and(|t| *t == tag);
            if next.has(TERMINATOR | NOTDEF | CONTROL)
                || next.face != head.face
                || next.style != head.style
                || bidi.level_at(next.start) != bidi.level_at(head.start)
                || !same_tag
            {
                break;
            }
            last += 1;
        }
        let face = faces.used.get(head.face).and_then(|f| fonts.face(f.id));
        run_text.clear();
        ends.clear();
        starts.clear();
        mirror_sources.clear();
        for g in &clusters[first..last] {
            starts.push(run_text.len());
            for (at, ch) in text[g.start..g.end].char_indices() {
                let odd = bidi.level_at(g.start + at) & 1 != 0;
                if odd && bidi::needs_mirror_glyph(ch) {
                    mirror_sources.push(run_text.len());
                }
                run_text.push(if odd { bidi::mirror(ch) } else { ch });
            }
            ends.push(run_text.len());
        }
        if let Some(face) = face {
            let size = styles.get(head.style).map_or(style.size(), ShapeStyle::size);
            let run = shape(face, size, &run_text, &ShapeOptions { script: tag, clusters: &starts });
            if faces.error.is_none() {
                faces.error = run.error.clone();
            }
            // Glyphs keep their merged source owner; real components keep
            // distinct GDEF/measured editing intervals in run.clusters.
            for (i, cluster) in run.clusters.iter().enumerate() {
                if cluster.glyph_start == cluster.glyph_end {
                    continue;
                }
                let end = run
                    .clusters
                    .iter()
                    .skip(i + 1)
                    .find(|next| next.glyph_start != next.glyph_end)
                    .map_or(run_text.len(), |next| next.start);
                let a = ends.partition_point(|&end| end <= cluster.start);
                let b = ends.partition_point(|&boundary| boundary <= end);
                if b > a + 1 {
                    ligatures.push(super::fragments::LigatureSpan {
                        first: first + a,
                        last: first + b,
                        script: tag,
                    });
                }
            }
            assign_glyphs(
                &run,
                &ends,
                &mirror_sources,
                bidi.level_at(head.start) & 1 != 0,
                clusters.get_mut(first..last).unwrap_or_default(),
                &mut glyphs,
            );
        }
        first = last;
    }

    faces.style = style;
    faces.chain = face_chain(fonts, style);
    let ellipsis = shape_piece(&mut faces, "\u{2026}");
    let space = shape_piece(&mut faces, " ").advance;
    let mut ellipses = vec![ellipsis.clone()];
    for own_style in styles.iter().skip(1) {
        faces.style = own_style;
        faces.chain = face_chain(fonts, own_style);
        ellipses.push(shape_piece(&mut faces, "\u{2026}"));
    }
    let (pen, fit_end) = pens(&clusters);
    let next_word_break = word_breaks(&text, &clusters);
    let mut visible_end = Vec::with_capacity(clusters.len() + 1);
    let mut visible = 0;
    visible_end.push(visible);
    for (i, g) in clusters.iter().enumerate() {
        if !g.has(CONTROL) {
            visible = i + 1;
        }
        visible_end.push(visible);
    }
    Shaped {
        error: faces.error,
        secure: false,
        text,
        bidi,
        visible_end,
        face_leases: faces.used.iter().map(|face| fonts.face_lease(face.id)).collect(),
        ligatures,
        faces: faces.used,
        graphemes: clusters,
        glyphs,
        ellipsis,
        ellipses,
        space,
        pen,
        fit_end,
        next_word_break,
    }
}

/// The pen at each grapheme boundary, and each boundary's fit end (see
/// [`Shaped`]).
fn pens(graphemes: &[Grapheme]) -> (Vec<f64>, Vec<usize>) {
    let n = graphemes.len();
    let mut pen = Vec::with_capacity(n + 1);
    let mut fit_end = Vec::with_capacity(n + 1);
    let mut sum = 0.0;
    pen.push(0.0);
    fit_end.push(0);
    let mut last = 0;
    for (i, g) in graphemes.iter().enumerate() {
        sum += g.advance;
        pen.push(sum);
        // A terminator does not hang: the paragraph after it starts fresh.
        if !g.has(HANG | CONTROL) {
            last = i + 1;
        }
        fit_end.push(last);
    }
    (pen, fit_end)
}

/// The next word break at or after each grapheme boundary (see [`Shaped`]).
fn word_breaks(text: &str, graphemes: &[Grapheme]) -> Vec<usize> {
    let n = graphemes.len();
    let mut next_word_break = vec![usize::MAX; n + 1];
    let mut index = 0;
    for opportunity in line_break_opportunities(text) {
        if opportunity.kind != BreakKind::Allowed {
            continue;
        }
        while graphemes.get(index).is_some_and(|g| g.start < opportunity.offset) {
            index += 1;
        }
        if graphemes.get(index).is_some_and(|g| g.start == opportunity.offset)
            && let Some(slot) = next_word_break.get_mut(index)
        {
            *slot = index;
        }
    }
    for b in (0..n).rev() {
        let after = next_word_break.get(b + 1).copied().unwrap_or(usize::MAX);
        if let Some(slot) = next_word_break.get_mut(b) {
            *slot = (*slot).min(after);
        }
    }
    next_word_break
}

/// The advance of the `.notdef` glyph of `face` at `size`.
fn notdef_advance(fonts: &FontRegistry, face: Option<&UsedFace>, size: f64) -> f64 {
    match face.and_then(|f| fonts.face(f.id)) {
        Some(face) if face.units_per_em() > 0.0 => face.advance(GlyphId::NOTDEF) * size / face.units_per_em(),
        _ => 0.0,
    }
}

/// Hands a shaped run's glyphs to the graphemes they belong to. Glyphs come
/// in logical order and each names the byte offset of its cluster, which is
/// a grapheme start.
pub(super) fn assign_glyphs(
    run: &crate::text::shape::ShapedRun,
    ends: &[usize],
    mirror_sources: &[usize],
    rtl: bool,
    graphemes: &mut [Grapheme],
    glyphs: &mut Vec<GlyphPiece>,
) {
    let mut index = 0;
    let mut pen = 0.0;
    let mut grapheme_pen = 0.0;
    if let Some(g) = graphemes.first_mut() {
        g.glyph_start = glyphs.len();
        g.glyph_end = glyphs.len();
    }
    for shaped in &run.glyphs {
        let at = shaped.cluster;
        while ends.get(index).is_some_and(|&end| end <= at) && index + 1 < graphemes.len() {
            index += 1;
            grapheme_pen = pen;
            if let Some(g) = graphemes.get_mut(index) {
                g.glyph_start = glyphs.len();
                g.glyph_end = glyphs.len();
            }
        }
        glyphs.push(GlyphPiece {
            glyph: shaped.glyph.0,
            mirrored: mirror_sources.binary_search(&shaped.source).is_ok(),
            dx: pen - grapheme_pen + shaped.x_offset,
            dy: shaped.y_offset,
        });
        if let Some(g) = graphemes.get_mut(index) {
            g.glyph_end = glyphs.len();
        }
        pen += shaped.advance;
    }
    // Glyph ownership and editing geometry are distinct for a ligature.
    // Only its first component paints the glyph; every real grapheme owns
    // its measured GDEF/component interval.
    let mut first = 0;
    while first < run.clusters.len() {
        let mut last = first + 1;
        while last < run.clusters.len() && run.clusters[last].glyph_start == run.clusters[last].glyph_end {
            last += 1;
        }
        for (part, cluster) in run.clusters[first..last].iter().enumerate() {
            // GDEF coordinates are physical and increasing. RTL traverses
            // them from the glyph's right edge. Measured fallback weights
            // already belong to logical components and are not reversed.
            let measured = if rtl && cluster.physical_carets { last - part - 1 } else { first + part };
            let index = ends.partition_point(|&end| end <= cluster.start);
            if let Some(g) = graphemes.get_mut(index) {
                g.advance += run.clusters[measured].advance;
            }
        }
        first = last;
    }
    // Graphemes after the last glyph (none in practice) stay empty.
    for g in graphemes.iter_mut().skip(index + 1) {
        g.glyph_start = glyphs.len();
        g.glyph_end = glyphs.len();
    }
}
