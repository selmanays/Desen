//! A text input's laid-out display text as the input model sees it
//! ([`TextLayoutQuery`], schema/03 I3), and the input's own scrolling (I9).
//!
//! The paragraph is the input's display text (value with any preedit) laid
//! out in the input's content box, which is at `origin` in the input's
//! local px. The text scrolls under the box by `scroll`: a `line` input
//! horizontally, a `multiline` one vertically. Everything here is in the
//! input's local px, where pointer positions arrive.

use desen_frame::{Point, Rect};

use crate::interaction::text_edit::TextLayoutQuery;
use crate::paint::{Point64, Rect64};

use super::paragraph::{Affinity, Paragraph, ParagraphKind};

#[derive(Debug, Clone, Copy)]
pub struct InputGeometry<'a> {
    paragraph: &'a Paragraph,
    origin: Point64,
    scroll: Point64,
    caret_width: f64,
}

fn finite(v: f64) -> f64 {
    if v.is_finite() { v } else { 0.0 }
}

impl<'a> InputGeometry<'a> {
    /// `origin` is the content box's top-left in the input's local px,
    /// `scroll` the input's scroll offset and `caret_width` the resolved
    /// `input.caret.width`.
    pub fn new(paragraph: &'a Paragraph, origin: Point64, scroll: Point64, caret_width: f64) -> Self {
        let mut geometry = InputGeometry {
            paragraph,
            origin: Point64::new(finite(origin.x), finite(origin.y)),
            scroll: Point64::new(finite(scroll.x), finite(scroll.y)),
            caret_width: finite(caret_width).max(0.0),
        };
        // Hit testing and painting must use the same bounded offset, even
        // while autoscroll proposes a step beyond the content's edge (I9).
        geometry.scroll = if geometry.scroll == Point64::default() {
            // Zero is always in range. Static text must not scan all its
            // lines just to establish that its unchanged offset is zero.
            Point64::default()
        } else {
            geometry.clamp_scroll(geometry.scroll)
        };
        geometry
    }

    pub fn paragraph(&self) -> &'a Paragraph {
        self.paragraph
    }

    /// Where the paragraph's origin is drawn, in local px: the text moves
    /// against the scroll.
    pub fn text_origin(&self) -> Point64 {
        Point64::new(self.origin.x - self.scroll.x, self.origin.y - self.scroll.y)
    }

    /// The caret box at `offset` in local px (`input.caret.bounds` before
    /// the space conversion). It starts at the caret position.
    pub fn caret_bounds(&self, offset: usize, affinity: Affinity) -> Rect64 {
        let caret = self.paragraph.caret(offset, affinity);
        let o = self.text_origin();
        Rect64::new(o.x + caret.x, o.y + caret.top, self.caret_width, caret.height)
    }

    /// Whether `point`, in local px, lies on the painted highlight of the
    /// display range `start..end`: inside one of the line rectangles the
    /// selection paints (TX13), moved with the text.
    pub fn range_contains(&self, start: usize, end: usize, point: Point64) -> bool {
        let mut rects = Vec::new();
        self.paragraph.selection_rects(start, end, &mut rects);
        let o = self.text_origin();
        let (x, y) = (point.x - o.x, point.y - o.y);
        rects.iter().any(|r| x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)
    }

    /// The largest scroll offset: the text's extent past the content box,
    /// on the axis the input scrolls, with room for the caret at the end.
    pub fn max_scroll(&self) -> Point64 {
        let frame = self.paragraph.frame();
        let (width, height) = self.paragraph.content_size();
        match self.paragraph.kind() {
            ParagraphKind::LineInput => {
                let view = frame.width.unwrap_or(f64::INFINITY);
                Point64::new((width + self.caret_width - view).max(0.0), 0.0)
            }
            ParagraphKind::MultilineInput => {
                let view = frame.height.unwrap_or(f64::INFINITY);
                Point64::new(0.0, (height - view).max(0.0))
            }
            ParagraphKind::Text => Point64::default(),
        }
    }

    /// `scroll` clamped to `0..=max_scroll`.
    pub fn clamp_scroll(&self, scroll: Point64) -> Point64 {
        let max = self.max_scroll();
        Point64::new(finite(scroll.x).clamp(0.0, max.x) + 0.0, finite(scroll.y).clamp(0.0, max.y) + 0.0)
    }

    /// I9: the scroll offset that shows the caret at `offset` by the
    /// smallest move from the current one.
    pub fn reveal(&self, offset: usize) -> Point64 {
        let caret = self.paragraph.caret(offset, Affinity::Downstream);
        let frame = self.paragraph.frame();
        let mut scroll = self.scroll;
        let shift = |start: f64, len: f64, view: Option<f64>, at: f64| -> f64 {
            let Some(view) = view else { return at };
            if start < at {
                start
            } else if start + len > at + view {
                start + len - view
            } else {
                at
            }
        };
        match self.paragraph.kind() {
            ParagraphKind::LineInput => scroll.x = shift(caret.x, self.caret_width, frame.width, scroll.x),
            ParagraphKind::MultilineInput => {
                scroll.y = shift(caret.top, caret.height, frame.height, scroll.y)
            }
            ParagraphKind::Text => {}
        }
        self.clamp_scroll(scroll)
    }
}

