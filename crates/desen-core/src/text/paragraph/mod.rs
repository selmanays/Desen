//! Paragraph layout: text with resolved styled ranges, shaped with the registry's
//! faces, broken into lines, aligned and queried (schema/02 TX1–TX11 and
//! TX14, schema/03 I3 and I9).
//!
//! [`Paragraph::new`] does the width-independent work once: grapheme
//! clusters (UAX #29), font fallback per grapheme (TX4), script runs
//! (UAX #24) and shaping, line break opportunities (UAX #14) and the
//! intrinsic widths. All of it but the intrinsic widths depends only on the
//! text and the leaves shaping reads, so a `ShapeCache` lets paragraphs
//! of one text share it. [`Paragraph::layout`] breaks lines for a content box
//! (TX9), applies `max-lines` and `overflow` (TX10), aligns the lines (TX8)
//! and places the block of visible lines (TX11). Every query then answers
//! in content-box px: x from the content box's left edge, y from its top.
//!
//! Text offsets are UTF-8 byte offsets into the text. An offset inside a
//! grapheme snaps to the grapheme's start.
//!
//! Logical UTF8 offsets remain stable. Unicode16 UAX9 resolves the whole
//! paragraph before shaping; each physical line reorders measured grapheme
//! cells, sharing their geometry with paint, caret, hit and selection.

mod cache;
mod fragments;
mod lines;
#[cfg(test)]
mod render_tests;
mod script;
mod shaping;
mod style;
#[cfg(test)]
mod tests;

pub(crate) use cache::ShapeCache;
pub use style::{Overflow, ParagraphKind, TextAlign, TextSpan, TextStyle, VerticalAlign, Wrapping};

use std::ops::Range;
use std::rc::Rc;

use crate::paint::{Glyph, Point64, Rect64};

use super::registry::FontRegistry;
use lines::{LineBox, LineState};
use shaping::{CONTROL, GAP, HANG, ShapeStyle, Shaped, TERMINATOR};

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

/// Glyphs of one resolved style on a line in the buffer
/// [`Paragraph::write_glyphs`] fills: one `paint::TextRun` each.
#[derive(Debug, Clone, PartialEq)]
pub struct GlyphLine {
    pub line: usize,
    pub baseline: f64,
    pub glyphs: Range<usize>,
    pub size: f64,
    /// The resolved span index, or `None` for the thing's base style.
    pub span: Option<usize>,
    pub start: usize,
    pub end: usize,
    /// The glyph range including its ellipsis, in content-box px.
    pub bounds: Rect64,
}

/// `content.text.decoration.line`, and the underline of IME preedit text.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DecorationLine {
    Underline,
    Strikethrough,
    Overline,
}

/// A decoration on one line, with its face's metrics (TX7):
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
    style: TextStyle,
    kind: ParagraphKind,
    spans: Vec<TextSpan>,
    tracking: Vec<f64>,
    tracking_pen: Vec<f64>,
    /// The text shaped in the style; a `ShapeCache` shares it between the
    /// paragraphs of one text and shaping style.
    shaped: Rc<Shaped>,
    fragment_fault: std::cell::OnceCell<super::font::FontError>,
    /// Checked only at actual native placement; intrinsic layout does not
    /// consume outlines. The fact belongs to the current immutable box.
    projection_admitted: bool,
    fragment_measurement: std::cell::RefCell<Option<Box<fragments::Measurement>>>,
    font_owner: Option<Rc<crate::text::registry::FontOwnership>>,
    max_content: f64,
    min_content: f64,
    state: LineState,
}

impl Paragraph {
    /// Shapes `text` (NFC, as every text in the engine) in `style`. The
    /// paragraph starts laid out in an unbounded box.
    pub fn new(fonts: &FontRegistry, text: &str, style: &TextStyle, kind: ParagraphKind) -> Paragraph {
        Self::new_spans(fonts, text, style, kind, &[])
    }

