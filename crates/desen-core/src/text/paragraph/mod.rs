//! Paragraph layout: one text in one style, shaped with the registry's
//! faces, broken into lines, aligned and queried (schema/02 TX1–TX11 and
//! TX14, schema/03 I3 and I9).
//!
//! [`Paragraph::new`] does the width-independent work once: grapheme
//! clusters (UAX #29), font fallback per grapheme (TX4), script runs
//! (UAX #24) and shaping, line break opportunities (UAX #14) and the
//! intrinsic widths. [`Paragraph::layout`] breaks lines for a content box
//! (TX9), applies `max-lines` and `overflow` (TX10), aligns the lines (TX8)
//! and places the block of visible lines (TX11). Every query then answers
//! in content-box px: x from the content box's left edge, y from its top.
//!
//! Text offsets are UTF-8 byte offsets into the text. An offset inside a
//! grapheme snaps to the grapheme's start.
//!
//! Lines are laid out left to right in logical order: bidi reordering
//! (UAX #9) is not implemented, so the direction only decides what `start`
//! and `end` mean.

mod lines;
#[cfg(test)]
mod render_tests;
mod script;
mod shaping;
mod style;
#[cfg(test)]
mod tests;

pub use style::{Overflow, ParagraphKind, TextAlign, TextStyle, VerticalAlign, Wrapping};

use std::ops::Range;

use crate::paint::{Glyph, Point64, Rect64};
use crate::unicode::{BreakKind, line_break_opportunities};

use super::registry::FontRegistry;
use lines::{LineBox, LineState};
use shaping::{GAP, HANG, Shaped, TERMINATOR};

/// How far a width may exceed the available width and still fit: layout
/// adds and removes padding, which can move a width by a few ulps.
const FIT_EPSILON: f64 = 1e-6;

/// The box a paragraph is laid out in: its content box. `None` is
/// unbounded: no wrapping for the width, every line (up to `max-lines`)
/// visible for the height.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextBox {
    pub width: Option<f64>,
    pub height: Option<f64>,
}

impl TextBox {
    pub fn new(width: Option<f64>, height: Option<f64>) -> TextBox {
        let sane = |v: Option<f64>| match v {
            Some(v) if v.is_finite() => Some(v.max(0.0) + 0.0),
            Some(v) if v.is_nan() => Some(0.0),
            _ => None,
        };
        TextBox { width: sane(width), height: sane(height) }
    }
}

/// Which side of a line boundary a caret at a soft wrap belongs to: the end
/// of the line before (`Upstream`) or the start of the line after
/// (`Downstream`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum Affinity {
    Upstream,
    #[default]
    Downstream,
}

/// A caret position: a vertical line at `x` from `top`, `height` tall.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Caret {
    pub x: f64,
    pub top: f64,
    pub height: f64,
    pub line: usize,
}

/// The caret position nearest a point.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Hit {
    pub offset: usize,
    pub affinity: Affinity,
}

/// One laid-out line, in content-box px and text byte offsets.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LineInfo {
    /// The line's text: `start..end` includes the spaces a soft wrap hangs
    /// and a terminating line break.
    pub start: usize,
    pub end: usize,
    /// Where a caret at the line's end goes: before hanging spaces and
    /// before the line break.
    pub caret_end: usize,
    /// The left edge of the line's content after alignment, and its width
    /// (hanging spaces excluded, justification included).
    pub x: f64,
    pub width: f64,
    pub top: f64,
    pub height: f64,
    pub baseline: f64,
    /// The line ends with a line terminator.
    pub hard: bool,
    /// Part of the line is replaced by "…" (TX10).
    pub ellipsis: bool,
    /// Visible by TX10: within `max-lines` and the content box height.
    pub visible: bool,
}

/// The `content.text.metrics` readout (TX11): the visible lines.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct TextMetrics {
    pub lines: usize,
    /// The widest visible line.
    pub width: f64,
    /// The visible lines' total height.
    pub height: f64,
    /// The first baseline from the content box's top; 0 without lines.
    pub baseline: f64,
}