fn rect(r: Rect64) -> Rect {
    Rect::new(r.x as f32, r.y as f32, r.width as f32, r.height as f32)
}

impl TextLayoutQuery for InputGeometry<'_> {
    fn caret_rect(&self, offset: usize) -> Rect {
        rect(self.caret_bounds(offset, Affinity::Downstream))
    }

    fn line_count(&self) -> usize {
        self.paragraph.line_count().max(1)
    }

    fn line_of(&self, offset: usize) -> usize {
        self.paragraph.line_of(offset, Affinity::Downstream)
    }

    fn line_bounds(&self, line: usize) -> (usize, usize) {
        self.paragraph.line_caret_range(line)
    }

    fn offset_on_line(&self, line: usize, x: f32) -> usize {
        self.paragraph.hit_line(line, f64::from(x) - self.text_origin().x).offset
    }

    fn offset_at_point(&self, point: Point) -> usize {
        let o = self.text_origin();
        self.paragraph.hit(f64::from(point.x) - o.x, f64::from(point.y) - o.y).offset
    }

    fn viewport_height(&self) -> f32 {
        let height = self.paragraph.frame().height.unwrap_or_else(|| self.paragraph.visible_height());
        height as f32
    }
}

#[cfg(test)]
mod tests {
    use std::sync::OnceLock;

    use desen_frame::{KeyInput, KeyPhase, Modifiers, Os};

    use super::*;
    use crate::interaction::text_edit::{InputConfig, InputKind, TextInput};
    use crate::text::paragraph::{TextBox, TextStyle};
    use crate::text::registry::FontRegistry;
    use crate::text::segment::EngineUnicode;

    const U: EngineUnicode = EngineUnicode;