    pub fn new_spans(
        fonts: &FontRegistry,
        text: &str,
        style: &TextStyle,
        kind: ParagraphKind,
        spans: &[TextSpan],
    ) -> Paragraph {
        let style = style.effective(kind);
        let ranges = shaping::shape_ranges(spans, ShapeStyle::of(&style));
        let shaped = shaping::shape_text_spans(fonts, Rc::from(text), &ShapeStyle::of(&style), &ranges);
        Paragraph::with_shaped(Rc::new(shaped), style, kind, spans)
    }

    /// The paragraph of a text shaped in `ShapeStyle::of(&style)`, where
    /// `style` is already effective for `kind`.
    fn with_shaped(
        shaped: Rc<Shaped>,
        style: TextStyle,
        kind: ParagraphKind,
        spans: &[TextSpan],
    ) -> Paragraph {
        let mut paragraph = Paragraph {
            spans: spans.to_vec(),
            tracking: Vec::new(),
            tracking_pen: Vec::new(),
            style,
            kind,
            shaped,
            fragment_fault: std::cell::OnceCell::new(),
            projection_admitted: false,
            fragment_measurement: std::cell::RefCell::new(None),
            font_owner: None,
            max_content: 0.0,
            min_content: 0.0,
            state: LineState::default(),
        };
        if paragraph.error().is_some() {
            return paragraph;
        }
        let mut pen = 0.0;
        paragraph.tracking_pen.push(pen);
        for g in 0..paragraph.grapheme_count() {
            let tracking = if paragraph.has_flag(g, CONTROL) {
                0.0
            } else {
                paragraph.span_at(g).map_or(style.tracking_px(), |s| s.style.tracking_px())
            };
            paragraph.tracking.push(tracking);
            pen += tracking;
            paragraph.tracking_pen.push(pen);
        }
        paragraph.max_content = paragraph.compute_max_content();
        // Negative tracking can make a word wider than its whole line.
        paragraph.min_content = paragraph.compute_min_content().min(paragraph.max_content);
        paragraph.layout(TextBox::default());
        paragraph
    }

    pub(crate) fn retain_fonts(&mut self, owner: Rc<crate::text::registry::FontOwnership>) {
        self.state.bind_memory(owner.allocation_memory());
        self.font_owner = Some(owner);
    }

    /// A bounded shaping fault. Hosts report it and do not paint the partial paragraph.
    pub fn error(&self) -> Option<&super::font::FontError> {
        self.fragment_fault.get().or(self.shaped.error.as_ref())
    }

    pub fn text(&self) -> &str {
        &self.shaped.text
    }

    /// The effective style (TX14 applied, numbers sanitized).
    pub fn style(&self) -> &TextStyle {
        &self.style
    }

    pub fn spans(&self) -> &[TextSpan] {
        &self.spans
    }

    pub(crate) fn update_spans(&mut self, spans: &[TextSpan]) {
        self.spans.clear();
        self.spans.extend_from_slice(spans);
    }

    fn span_index(&self, g: usize) -> Option<usize> {
        let i = self.spans.partition_point(|s| s.start <= g).checked_sub(1)?;
        self.spans.get(i).filter(|s| g < s.end).map(|_| i)
    }

    fn span_at(&self, g: usize) -> Option<&TextSpan> {
        self.span_index(g).and_then(|i| self.spans.get(i))
    }

    fn tracking_at(&self, g: usize) -> f64 {
        self.tracking.get(g).copied().unwrap_or(self.style.tracking_px())
    }

    fn ellipsis(&self, start: usize, at: usize) -> &shaping::Piece {
        let at = self.shaped.visible_end.get(at).copied().unwrap_or(at);
        if at > start { self.shaped.ellipsis_at(at - 1) } else { &self.shaped.ellipsis }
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
        self.kind == kind && self.style == style.effective(kind) && *self.shaped.text == *text
    }

    // --- widths -------------------------------------------------------------

    fn pen_at(&self, b: usize) -> f64 {
        self.shaped.pen.get(b).copied().unwrap_or(0.0)
    }

