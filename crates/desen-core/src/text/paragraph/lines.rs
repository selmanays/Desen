//! Line breaking (TX9), visible lines and truncation (TX10), alignment and
//! justification (TX8), line boxes (TX5) and the block's vertical place
//! (TX11).

use crate::layout::Direction;

use super::shaping::{HANG, TERMINATOR};
use super::style::{Overflow, ParagraphKind, TextAlign, VerticalAlign, Wrapping};
use super::{FIT_EPSILON, Paragraph, TextBox};

/// "…" in place of graphemes `at..resume` (TX10), drawn at `x`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Ellipsis {
    pub at: usize,
    pub resume: usize,
    pub x: f64,
}

/// One line. Grapheme indices: `start..end` is the whole line, `content`
/// where a caret at its end goes (before hanging spaces and a line break),
/// `fit` the end of what counts for fitting (before any trailing spaces).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct LineBox {
    pub start: usize,
    pub end: usize,
    pub content: usize,
    pub fit: usize,
    /// Ends with a line terminator.
    pub hard: bool,
    /// Ends at a soft wrap: another line of the same paragraph follows.
    pub soft: bool,
    /// The width alignment uses.
    pub width: f64,
    pub x: f64,
    pub top: f64,
    /// The line box above and below the baseline (TX5).
    pub above: f64,
    pub below: f64,
    pub ellipsis: Option<Ellipsis>,
}

impl LineBox {
    pub fn height(&self) -> f64 {
        self.above + self.below
    }

    pub fn baseline(&self) -> f64 {
        self.top + self.above
    }

    fn new(start: usize, end: usize, content: usize, fit: usize, width: f64) -> LineBox {
        LineBox {
            start,
            end,
            content,
            fit,
            hard: false,
            soft: false,
            width,
            x: 0.0,
            top: 0.0,
            above: 0.0,
            below: 0.0,
            ellipsis: None,
        }
    }
}

/// A paragraph's layout for one box. `xs[g]` is grapheme `g`'s left edge;
/// `rs[g]` the caret after it on its line (tracking and justification
/// included); hidden graphemes are replaced by an ellipsis.
#[derive(Debug, Clone, Default)]
pub(super) struct LineState {
    pub laid_out: bool,
    pub frame: TextBox,
    pub lines: Vec<LineBox>,
    pub visible: usize,
    pub truncated: bool,
    pub xs: Vec<f64>,
    pub rs: Vec<f64>,
    pub hidden: Vec<bool>,
}

pub(super) fn layout(p: &Paragraph, frame: TextBox, state: &mut LineState) {
    state.laid_out = true;
    state.frame = frame;
    state.lines.clear();
    state.truncated = false;
    let n = p.grapheme_count();
    state.hidden.clear();
    state.hidden.resize(n, false);
    state.xs.clear();
    state.xs.resize(n, 0.0);
    state.rs.clear();
    state.rs.resize(n, 0.0);

    let wrapping = if frame.width.is_some() { p.style.wrapping } else { Wrapping::Off };
    for (start, content, end) in p.hard_paragraphs() {
        break_paragraph(p, (start, content, end), frame.width, wrapping, &mut state.lines);
    }
    for line in &mut state.lines {
        line_box(p, line, &state.hidden);
    }
    state.visible = visible_count(p, frame, &state.lines);
    if p.kind == ParagraphKind::Text {
        truncate(p, frame, state);
    }
    place(p, frame, state);

    let mut y = 0.0;
    for line in &mut state.lines {
        line.top = y;
        y += line.height();
    }
    let visible: f64 = state.lines.iter().take(state.visible).map(LineBox::height).sum();
    let mut offset = match (p.style.vertical_alignment, frame.height) {
        (VerticalAlign::Top, _) | (_, None) => 0.0,
        (VerticalAlign::Center, Some(h)) => (h - visible) / 2.0,
        (VerticalAlign::Bottom, Some(h)) => h - visible,
    };
    // An input scrolls from its top: text taller than the box starts there.
    if p.kind.is_input() {
        offset = offset.max(0.0);
    }
    for line in &mut state.lines {
        line.top += offset;
    }
}