    fn fonts() -> &'static FontRegistry {
        static FONTS: OnceLock<FontRegistry> = OnceLock::new();
        FONTS.get_or_init(|| FontRegistry::bundled().unwrap())
    }

    fn input(value: &str, kind: InputKind) -> TextInput {
        let config = InputConfig {
            kind,
            editable: true,
            readonly: false,
            secure: false,
            case: None,
            max_length: None,
            own_undo: true,
            rtl: false,
            os: Os::Linux,
        };
        let mut input = TextInput::new(value, config);
        input.focus_gained(0.0, false);
        input
    }

    fn paragraph(input: &TextInput, kind: ParagraphKind, frame: TextBox) -> Paragraph {
        let mut display = String::new();
        input.display(&mut display);
        let style =
            TextStyle { size: 12.0, family: crate::text::BundledFamily::Mono, ..TextStyle::default() };
        let mut p = Paragraph::new(fonts(), &display, &style, kind);
        p.layout(frame);
        p
    }

    fn key(name: &str) -> KeyInput {
        KeyInput {
            kind: KeyPhase::Down,
            key: name.to_string(),
            physical: name.to_string(),
            text: None,
            repeat: false,
            modifiers: Modifiers::default(),
            clipboard: None,
        }
    }

    /// Liberation Mono: every advance is 1229 of 2048 units.
    const ADVANCE: f64 = 12.0 * 1229.0 / 2048.0;

    #[test]
    fn a_line_input_scrolls_to_its_caret() {
        let value = "appearance.fill.color: #0D99FF";
        let i = input(value, InputKind::Line);
        let p = paragraph(&i, ParagraphKind::LineInput, TextBox::new(Some(100.0), Some(20.0)));
        assert_eq!(p.line_count(), 1);
        let origin = Point64::new(6.0, 4.0);
        let at_start = InputGeometry::new(&p, origin, Point64::default(), 2.0);
        // The first focus puts the caret at the end; revealing it scrolls
        // just enough to show the caret's right edge.
        assert_eq!(i.display_caret(), value.len());
        let scroll = at_start.reveal(i.display_caret());
        let text_width = ADVANCE * value.chars().count() as f64;
        assert!((scroll.x - (text_width + 2.0 - 100.0)).abs() < 1e-9);
        assert_eq!(scroll, at_start.max_scroll());
        let scrolled = InputGeometry::new(&p, origin, scroll, 2.0);
        let caret = scrolled.caret_rect(i.display_caret());
        assert!((f64::from(caret.x) + 2.0 - (6.0 + 100.0)).abs() < 1e-3, "{caret:?}");
        // Revealing the start scrolls back.
        assert_eq!(scrolled.reveal(0), Point64::default());
        // A caret already visible keeps the scroll.
        assert_eq!(scrolled.reveal(value.len() - 2), scroll);
        // Out-of-range scrolls clamp.
        assert_eq!(scrolled.clamp_scroll(Point64::new(-5.0, 9.0)), Point64::default());
    }

    #[test]
    fn pointer_presses_land_on_the_scrolled_text() {
        let value = "0123456789abcdefghij";
        let mut i = input(value, InputKind::Line);
        let p = paragraph(&i, ParagraphKind::LineInput, TextBox::new(Some(60.0), Some(20.0)));
        let origin = Point64::new(6.0, 4.0);
        let scroll = Point64::new(ADVANCE * 10.0, 0.0);
        let g = InputGeometry::new(&p, origin, scroll, 2.0);
        // Just right of the content box's left edge is character 10 ('a').
        let point = Point { x: 6.0 + (ADVANCE * 0.2) as f32, y: 10.0 };
        i.pointer_press(point, 1, false, 1.0, &U, &g);
        assert_eq!(i.selection(), (10, 10));
        // A double click selects the word under the pointer.
        i.pointer_release();
        i.pointer_press(point, 2, false, 1.2, &U, &g);
        assert_eq!(i.selection_range(), (0, value.len()));
    }

    #[test]
    fn a_multiline_input_moves_by_visual_lines() {
        let value = "one two three four five six seven eight nine";
        let mut i = input(value, InputKind::Multiline);
        let width = ADVANCE * 10.0 + 1.0;
        let frame = TextBox::new(Some(width), Some(40.0));
        let p = paragraph(&i, ParagraphKind::MultilineInput, frame);
        let lines: Vec<_> = p.lines().map(|l| &value[l.start..l.end]).collect();
        assert_eq!(lines, ["one two ", "three four ", "five six ", "seven ", "eight nine"]);
        let g = InputGeometry::new(&p, Point64::default(), Point64::default(), 2.0);
        assert_eq!(g.line_count(), 5);
        assert_eq!(g.line_bounds(0), (0, 7));
        assert_eq!(g.line_of(8), 1, "a wrap position belongs to the line it starts");
        // Home, then ArrowDown keeps the column across wrapped lines.
        i.key(&key("Home"), 1.0, &U, &g);
        assert_eq!(i.selection(), (34, 34), "the start of the last visual line");
        i.key(&key("ArrowUp"), 1.1, &U, &g);
        assert_eq!(i.selection(), (28, 28));
        i.key(&key("End"), 1.2, &U, &g);
        assert_eq!(i.selection(), (33, 33), "before the hanging space");
        // The text is taller than the box: the input scrolls vertically.
        let max = g.max_scroll();
        assert_eq!(max.x, 0.0);
        assert!((max.y - (p.visible_height() - 40.0)).abs() < 1e-9);
        let revealed = g.reveal(value.len());
        assert_eq!(revealed, max);
        assert!((f64::from(g.viewport_height()) - 40.0).abs() < 1e-9);
    }
}