    fn fit_end_at(&self, b: usize) -> usize {
        self.shaped.fit_end.get(b).copied().unwrap_or(b)
    }

    /// The first boundary at or after `b` where UAX #14 allows a break.
    fn next_word_break_at(&self, b: usize) -> usize {
        self.shaped.next_word_break.get(b).copied().unwrap_or(usize::MAX)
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
        let visible = self.shaped.visible_end.get(e).copied().unwrap_or(e);
        let tracking = if visible > a {
            self.tracking_pen.get(visible - 1).copied().unwrap_or(0.0)
                - self.tracking_pen.get(a).copied().unwrap_or(0.0)
        } else {
            0.0
        };
        let delta = match self
            .shaped
            .fragment_width_delta(a..e, self.fragment_measurement.borrow_mut().as_deref_mut())
        {
            Ok(delta) => delta,
            Err(error) => {
                let _ = self.fragment_fault.set(error);
                return f64::INFINITY;
            }
        };
        self.pen_at(e) - self.pen_at(a) + tracking + delta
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
        // Whole-source shaping faults are permanent for this Shaped value;
        // a failed actual fragment belongs only to the box that reached it.
        if self.shaped.error.is_some() {
            return;
        }
        let frame = TextBox::new(frame.width, frame.height);
        if self.state.laid_out && self.state.frame == frame {
            return;
        }
        self.projection_admitted = false;
        let _ = self.fragment_fault.take();
        let mut state = std::mem::take(&mut self.state);
        let memory = self
            .font_owner
            .as_ref()
            .map_or_else(|| state.allocation_memory(), |owner| owner.allocation_memory());
        *self.fragment_measurement.get_mut() = (!self.shaped.ligatures.is_empty())
            .then(|| Box::new(fragments::Measurement::new(memory, self.shaped.ligatures.len())));
        lines::layout(self, frame, &mut state);
        // Decomposition is layout-local. It never enters the whole-source
        // shape cache, a retained Paragraph clone or the next actual box.
        let _ = self.fragment_measurement.get_mut().take();
        self.state = state;
    }