/// A line's glyphs in a buffer [`Paragraph::write_glyphs`] fills: one
/// `paint::TextRun` each.
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphLine {
    pub line: usize,
    pub baseline: f64,
    pub glyphs: Range<usize>,
}

/// `content.text.decoration.line`, and the underline of IME preedit text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DecorationLine {
    Underline,
    Strikethrough,
    Overline,
}

/// A decoration on one line, with the requested family's metrics (TX7):
/// `offset` is its top edge down from the baseline.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DecorationSpan {
    pub line: usize,
    pub x: f64,
    pub width: f64,
    pub baseline: f64,
    pub offset: f64,
    pub thickness: f64,
}

#[derive(Debug, Clone)]
pub struct Paragraph {
    text: String,
    style: TextStyle,
    kind: ParagraphKind,
    tracking: f64,
    shaped: Shaped,
    /// `pen[i]`: the summed advances of the graphemes before `i`.
    pen: Vec<f64>,
    /// `fit_end[b]`: the boundary after the last grapheme before `b` that
    /// neither hangs nor terminates a line, or the paragraph start.
    fit_end: Vec<usize>,
    /// `next_word_break[b]`: the first boundary at or after `b` where
    /// UAX #14 allows a break, or `usize::MAX`.
    next_word_break: Vec<usize>,
    max_content: f64,
    min_content: f64,
    state: LineState,
}