/// Breaks one hard paragraph `start..end` (content before `content`) into
/// lines: greedily at the last opportunity that fits, a word that does not
/// fit on its own line between graphemes (TX9).
fn break_paragraph(
    p: &Paragraph,
    (first, content, end): (usize, usize, usize),
    width: Option<f64>,
    wrapping: Wrapping,
    out: &mut Vec<LineBox>,
) {
    // The first soft break opportunity at or after `b`, or `content`.
    let next_opportunity = |b: usize| match wrapping {
        Wrapping::Words => p.next_word_break_at(b).min(content),
        Wrapping::Characters => b.min(content),
        Wrapping::Off => content,
    };
    let hard = end > content;
    let mut start = first;
    loop {
        let fit = p.fit_end_at(content).max(start);
        let rest = p.width(start, fit);
        let limit = match width {
            Some(w) if wrapping != Wrapping::Off && rest > w + FIT_EPSILON => w,
            _ => {
                // The rest fits. Trailing spaces before the break or the
                // end count while they fit and hang past the edge.
                let full = p.width(start, content);
                let line_width = match width {
                    Some(w) if wrapping != Wrapping::Off => rest.max(full.min(w)),
                    _ => full,
                };
                let mut line = LineBox::new(start, end, content, fit, line_width);
                line.hard = hard;
                out.push(line);
                return;
            }
        };
        let mut best = None;
        let mut b = next_opportunity(start + 1);
        while b < content {
            if p.fit_width(start, b) > limit + FIT_EPSILON {
                break;
            }
            best = Some(b);
            b = next_opportunity(b + 1);
        }
        let mut b = match best {
            Some(b) => b,
            None => {
                let next = next_opportunity(start + 1);
                let word_end = p.fit_end_at(next).max(start + 1);
                let mut e = start + 1;
                for g in start + 2..=word_end {
                    if p.width(start, g) <= limit + FIT_EPSILON {
                        e = g;
                    } else {
                        break;
                    }
                }
                e
            }
        };
        // Spaces after the break hang on this line.
        while b < content && p.has_flag(b, HANG) {
            b += 1;
        }
        if b >= content {
            let mut line = LineBox::new(start, end, content, fit, rest);
            line.hard = hard;
            out.push(line);
            return;
        }
        let fit = p.fit_end_at(b).max(start);
        let mut line = LineBox::new(start, b, fit, fit, p.width(start, fit));
        line.soft = true;
        out.push(line);
        start = b;
    }
}

/// TX5: the smallest box around the half-leading boxes of the faces drawn
/// on the line, baselines aligned; the requested family's face for a line
/// that draws nothing.
fn line_box(p: &Paragraph, line: &mut LineBox, hidden: &[bool]) {
    let mut faces = (line.start..line.end)
        .filter(|&g| !hidden.get(g).copied().unwrap_or(false))
        .filter_map(|g| p.shaped.graphemes.get(g))
        .filter(|gr| !gr.has(TERMINATOR))
        .map(|gr| gr.face)
        .chain(line.ellipsis.map(|e| p.ellipsis(line.start, e.at).face))
        .peekable();
    let (mut above, mut below) = (f64::NEG_INFINITY, f64::NEG_INFINITY);
    let drawn_any = faces.peek().is_some();
    for face in faces.chain((!drawn_any).then_some(0)) {
        if let Some(f) = p.shaped.faces.get(face) {
            above = above.max(f.above);
            below = below.max(f.below);
        }
    }
    line.above = if above.is_finite() { above } else { 0.0 };
    line.below = if below.is_finite() { below } else { 0.0 };
}