    /// Admits the actual final native projection, separately from intrinsic
    /// measurement. The constructor's same-box layout cannot skip this check.
    pub(crate) fn admit(&mut self, frame: TextBox) -> Result<(), super::font::FontError> {
        self.layout(frame);
        if let Some(error) = self.error() {
            return Err(error.clone());
        }
        if !self.projection_admitted {
            if let Err(error) = self.validate_drawn_outlines() {
                let _ = self.fragment_fault.set(error.clone());
                return Err(error);
            }
            self.projection_admitted = true;
        }
        Ok(())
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
        self.shaped.graphemes.get(g).map_or(self.shaped.text.len(), |gr| gr.start)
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

    fn leading(&self, g: usize, fallback: f64) -> f64 {
        if self.state.levels.get(g).copied().unwrap_or(0) & 1 == 0 {
            self.state.xs.get(g).copied().unwrap_or(fallback)
        } else {
            self.state.rs.get(g).copied().unwrap_or(fallback)
        }
    }

    fn trailing(&self, g: usize, fallback: f64) -> f64 {
        if self.state.levels.get(g).copied().unwrap_or(0) & 1 == 0 {
            self.state.rs.get(g).copied().unwrap_or(fallback)
        } else {
            self.state.xs.get(g).copied().unwrap_or(fallback)
        }
    }

    fn caret_edge(&self, line: &LineBox, b: usize, affinity: Affinity) -> f64 {
        if line.start >= line.end {
            return line.x;
        }
        let b = b.clamp(line.start, line.end);
        let x = if affinity == Affinity::Downstream && b < line.end || b == line.start {
            self.leading(b, line.x)
        } else {
            self.trailing(b - 1, line.x)
        };
        if let Some(edge) = self.right_edge().filter(|_| b > line.fit) {
            if self.style.direction == crate::layout::Direction::Ltr {
                let fit = if line.fit > line.start { self.trailing(line.fit - 1, line.x) } else { line.x };
                return x.min(edge.max(fit));
            }
            return x.max(0.0);
        }
        x
    }

    /// The caret for `offset`.
    pub fn caret(&self, offset: usize, affinity: Affinity) -> Caret {
        let b = self.boundary(offset);
        let index = self.line_index(b, affinity);
        match self.state.lines.get(index) {
            Some(line) => Caret {
                x: self.caret_edge(line, b, affinity),
                top: line.top,
                height: line.height(),
                line: index,
            },
            None => Caret::default(),
        }
    }

    /// The caret position nearest `x` on `line` (clamped to the lines).
    pub fn hit_line(&self, line: usize, x: f64) -> Hit {
        let index = line.min(self.state.lines.len().saturating_sub(1));
        let Some(l) = self.state.lines.get(index) else {
            return Hit { offset: 0, affinity: Affinity::Downstream };
        };
        let mut best = Hit { offset: self.byte_offset(l.start), affinity: Affinity::Downstream };
        let mut distance = f64::INFINITY;
        let mut best_contains = false;
        let mut consider = |at: usize, affinity, position: f64, contains: bool| {
            let own = (position - x).abs();
            // Opposite-direction cells can share an edge with different
            // logical carets. At equal distance prefer the actual cell
            // under the pointer; otherwise preserve the existing tie order.
            if own < distance || own == distance && (contains || !best_contains) {
                distance = own;
                best_contains = contains;
                best = Hit { offset: self.byte_offset(at), affinity };
            }
        };
        for &g in &self.state.visual[l.visual_start..l.visual_end] {
            if g >= l.content || self.has_flag(g, CONTROL | TERMINATOR) {
                continue;
            }
            let after = g + 1;
            let trailing = self.trailing(g, l.x);
            let affinity = if l.soft && after == l.end
                || after < l.end && (self.leading(after, trailing) - trailing).abs() > FIT_EPSILON
            {
                Affinity::Upstream
            } else {
                Affinity::Downstream
            };
            let leading = self.leading(g, l.x);
            let contains = x >= leading.min(trailing) && x <= leading.max(trailing);
            consider(g, Affinity::Downstream, leading, contains);
            consider(after, affinity, trailing, contains);
        }
        if let Some(e) = l.ellipsis {
            let right = e.x + self.ellipsis(l.start, e.at).advance;
            let contains = x >= e.x.min(right) && x <= e.x.max(right);
            consider(e.at, Affinity::Downstream, e.x, contains);
            consider(e.resume, Affinity::Downstream, right, contains);
        }
        best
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
            let (first, last) = (a.max(line.start), b.min(line.end));
            self.visual_rects(line, first, last, true, out);
        }
    }

    fn visual_rects(&self, line: &LineBox, start: usize, end: usize, breaks: bool, out: &mut Vec<Rect64>) {
        let mut current: Option<Rect64> = None;
        for &g in &self.state.visual[line.visual_start..line.visual_end] {
            if g < start || g >= end || self.state.hidden[g] || self.has_flag(g, CONTROL) {
                continue;
            }
            let left = self.state.xs[g];
            let mut right = self.state.rs[g];
            if self.has_flag(g, TERMINATOR) {
                if !breaks {
                    continue;
                }
                right = left + self.shaped.space;
            }
            if right <= left {
                continue;
            }
            if let Some(rect) = current.as_mut()
                && (rect.x + rect.width - left).abs() <= FIT_EPSILON
            {
                rect.width = right - rect.x;
            } else {
                if let Some(rect) = current.take() {
                    out.push(rect);
                }
                current = Some(Rect64::new(left, line.top, right - left, line.height()));
            }
        }
        if let Some(rect) = current {
            out.push(rect);
        }
    }