impl Paragraph {
    /// Shapes `text` (NFC, as every text in the engine) in `style`. The
    /// paragraph starts laid out in an unbounded box.
    pub fn new(fonts: &FontRegistry, text: &str, style: &TextStyle, kind: ParagraphKind) -> Paragraph {
        let style = style.effective(kind);
        let shaped = shaping::shape_text(fonts, text, &style);
        let n = shaped.graphemes.len();
        let mut pen = Vec::with_capacity(n + 1);
        let mut fit_end = Vec::with_capacity(n + 1);
        let mut sum = 0.0;
        pen.push(0.0);
        fit_end.push(0);
        let mut last = 0;
        for (i, g) in shaped.graphemes.iter().enumerate() {
            sum += g.advance;
            pen.push(sum);
            // A terminator does not hang: the paragraph after it starts fresh.
            if !g.has(HANG) {
                last = i + 1;
            }
            fit_end.push(last);
        }
        let mut next_word_break = vec![usize::MAX; n + 1];
        let mut index = 0;
        for opportunity in line_break_opportunities(text) {
            if opportunity.kind != BreakKind::Allowed {
                continue;
            }
            while shaped.graphemes.get(index).is_some_and(|g| g.start < opportunity.offset) {
                index += 1;
            }
            if shaped.graphemes.get(index).is_some_and(|g| g.start == opportunity.offset)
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
        let mut paragraph = Paragraph {
            text: text.to_owned(),
            tracking: style.tracking_px(),
            style,
            kind,
            shaped,
            pen,
            fit_end,
            next_word_break,
            max_content: 0.0,
            min_content: 0.0,
            state: LineState::default(),
        };
        paragraph.max_content = paragraph.compute_max_content();
        // Negative tracking can make a word wider than its whole line.
        paragraph.min_content = paragraph.compute_min_content().min(paragraph.max_content);
        paragraph.layout(TextBox::default());
        paragraph
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// The effective style (TX14 applied, numbers sanitized).
    pub fn style(&self) -> &TextStyle {
        &self.style
    }

    pub fn kind(&self) -> ParagraphKind {
        self.kind
    }

    /// Pixels per em, for `paint::TextRun::size`.
    pub fn size(&self) -> f64 {
        self.style.size
    }

    /// Whether `text`, `style` and `kind` would build this same paragraph.
    pub fn matches(&self, text: &str, style: &TextStyle, kind: ParagraphKind) -> bool {
        self.kind == kind && self.style == style.effective(kind) && self.text == text
    }

    // --- widths -------------------------------------------------------------

    fn pen_at(&self, b: usize) -> f64 {
        self.pen.get(b).copied().unwrap_or(0.0)
    }

    fn fit_end_at(&self, b: usize) -> usize {
        self.fit_end.get(b).copied().unwrap_or(b)
    }

    /// The first boundary at or after `b` where UAX #14 allows a break.
    fn next_word_break_at(&self, b: usize) -> usize {
        self.next_word_break.get(b).copied().unwrap_or(usize::MAX)
    }

    fn has_flag(&self, g: usize, flag: u8) -> bool {
        self.shaped.graphemes.get(g).is_some_and(|gr| gr.has(flag))
    }

    /// The width of graphemes `a..e` on one line: advances plus tracking
    /// after each but the last (TX5).
    fn width(&self, a: usize, e: usize) -> f64 {
        if e <= a {
            return 0.0;
        }
        self.pen_at(e) - self.pen_at(a) + self.tracking * ((e - a) as f64 - 1.0)
    }

    /// The width of `a..b` for fitting: hanging spaces at its end excluded.
    fn fit_width(&self, a: usize, b: usize) -> f64 {
        self.width(a, self.fit_end_at(b).max(a))
    }

    /// Hard paragraphs as (start, content end, end): the content end stops
    /// before the terminator that `end` includes.
    fn hard_paragraphs(&self) -> Vec<(usize, usize, usize)> {
        let n = self.grapheme_count();
        let mut out = Vec::new();
        let mut start = 0;
        loop {
            let mut content = start;
            while content < n && !self.has_flag(content, TERMINATOR) {
                content += 1;
            }
            let end = if content < n { content + 1 } else { n };
            out.push((start, content, end));
            if end >= n {
                // "\n always breaks": a final terminator opens an empty line.
                if content < n {
                    out.push((n, n, n));
                }
                break;
            }
            start = end;
        }
        if n == 0 && self.kind == ParagraphKind::Text {
            out.clear();
        }
        out
    }

    fn compute_max_content(&self) -> f64 {
        self.hard_paragraphs().iter().map(|&(s, c, _)| self.width(s, c)).fold(0.0, f64::max)
    }

    fn compute_min_content(&self) -> f64 {
        if self.style.overflow != Overflow::Visible {
            return 0.0;
        }
        match self.style.wrapping {
            Wrapping::Off => self.max_content,
            Wrapping::Characters => (0..self.grapheme_count())
                .filter(|&g| !self.has_flag(g, HANG) && !self.has_flag(g, TERMINATOR))
                .map(|g| self.width(g, g + 1))
                .fold(0.0, f64::max),
            Wrapping::Words => {
                let mut widest: f64 = 0.0;
                for (start, content, _) in self.hard_paragraphs() {
                    let mut piece = start;
                    while piece < content {
                        let b = self.next_word_break_at(piece + 1).min(content);
                        widest = widest.max(self.fit_width(piece, b));
                        piece = b;
                    }
                }
                widest
            }
        }
    }

    /// The widest line when lines break only at line terminators.
    pub fn max_content_width(&self) -> f64 {
        self.max_content
    }

    /// The L6 content minimum on the inline axis: the widest word for
    /// `words`, the widest grapheme for `characters`, the full width for
    /// `off`, and 0 when `overflow` is not `visible`.
    pub fn min_content_width(&self) -> f64 {
        self.min_content
    }

    // --- layout -------------------------------------------------------------

    /// Lays the paragraph out in `frame`; nothing happens when it is the
    /// box of the current layout.
    pub fn layout(&mut self, frame: TextBox) {
        let frame = TextBox::new(frame.width, frame.height);
        if self.state.laid_out && self.state.frame == frame {
            return;
        }
        let mut state = std::mem::take(&mut self.state);
        lines::layout(self, frame, &mut state);
        self.state = state;
    }

    /// The box of the current layout.
    pub fn frame(&self) -> TextBox {
        self.state.frame
    }

    /// Every line, hidden ones included.
    pub fn line_count(&self) -> usize {
        self.state.lines.len()
    }

    /// The lines TX10 makes visible.
    pub fn visible_line_count(&self) -> usize {
        self.state.visible
    }

    pub fn line(&self, index: usize) -> Option<LineInfo> {
        let line = self.state.lines.get(index)?;
        let offset = |g: usize| self.byte_offset(g);
        Some(LineInfo {
            start: offset(line.start),
            end: offset(line.end),
            caret_end: offset(line.content),
            x: line.x,
            width: line.width,
            top: line.top,
            height: line.height(),
            baseline: line.baseline(),
            hard: line.hard,
            ellipsis: line.ellipsis.is_some(),
            visible: index < self.state.visible,
        })
    }

    pub fn lines(&self) -> impl Iterator<Item = LineInfo> + '_ {
        (0..self.line_count()).filter_map(|i| self.line(i))
    }

    /// The height of the visible lines: with an unbounded box, the height a
    /// `fit` height gives (TX10: every line, or `max-lines` of them).
    pub fn visible_height(&self) -> f64 {
        self.state.lines.iter().take(self.state.visible).map(LineBox::height).sum()
    }

    /// The extent of all laid-out text from the content box origin: the
    /// widest line's right edge and the last line's bottom. An input
    /// scrolls over it (I9).
    pub fn content_size(&self) -> (f64, f64) {
        let width = self.state.lines.iter().map(|l| (l.x + l.width).max(l.width)).fold(0.0, f64::max);
        let height = self.state.lines.last().map_or(0.0, |l| l.top + l.height()).max(0.0);
        (width, height)
    }

    /// The first visible line's baseline from the content box top, or
    /// `None` without lines (L12).
    pub fn first_baseline(&self) -> Option<f64> {
        self.state.lines.first().map(LineBox::baseline)
    }

    /// The `content.text.metrics` readout (TX11).
    pub fn metrics(&self) -> TextMetrics {
        let visible = self.state.lines.iter().take(self.state.visible);
        TextMetrics {
            lines: self.state.visible,
            width: visible.clone().map(|l| l.width).fold(0.0, f64::max),
            height: self.visible_height(),
            baseline: self.first_baseline().unwrap_or(0.0),
        }
    }

    /// The `content.text.truncated` readout: `overflow` cut or shortened
    /// the text (TX10). Always false for inputs (TX14).
    pub fn truncated(&self) -> bool {
        self.state.truncated
    }

    /// `overflow: clip`: paint clips the text to the content box.
    pub fn clips(&self) -> bool {
        self.style.overflow == Overflow::Clip
    }

    /// The lines paint draws: every line for `overflow: visible`, the
    /// visible ones otherwise (TX10).
    fn drawn_lines(&self) -> usize {
        if self.style.overflow == Overflow::Visible { self.state.lines.len() } else { self.state.visible }
    }

    // --- offsets and lines --------------------------------------------------

    fn byte_offset(&self, g: usize) -> usize {
        self.shaped.graphemes.get(g).map_or(self.text.len(), |gr| gr.start)
    }

    /// The grapheme boundary at or before `offset`, as a grapheme index.
    fn boundary(&self, offset: usize) -> usize {
        self.shaped.graphemes.partition_point(|g| g.end <= offset)
    }

    /// The number of grapheme clusters: `input.selection` and TX13's
    /// `selection.range` count in them.
    pub fn grapheme_count(&self) -> usize {
        self.shaped.graphemes.len()
    }

    /// The byte offset of grapheme index `index`, clamped to the end.
    pub fn grapheme_offset(&self, index: usize) -> usize {
        self.byte_offset(index)
    }

    /// The index of the grapheme boundary at or before byte `offset`.
    pub fn grapheme_index(&self, offset: usize) -> usize {
        self.boundary(offset)
    }

    /// The line holding boundary `b`.
    fn line_index(&self, b: usize, affinity: Affinity) -> usize {
        let lines = &self.state.lines;
        let index = lines.partition_point(|l| l.start <= b).saturating_sub(1);
        if affinity == Affinity::Upstream
            && index > 0
            && lines.get(index).is_some_and(|l| l.start == b)
            && lines.get(index - 1).is_some_and(|l| l.soft)
        {
            return index - 1;
        }
        index
    }

    /// The line holding a caret at `offset`.
    pub fn line_of(&self, offset: usize, affinity: Affinity) -> usize {
        self.line_index(self.boundary(offset), affinity)
    }

    /// The caret offsets of a line's start and end (TextLayoutQuery's
    /// `line_bounds`).
    pub fn line_caret_range(&self, line: usize) -> (usize, usize) {
        match self.state.lines.get(line.min(self.state.lines.len().saturating_sub(1))) {
            Some(l) => (self.byte_offset(l.start), self.byte_offset(l.content)),
            None => (0, 0),
        }
    }

    // --- carets and hit testing ---------------------------------------------

    fn right_edge(&self) -> Option<f64> {
        let wraps = self.style.wrapping != Wrapping::Off;
        self.state.frame.width.filter(|_| wraps)
    }

    /// The caret x at boundary `b` on `line`.
    fn caret_x(&self, line: &LineBox, b: usize) -> f64 {
        if b <= line.start || line.start >= line.end {
            return self
                .state
                .xs
                .get(line.start)
                .copied()
                .filter(|_| line.start < line.end)
                .unwrap_or(line.x);
        }
        let b = b.min(line.end);
        let x = self.state.rs.get(b - 1).copied().unwrap_or(line.x);
        match self.right_edge() {
            // Carets in trailing spaces that hang stop at the box edge.
            Some(edge) if b > line.fit => {
                let fit_x = if line.fit > line.start {
                    self.state.rs.get(line.fit - 1).copied().unwrap_or(line.x)
                } else {
                    line.x
                };
                x.min(edge.max(fit_x))
            }
            _ => x,
        }
    }

    /// The caret for `offset`.
    pub fn caret(&self, offset: usize, affinity: Affinity) -> Caret {
        let b = self.boundary(offset);
        let index = self.line_index(b, affinity);
        match self.state.lines.get(index) {
            Some(line) => {
                Caret { x: self.caret_x(line, b), top: line.top, height: line.height(), line: index }
            }
            None => Caret::default(),
        }
    }

    /// The caret position nearest `x` on `line` (clamped to the lines).
    pub fn hit_line(&self, line: usize, x: f64) -> Hit {
        let index = line.min(self.state.lines.len().saturating_sub(1));
        let Some(l) = self.state.lines.get(index) else {
            return Hit { offset: 0, affinity: Affinity::Downstream };
        };
        let hit = |g: usize, affinity| Hit { offset: self.byte_offset(g), affinity };
        let mut g = l.start;
        while g < l.content {
            if let Some(e) = l.ellipsis.filter(|e| e.at == g) {
                if x < e.x + self.shaped.ellipsis.advance / 2.0 {
                    return hit(g, Affinity::Downstream);
                }
                g = e.resume.max(g + 1);
                continue;
            }
            let left = self.state.xs.get(g).copied().unwrap_or(l.x);
            let right = self.state.rs.get(g).copied().unwrap_or(left);
            if x < (left + right) / 2.0 {
                return hit(g, Affinity::Downstream);
            }
            g += 1;
        }
        let affinity = if l.soft && l.content == l.end { Affinity::Upstream } else { Affinity::Downstream };
        hit(l.content, affinity)
    }

    /// The caret position nearest a point: the drawn line under `y`, or the
    /// nearest drawn line.
    pub fn hit(&self, x: f64, y: f64) -> Hit {
        let drawn = self.drawn_lines().max(1).min(self.state.lines.len());
        let lines = self.state.lines.get(..drawn).unwrap_or_default();
        let index = lines.iter().position(|l| y < l.top + l.height()).unwrap_or(drawn.saturating_sub(1));
        self.hit_line(index, x)
    }

    /// The rectangles behind the graphemes of `start..end` on the drawn
    /// lines (TX13, TX14). A selected line terminator shows as a space's
    /// width, so selected empty lines show.
    pub fn selection_rects(&self, start: usize, end: usize, out: &mut Vec<Rect64>) {
        let (a, b) = (self.boundary(start.min(end)), self.boundary(start.max(end)));
        if a == b {
            return;
        }
        for line in self.state.lines.iter().take(self.drawn_lines()) {
            let (s, e) = (a.max(line.start), b.min(line.end));
            if s >= e {
                continue;
            }
            let x0 = self.caret_x(line, s);
            let mut x1 = self.caret_x(line, e.min(line.content));
            if e > line.content {
                x1 = self.caret_x(line, e);
                if line.hard && e == line.end {
                    x1 += self.shaped.space;
                }
            }
            if x1 > x0 {
                out.push(Rect64::new(x0, line.top, x1 - x0, line.height()));
            }
        }
    }

    /// The spans of a decoration over `start..end` on the drawn lines,
    /// without hanging spaces and line breaks (TX7; I3's preedit underline).
    pub fn decorations(&self, start: usize, end: usize, kind: DecorationLine, out: &mut Vec<DecorationSpan>) {
        let (a, b) = (self.boundary(start.min(end)), self.boundary(start.max(end)));
        let Some(face) = self.shaped.faces.first() else { return };
        let (offset, thickness) = match kind {
            DecorationLine::Underline => face.underline,
            DecorationLine::Strikethrough => face.strikeout,
            DecorationLine::Overline => (-face.ascent + 0.0, face.underline.1),
        };
        for (index, line) in self.state.lines.iter().enumerate().take(self.drawn_lines()) {
            let (s, e) = (a.max(line.start), b.min(line.content));
            if s >= e {
                continue;
            }
            let x0 = self.caret_x(line, s);
            let x1 = self.caret_x(line, e);
            if x1 > x0 {
                out.push(DecorationSpan {
                    line: index,
                    x: x0,
                    width: x1 - x0,
                    baseline: line.baseline(),
                    offset,
                    thickness,
                });
            }
        }
    }

    // --- glyphs -------------------------------------------------------------

    /// Appends the drawn lines' glyphs, moved by `origin` (the content box
    /// in the painted node's px), to `glyphs`, and one [`GlyphLine`] per
    /// line with glyphs to `lines`. Nothing is drawn at size 0.
    pub fn write_glyphs(&self, origin: Point64, glyphs: &mut Vec<Glyph>, lines: &mut Vec<GlyphLine>) {
        if self.style.size <= 0.0 {
            return;
        }
        for (index, line) in self.state.lines.iter().enumerate().take(self.drawn_lines()) {
            let first = glyphs.len();
            let mut ellipsis_done = false;
            for g in line.start..line.end {
                if let Some(e) = line.ellipsis.filter(|e| e.at == g) {
                    self.push_ellipsis(e.x, origin, glyphs);
                    ellipsis_done = true;
                }
                if self.state.hidden.get(g).copied().unwrap_or(false) {
                    continue;
                }
                let Some(gr) = self.shaped.graphemes.get(g) else { continue };
                let face = self.shaped.faces.get(gr.face).map_or(u32::MAX, |f| f.id.0);
                let x = self.state.xs.get(g).copied().unwrap_or(0.0);
                for piece in self.shaped.glyphs.get(gr.glyph_start..gr.glyph_end).unwrap_or_default() {
                    glyphs.push(Glyph {
                        face,
                        glyph: u32::from(piece.glyph),
                        x: origin.x + x + piece.dx,
                        dy: piece.dy,
                    });
                }
            }
            if let Some(e) = line.ellipsis.filter(|_| !ellipsis_done) {
                self.push_ellipsis(e.x, origin, glyphs);
            }
            if glyphs.len() > first {
                lines.push(GlyphLine {
                    line: index,
                    baseline: origin.y + line.baseline(),
                    glyphs: first..glyphs.len(),
                });
            }
        }
    }

    fn push_ellipsis(&self, x: f64, origin: Point64, glyphs: &mut Vec<Glyph>) {
        let ellipsis = &self.shaped.ellipsis;
        let face = self.shaped.faces.get(ellipsis.face).map_or(u32::MAX, |f| f.id.0);
        for piece in &ellipsis.glyphs {
            glyphs.push(Glyph {
                face,
                glyph: u32::from(piece.glyph),
                x: origin.x + x + piece.dx,
                dy: piece.dy,
            });
        }
    }

    fn is_gap(&self, g: usize) -> bool {
        self.has_flag(g, GAP)
    }
}