/// TX10: the lines that fit in the box height, at most `max-lines`, and
/// always at least one. An input shows every line and scrolls (TX14, I9).
fn visible_count(p: &Paragraph, frame: TextBox, lines: &[LineBox]) -> usize {
    if p.kind.is_input() {
        return lines.len();
    }
    let cap = p.style.max_lines.map_or(usize::MAX, |m| usize::try_from(m).unwrap_or(usize::MAX));
    let mut y = 0.0;
    let mut count = 0;
    for line in lines {
        if count >= cap {
            break;
        }
        let h = line.height();
        if let Some(height) = frame.height
            && count > 0
            && y + h > height + FIT_EPSILON
        {
            break;
        }
        y += h;
        count += 1;
    }
    count
}

fn truncate(p: &Paragraph, frame: TextBox, state: &mut LineState) {
    let total = state.lines.len();
    let visible = state.visible;
    if visible == 0 {
        return;
    }
    let overflows = |line: &LineBox| frame.width.is_some_and(|w| line.width > w + FIT_EPSILON);
    match p.style.overflow {
        Overflow::Visible => {}
        Overflow::Clip => {
            state.truncated = visible < total || state.lines.iter().take(visible).any(overflows);
        }
        Overflow::Ellipsis => ellipsize_lines(p, frame, state),
        Overflow::MiddleEllipsis => {
            let first_wraps = state.lines.first().is_some_and(|l| l.soft || overflows(l));
            if visible == 1 && first_wraps {
                middle_ellipsis(p, frame, state);
            } else {
                ellipsize_lines(p, frame, state);
            }
        }
    }
}

/// `ellipsis`: every visible line that overflows the width, and the last
/// visible line when text follows it, ends with "…" after as many of its
/// graphemes as fit.
fn ellipsize_lines(p: &Paragraph, frame: TextBox, state: &mut LineState) {
    let total = state.lines.len();
    let visible = state.visible;
    let limit = frame.width.unwrap_or(f64::INFINITY);
    for index in 0..visible {
        let Some(line) = state.lines.get(index).copied() else { continue };
        let hidden_after = index + 1 == visible && visible < total;
        if !hidden_after && line.width <= limit + FIT_EPSILON {
            continue;
        }
        let mut at = line.content;
        let width = loop {
            let width = p.width(line.start, at)
                + if at > line.start { p.tracking_at(at - 1) } else { 0.0 }
                + p.ellipsis(line.start, at).advance;
            if width <= limit + FIT_EPSILON || at == line.start {
                break width;
            }
            at -= 1;
        };
        for slot in state.hidden.get_mut(at..line.end).unwrap_or_default() {
            *slot = true;
        }
        if let Some(line) = state.lines.get_mut(index) {
            line.width = width;
            line.ellipsis = Some(Ellipsis { at, resume: line.end, x: 0.0 });
            line_box(p, line, &state.hidden);
        }
        state.truncated = true;
    }
}

/// `middle-ellipsis` with one visible line: the first hard paragraph on one
/// line, its middle graphemes replaced by "…", keeping as many from its
/// start and end as fit, the start first.
fn middle_ellipsis(p: &Paragraph, frame: TextBox, state: &mut LineState) {
    let last = state.lines.iter().position(|l| !l.soft).unwrap_or(state.lines.len().saturating_sub(1));
    let (Some(first), Some(tail)) = (state.lines.first().copied(), state.lines.get(last).copied()) else {
        return;
    };
    let (start, content) = (first.start, tail.content);
    let limit = frame.width.unwrap_or(f64::INFINITY);
    let width = |a: usize, b: usize| {
        p.width(start, a)
            + if a > start { p.tracking_at(a - 1) } else { 0.0 }
            + p.ellipsis(start, a).advance
            + if b < content { p.tracking_at(a.saturating_sub(1)) } else { 0.0 }
            + p.width(b, content)
    };
    let (mut a, mut b) = (start, content);
    loop {
        let mut grew = false;
        if a < b && width(a + 1, b) <= limit + FIT_EPSILON {
            a += 1;
            grew = true;
        }
        if b > a && width(a, b - 1) <= limit + FIT_EPSILON {
            b -= 1;
            grew = true;
        }
        if !grew {
            break;
        }
    }
    for slot in state.hidden.get_mut(a..b).unwrap_or_default() {
        *slot = true;
    }
    let fit = p.fit_end_at(content).max(start);
    let mut line = LineBox::new(start, tail.end, content, fit, width(a, b));
    line.hard = tail.hard;
    line.ellipsis = Some(Ellipsis { at: a, resume: b, x: 0.0 });
    line_box(p, &mut line, &state.hidden);
    state.lines.splice(0..=last, [line]);
    state.visible = 1;
    state.truncated = true;
}