    /// Visible glyph-range rectangles in grapheme indices, excluding line
    /// terminators and text hidden by truncation (TX6, TX12).
    pub fn range_rects(&self, start: usize, end: usize, out: &mut Vec<Rect64>) {
        for line in self.state.lines.iter().take(self.drawn_lines()) {
            self.visual_rects(line, start.max(line.start), end.min(line.content), false, out);
        }
    }

    pub fn range_visible(&self, start: usize, end: usize) -> bool {
        if start >= end || end > self.grapheme_count() {
            return false;
        }
        (start..end).all(|g| {
            if self.state.hidden.get(g).copied().unwrap_or(false) {
                return false;
            }
            let line = self.line_index(g, Affinity::Downstream);
            if line >= self.drawn_lines() {
                return false;
            }
            let Some(line) = self.state.lines.get(line) else {
                return false;
            };
            if self.clips() {
                let left = self.state.xs.get(g).copied().unwrap_or(line.x);
                let right = self.state.rs.get(g).copied().unwrap_or(left);
                self.state.frame.width.is_none_or(|w| left >= 0.0 && right <= w)
                    && self
                        .state
                        .frame
                        .height
                        .is_none_or(|h| line.top >= 0.0 && line.top + line.height() <= h)
            } else {
                true
            }
        })
    }

    /// The spans of a decoration over `start..end` on the drawn lines,
    /// without hanging spaces and line breaks (TX7; I3's preedit underline).
    pub fn decorations(&self, start: usize, end: usize, kind: DecorationLine, out: &mut Vec<DecorationSpan>) {
        let (a, b) = (self.boundary(start.min(end)), self.boundary(start.max(end)));
        for (index, line) in self.state.lines.iter().enumerate().take(self.drawn_lines()) {
            self.decoration_range(index, line, a.max(line.start), b.min(line.content), kind, out);
        }
    }

    fn decoration_range(
        &self,
        index: usize,
        line: &LineBox,
        start: usize,
        end: usize,
        kind: DecorationLine,
        out: &mut Vec<DecorationSpan>,
    ) {
        for &g in &self.state.visual[line.visual_start..line.visual_end] {
            if g < start || g >= end || self.state.hidden[g] || self.has_flag(g, CONTROL | TERMINATOR) {
                continue;
            }
            let Some(gr) = self.shaped.graphemes.get(g) else { continue };
            let Some(face) = self.shaped.faces.get(gr.face) else { continue };
            let (offset, thickness) = match kind {
                DecorationLine::Underline => face.underline,
                DecorationLine::Strikethrough => face.strikeout,
                DecorationLine::Overline => (-face.ascent + 0.0, face.underline.1),
            };
            let (x, right) = (self.state.xs[g], self.state.rs[g]);
            if right <= x {
                continue;
            }
            if let Some(last) = out.last_mut()
                && last.line == index
                && last.offset == offset
                && last.thickness == thickness
                && (last.x + last.width - x).abs() <= FIT_EPSILON
            {
                last.width = right - last.x;
            } else {
                out.push(DecorationSpan {
                    line: index,
                    x,
                    width: right - x,
                    baseline: line.baseline(),
                    offset,
                    thickness,
                });
            }
        }
    }

    // --- glyphs -------------------------------------------------------------

    /// Exact same whole-source/actual-fragment piece owner as paint.
    fn glyph_pieces(&self, g: usize) -> &[shaping::GlyphPiece] {
        match self.state.fragment_ranges.get(g).and_then(Option::as_ref) {
            Some(range) => self.state.fragment_glyphs.get(range.clone()).unwrap_or_default(),
            None => self
                .shaped
                .graphemes
                .get(g)
                .and_then(|gr| self.shaped.glyphs.get(gr.glyph_start..gr.glyph_end))
                .unwrap_or_default(),
        }
    }