#[derive(Clone, Copy, PartialEq)]
enum Side {
    Left,
    Center,
    Right,
}

/// TX8: aligns each line in the box width (or the widest line when the box
/// is unbounded) and positions its graphemes.
fn place(p: &Paragraph, frame: TextBox, state: &mut LineState) {
    let align_width = frame.width.unwrap_or_else(|| state.lines.iter().map(|l| l.width).fold(0.0, f64::max));
    let rtl = p.style.direction == Direction::Rtl;
    let side = match (p.style.alignment, rtl) {
        (TextAlign::Left, _) | (TextAlign::Start | TextAlign::Justify, false) | (TextAlign::End, true) => {
            Side::Left
        }
        (TextAlign::Right, _) | (TextAlign::Start | TextAlign::Justify, true) | (TextAlign::End, false) => {
            Side::Right
        }
        (TextAlign::Center, _) => Side::Center,
    };
    let LineState { lines, xs, rs, hidden, .. } = state;
    let mut set = |g: usize, x: f64, r: f64| {
        if let (Some(xg), Some(rg)) = (xs.get_mut(g), rs.get_mut(g)) {
            *xg = x;
            *rg = r;
        }
    };
    for line in lines.iter_mut() {
        let mut justify = 0.0;
        if p.style.alignment == TextAlign::Justify
            && line.soft
            && line.ellipsis.is_none()
            && let Some(w) = frame.width
        {
            let gaps = (line.start..line.fit.saturating_sub(1)).filter(|&g| p.is_gap(g)).count();
            if gaps > 0 && line.width < w {
                justify = (w - line.width) / gaps as f64;
                line.width = w;
            }
        }
        let x = if line.width > align_width + FIT_EPSILON {
            // A line wider than the box starts at its start edge.
            if rtl { align_width - line.width } else { 0.0 }
        } else {
            match side {
                Side::Left => 0.0,
                Side::Right => align_width - line.width,
                Side::Center => (align_width - line.width) / 2.0,
            }
        };
        line.x = x + 0.0;

        let (at, resume) = match line.ellipsis {
            Some(e) => (e.at, e.resume),
            None => (line.content, line.content),
        };
        let has_ellipsis = line.ellipsis.is_some();
        let mut x = line.x;
        for g in line.start..at {
            let left = x;
            x += p.shaped.graphemes.get(g).map_or(0.0, |gr| gr.advance);
            if g + 1 < at || has_ellipsis {
                x += p.tracking_at(g);
            }
            if justify > 0.0 && p.is_gap(g) && g + 1 < line.fit {
                x += justify;
            }
            set(g, left, x);
        }
        if let Some(e) = line.ellipsis.as_mut() {
            e.x = x;
            x += p.ellipsis(line.start, e.at).advance;
            if resume < line.content {
                x += p.tracking_at(e.at.saturating_sub(1));
            }
            for g in at..resume.min(line.end) {
                set(g, e.x, e.x);
            }
        }
        // The suffix a middle ellipsis keeps, then hanging spaces and the
        // line break, which take no tracking.
        let from = if has_ellipsis { resume } else { line.content };
        for g in from..line.end {
            if hidden.get(g).copied().unwrap_or(false) {
                continue;
            }
            let left = x;
            x += p.shaped.graphemes.get(g).map_or(0.0, |gr| gr.advance);
            if g + 1 < line.content {
                x += p.tracking_at(g);
            }
            set(g, left, x);
        }
    }
}