    /// The bounded real draw decoder runs once per distinct face/glyph in
    /// this native projection, before any partial paragraph can be painted.
    /// Leases preserve the exact immutable face even for frozen relayout.
    fn validate_drawn_outlines(&self) -> Result<(), super::font::FontError> {
        let mut checked = crate::base::hash::WordSet::default();
        let mut check = |face: usize, pieces: &[shaping::GlyphPiece]| -> Result<(), super::font::FontError> {
            if pieces.is_empty() || self.shaped.faces.get(face).is_none_or(|f| f.size <= 0.0) {
                return Ok(());
            }
            let lease = self
                .shaped
                .face_leases
                .get(face)
                .and_then(Option::as_ref)
                .ok_or(super::font::FontError::Malformed("retained native glyph face"))?;
            for piece in pieces {
                let key = (u64::from(self.shaped.faces[face].id.0) << 16) | u64::from(piece.glyph);
                if checked.insert(key) {
                    lease.face().glyph_outline(super::GlyphId(piece.glyph))?;
                }
            }
            Ok(())
        };
        for line in self.state.lines.iter().take(self.drawn_lines()) {
            let mut ellipsis_done = false;
            for g in line.start..line.end {
                if let Some(e) = line.ellipsis.filter(|e| e.at == g) {
                    let piece = self.ellipsis(line.start, e.at);
                    check(piece.face, &piece.glyphs)?;
                    ellipsis_done = true;
                }
                if self.state.hidden.get(g).copied().unwrap_or(false) {
                    continue;
                }
                let Some(grapheme) = self.shaped.graphemes.get(g) else { continue };
                check(grapheme.face, self.glyph_pieces(g))?;
            }
            if let Some(e) = line.ellipsis.filter(|_| !ellipsis_done) {
                let piece = self.ellipsis(line.start, e.at);
                check(piece.face, &piece.glyphs)?;
            }
        }
        Ok(())
    }

    /// Appends the drawn lines' glyphs, moved by `origin` (the content box
    /// in the painted node's px), to `glyphs`, and their style ranges to
    /// `lines`. Nothing is drawn for a range at size 0.
    pub fn write_glyphs(&self, origin: Point64, glyphs: &mut Vec<Glyph>, lines: &mut Vec<GlyphLine>) {
        if self.error().is_some() {
            return;
        }
        for (index, line) in self.state.lines.iter().enumerate().take(self.drawn_lines()) {
            let mut ellipsis_done = false;
            for g in line.start..line.end {
                if let Some(e) = line.ellipsis.filter(|e| e.at == g) {
                    self.push_ellipsis(line, e, index, origin, glyphs, lines);
                    ellipsis_done = true;
                }
                if self.state.hidden.get(g).copied().unwrap_or(false) {
                    continue;
                }
                let Some(gr) = self.shaped.graphemes.get(g) else { continue };
                let size = self.shaped.faces.get(gr.face).map_or(0.0, |f| f.size);
                if size <= 0.0 {
                    continue;
                }
                let face = self.shaped.faces.get(gr.face).map_or(u32::MAX, |f| f.id.0);
                let owner_end = self.state.glyph_owner_ends.get(g).copied().unwrap_or(g + 1).min(line.end);
                let x = self
                    .state
                    .xs
                    .get(g..owner_end)
                    .unwrap_or_default()
                    .iter()
                    .copied()
                    .fold(f64::INFINITY, f64::min);
                let x = if x.is_finite() { x } else { self.state.xs.get(g).copied().unwrap_or(0.0) };
                let right = self.state.rs.get(g).copied().unwrap_or(x);
                let first = glyphs.len();
                let pieces = self.glyph_pieces(g);
                for piece in pieces {
                    glyphs.push(Glyph {
                        face,
                        glyph: u32::from(piece.glyph),
                        mirrored: piece.mirrored,
                        x: origin.x + x + piece.dx,
                        dy: piece.dy,
                    });
                }
                Self::glyph_line(
                    GlyphLine {
                        line: index,
                        baseline: origin.y + line.baseline(),
                        glyphs: first..glyphs.len(),
                        size,
                        span: self.span_index(g),
                        start: g,
                        end: g + 1,
                        bounds: Rect64::new(x, line.top, (right - x).max(0.0), line.height()),
                    },
                    lines,
                );
            }
            if let Some(e) = line.ellipsis.filter(|_| !ellipsis_done) {
                self.push_ellipsis(line, e, index, origin, glyphs, lines);
            }
        }
    }

    fn glyph_line(candidate: GlyphLine, lines: &mut Vec<GlyphLine>) {
        if candidate.glyphs.is_empty() {
            return;
        }
        if let Some(previous) = lines.last_mut()
            && previous.line == candidate.line
            && previous.span == candidate.span
            && previous.size == candidate.size
            && previous.glyphs.end == candidate.glyphs.start
        {
            previous.glyphs.end = candidate.glyphs.end;
            previous.end = candidate.end;
            let right =
                (previous.bounds.x + previous.bounds.width).max(candidate.bounds.x + candidate.bounds.width);
            previous.bounds.x = previous.bounds.x.min(candidate.bounds.x);
            previous.bounds.width = right - previous.bounds.x;
        } else {
            lines.push(candidate);
        }
    }

    fn push_ellipsis(
        &self,
        line: &LineBox,
        e: lines::Ellipsis,
        index: usize,
        origin: Point64,
        glyphs: &mut Vec<Glyph>,
        lines: &mut Vec<GlyphLine>,
    ) {
        let ellipsis = self.ellipsis(line.start, e.at);
        let face = self.shaped.faces.get(ellipsis.face).map_or(u32::MAX, |f| f.id.0);
        let size = self.shaped.faces.get(ellipsis.face).map_or(0.0, |f| f.size);
        if size <= 0.0 {
            return;
        }
        let first = glyphs.len();
        for piece in &ellipsis.glyphs {
            glyphs.push(Glyph {
                face,
                glyph: u32::from(piece.glyph),
                mirrored: piece.mirrored,
                x: origin.x + e.x + piece.dx,
                dy: piece.dy,
            });
        }
        let start = if e.at > line.start { e.at - 1 } else { e.at };
        Self::glyph_line(
            GlyphLine {
                line: index,
                baseline: origin.y + line.baseline(),
                glyphs: first..glyphs.len(),
                size,
                span: (e.at > line.start).then(|| self.span_index(start)).flatten(),
                start,
                end: e.at,
                bounds: Rect64::new(e.x, line.top, ellipsis.advance, line.height()),
            },
            lines,
        );
    }

    /// Decoration geometry for a painted style range, including an ellipsis.
    pub fn glyph_decorations(&self, range: &GlyphLine, kind: DecorationLine, out: &mut Vec<DecorationSpan>) {
        let first = out.len();
        if let Some(line) = self.state.lines.get(range.line) {
            self.decoration_range(
                range.line,
                line,
                range.start.max(line.start),
                range.end.min(line.content),
                kind,
                out,
            );
        }
        if out.len() > first
            && let Some(last) = out.last_mut()
        {
            last.width = (range.bounds.x + range.bounds.width - last.x).max(last.width);
        } else if range.bounds.width > 0.0 {
            let face_index = if range.start < range.end {
                self.shaped.graphemes.get(range.start).map_or(self.shaped.ellipsis.face, |g| g.face)
            } else {
                self.shaped.ellipsis.face
            };
            if let Some(face) = self.shaped.faces.get(face_index) {
                let (offset, thickness) = match kind {
                    DecorationLine::Underline => face.underline,
                    DecorationLine::Strikethrough => face.strikeout,
                    DecorationLine::Overline => (-face.ascent, face.underline.1),
                };
                out.push(DecorationSpan {
                    line: range.line,
                    x: range.bounds.x,
                    width: range.bounds.width,
                    baseline: self.state.lines.get(range.line).map_or(0.0, LineBox::baseline),
                    offset,
                    thickness,
                });
            }
        }
    }

    fn is_gap(&self, g: usize) -> bool {
        self.has_flag(g, GAP)
    }
}
