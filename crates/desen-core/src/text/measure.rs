//! [`TextMeasurer`]: the text of every layout node with text content, as
//! paragraphs, behind [`crate::layout::Measure`].
//!
//! The runtime sets each text node's displayed text, style and kind before
//! layout. The paragraph is shaped when it is first measured, placed or
//! asked for, so text that layout never reaches (a culled virtual item's,
//! S7) is not shaped; it is shaped again only after one of them changed,
//! and the heights asked at a width are remembered until then. After layout
//! the runtime places each paragraph in its content box with
//! [`TextMeasurer::place`] and paints and queries it from there.
//!
//! Shaping goes through a shape cache, so a text shown again in the same
//! shaping style (a remounted row's label, a repeated button title) reuses
//! the shaping of its earlier paragraph.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::layout::{Measure, NodeId, Rect, Size};

use super::paragraph::{Overflow, Paragraph, ParagraphKind, ShapeCache, TextBox, TextSpan, TextStyle};
use super::registry::FontRegistry;

/// How many widths each node remembers heights for: layout measures a node
/// at a few widths per frame (fit width, final width, minimum).
const REMEMBERED_WIDTHS: usize = 4;

/// The bytes of shaped text the shape cache keeps for reuse: about two
/// thousand short labels.
const SHAPE_CACHE_BYTES: usize = 4 << 20;

/// (width bits, fit height, first baseline) of a measurement.
type Height = (u64, f64, Option<f64>);

fn layout_spans(spans: &[TextSpan], base: &TextStyle, kind: ParagraphKind) -> Vec<(usize, usize, TextStyle)> {
    let base = base.effective(kind);
    let mut out: Vec<(usize, usize, TextStyle)> = Vec::new();
    for span in spans {
        let style = span.style.effective(kind);
        if style == base || span.start >= span.end {
            continue;
        }
        if let Some(last) = out.last_mut()
            && last.1 == span.start
            && last.2 == style
        {
            last.1 = span.end;
        } else {
            out.push((span.start, span.end, style));
        }
    }
    out
}

#[derive(Debug, Clone)]
struct Entry {
    /// What [`TextMeasurer::set`] gave, which the paragraph is built from.
    text: Rc<str>,
    style: TextStyle,
    spans: Vec<TextSpan>,
    kind: ParagraphKind,
    /// Shaped on first use.
    paragraph: OnceCell<Paragraph>,
    /// Recent measurements.
    heights: Vec<Height>,
}

impl Entry {
    /// Whether `text`, `style` and `kind` build the same paragraph.
    fn matches(&self, text: &str, style: &TextStyle, kind: ParagraphKind) -> bool {
        self.kind == kind && self.style.effective(kind) == style.effective(kind) && *self.text == *text
    }

    /// The paragraph, shaped without the shape cache: for
    /// [`TextMeasurer::paragraph`], which cannot update the cache.
    fn build(&self, fonts: &FontRegistry) -> Paragraph {
        Paragraph::new_spans(fonts, &self.text, &self.style, self.kind, &self.spans)
    }
}

#[derive(Debug, Clone)]
pub struct TextMeasurer {
    fonts: FontRegistry,
    nodes: BTreeMap<NodeId, Entry>,
    cache: ShapeCache,
}

impl TextMeasurer {
    #[cfg(test)]
    pub(crate) fn oracle_evict(&mut self) {
        for entry in self.nodes.values_mut() {
            let _ = entry.paragraph.take();
            entry.heights = Vec::new();
        }
        self.cache.oracle_evict();
    }

    pub fn new(fonts: FontRegistry) -> TextMeasurer {
        TextMeasurer { fonts, nodes: BTreeMap::new(), cache: ShapeCache::new(SHAPE_CACHE_BYTES) }
    }

    /// The faces paragraphs shape with; `&FontRegistry` is the paint
    /// `GlyphSource`.
    pub fn fonts(&self) -> &FontRegistry {
        &self.fonts
    }

    /// The actual displayed input and secure shaping fact, before unmount.
    pub(crate) fn native_display(&self, node: NodeId) -> Option<(Rc<str>, ParagraphKind, bool)> {
        self.nodes.get(&node).map(|entry| (entry.text.clone(), entry.kind, entry.style.secure))
    }

    /// Sets what node `node` displays: `content.text.value`, or a text
    /// input's display text (its value with any preedit, or its placeholder
    /// when empty). Returns whether that changes its paragraph, which is
    /// then shaped on its next use.
    pub fn set(&mut self, node: NodeId, text: &Rc<str>, style: &TextStyle, kind: ParagraphKind) -> bool {
        self.set_spans(node, text, style, kind, &[])
    }

    pub fn set_spans(
        &mut self,
        node: NodeId,
        text: &Rc<str>,
        style: &TextStyle,
        kind: ParagraphKind,
        spans: &[TextSpan],
    ) -> bool {
        if let Some(entry) = self.nodes.get_mut(&node)
            && entry.matches(text, style, kind)
        {
            if entry.spans == spans {
                return false;
            }
            if layout_spans(&entry.spans, &entry.style, kind) == layout_spans(spans, style, kind) {
                entry.spans.clear();
                entry.spans.extend_from_slice(spans);
                if let Some(paragraph) = entry.paragraph.get_mut() {
                    paragraph.update_spans(spans);
                }
                return false;
            }
        }
        let entry = Entry {
            text: Rc::clone(text),
            style: *style,
            spans: spans.to_vec(),
            kind,
            paragraph: OnceCell::new(),
            heights: Vec::new(),
        };
        self.nodes.insert(node, entry);
        true
    }

    /// Forgets a node; returns whether it had text.
    pub fn remove(&mut self, node: NodeId) -> bool {
        self.nodes.remove(&node).is_some()
    }

    /// Keeps only the nodes `keep` accepts.
    pub fn retain(&mut self, mut keep: impl FnMut(NodeId) -> bool) {
        self.nodes.retain(|&node, _| keep(node));
    }

    /// Whether a node's paragraph has been shaped since its text was set.
    pub fn is_shaped(&self, node: NodeId) -> bool {
        self.nodes.get(&node).is_some_and(|e| e.paragraph.get().is_some())
    }

    /// A node's paragraph, shaped now when it was not yet. It is laid out
    /// in the box it was last measured or placed in, or in an unbounded
    /// box.
    pub fn paragraph(&self, node: NodeId) -> Option<&Paragraph> {
        let entry = self.nodes.get(&node)?;
        Some(entry.paragraph.get_or_init(|| entry.build(&self.fonts)))
    }

    /// A node's paragraph, shaped, and its measurements.
    fn shaped(&mut self, node: NodeId) -> Option<(&mut Paragraph, &mut Vec<Height>)> {
        let entry = self.nodes.get_mut(&node)?;
        if entry.paragraph.get().is_none() {
            let paragraph =
                self.cache.paragraph_spans(&self.fonts, &entry.text, &entry.style, entry.kind, &entry.spans);
            entry.paragraph = OnceCell::from(paragraph);
        }
        Some((entry.paragraph.get_mut()?, &mut entry.heights))
    }

    /// Lays a node's paragraph out in its final content box (for a text
    /// input, the box it scrolls in) and returns it for paint and queries.
    pub fn place(&mut self, node: NodeId, frame: TextBox) -> Option<&Paragraph> {
        let (paragraph, _) = self.shaped(node)?;
        paragraph.layout(frame);
        Some(paragraph)
    }

    /// The fit height and first baseline at `width`.
    fn measure(&mut self, node: NodeId, width: f64) -> (f64, Option<f64>) {
        let Some((paragraph, heights)) = self.shaped(node) else { return (0.0, None) };
        let key = width.to_bits();
        if let Some(&(_, height, baseline)) = heights.iter().find(|(k, _, _)| *k == key) {
            return (height, baseline);
        }
        paragraph.layout(TextBox::new(Some(width), None));
        let height = paragraph.visible_height();
        let baseline = paragraph.first_baseline();
        if heights.len() >= REMEMBERED_WIDTHS {
            heights.remove(0);
        }
        heights.push((key, height, baseline));
        (height, baseline)
    }
}

impl Measure for TextMeasurer {
    fn max_content_width(&mut self, node: NodeId) -> f64 {
        self.shaped(node).map_or(0.0, |(p, _)| p.max_content_width())
    }

    fn height_for_width(&mut self, node: NodeId, width: f64) -> f64 {
        self.measure(node, width).0
    }

    /// A `line` input scrolls its text horizontally, so its content minimum
    /// on that axis is 0 (L6, I9).
    fn min_content_width(&mut self, node: NodeId) -> f64 {
        match self.shaped(node) {
            Some((p, _)) if p.kind() != ParagraphKind::LineInput => p.min_content_width(),
            _ => 0.0,
        }
    }

    /// 0 for a `multiline` input, which scrolls vertically (L6, I9), and
    /// when `overflow` is not `visible`.
    fn min_content_height(&mut self, node: NodeId, width: f64) -> f64 {
        match self.shaped(node).map(|(p, _)| &*p) {
            Some(p)
                if p.kind() == ParagraphKind::MultilineInput || p.style().overflow != Overflow::Visible =>
            {
                0.0
            }
            Some(_) => self.measure(node, width).0,
            None => 0.0,
        }
    }

    /// The first baseline of the text at the top of the box: measuring does
    /// not know the box height `vertical-alignment` places the text in.
    fn first_baseline(&mut self, node: NodeId, width: f64) -> Option<f64> {
        self.measure(node, width).1
    }

    fn text_range_bounds(&mut self, node: NodeId, size: Size, start: usize, end: usize) -> Option<Rect> {
        let paragraph = self.place(node, TextBox::new(Some(size.width), Some(size.height)))?;
        let mut rects = Vec::new();
        paragraph.range_rects(start, end, &mut rects);
        rects.into_iter().map(|r| Rect::new(r.x, r.y, r.width, r.height)).reduce(|a, b| {
            let x = a.x.min(b.x);
            let y = a.y.min(b.y);
            Rect::new(x, y, (a.x + a.width).max(b.x + b.width) - x, (a.y + a.height).max(b.y + b.height) - y)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{Content, Environment, Layout, LayoutTree, SizeValue, Style};
    use crate::text::paragraph::Wrapping;

    fn measurer() -> TextMeasurer {
        TextMeasurer::new(FontRegistry::bundled().unwrap())
    }

    #[test]
    fn paragraphs_are_rebuilt_only_when_their_input_changes() {
        let mut m = measurer();
        let style = TextStyle { size: 12.0, ..TextStyle::default() };
        assert!(m.set(1, &"Hello".into(), &style, ParagraphKind::Text));
        assert!(!m.set(1, &"Hello".into(), &style, ParagraphKind::Text));
        assert!(m.set(1, &"Hello!".into(), &style, ParagraphKind::Text));
        assert!(m.set(1, &"Hello!".into(), &TextStyle { size: 13.0, ..style }, ParagraphKind::Text));
        assert!(m.set(1, &"Hello!".into(), &TextStyle { size: 13.0, ..style }, ParagraphKind::LineInput));
        // A change TX14 makes ineffective does not rebuild an input.
        let input = TextStyle { size: 13.0, ..style };
        let two_lines = TextStyle { max_lines: Some(2), ..input };
        assert!(!m.set(1, &"Hello!".into(), &two_lines, ParagraphKind::LineInput));
        assert!(m.remove(1) && !m.remove(1));
        assert_eq!(m.max_content_width(1), 0.0);
        assert_eq!(m.first_baseline(1, 100.0), None);
    }

    #[test]
    fn measurements_are_consistent() {
        let mut m = measurer();
        let style = TextStyle { size: 14.0, ..TextStyle::default() };
        m.set(7, &"The quick brown fox jumps over the lazy dog".into(), &style, ParagraphKind::Text);
        let max = m.max_content_width(7);
        let one_line = m.height_for_width(7, max);
        assert!((one_line - 14.0 * 1.252).abs() < 1e-9);
        assert!(m.height_for_width(7, max / 3.0) > 2.0 * one_line);
        // Remembered heights answer again without a layout.
        assert_eq!(m.height_for_width(7, max / 3.0), m.height_for_width(7, max / 3.0));
        assert!(m.min_content_width(7) < max && m.min_content_width(7) > 0.0);
        assert_eq!(m.min_content_height(7, max), one_line);
        assert!((m.first_baseline(7, max).unwrap() - 14.0 * 0.966).abs() < 1e-9);
        // Inputs scroll: no content minimum on their scrolling axis.
        m.set(8, &"a long value in a line input".into(), &style, ParagraphKind::LineInput);
        assert_eq!(m.min_content_width(8), 0.0);
        assert!(m.min_content_height(8, 10.0) > 0.0);
        assert_eq!(m.height_for_width(8, 10.0), m.min_content_height(8, 10.0), "one line, never wrapped");
        m.set(9, &"a long value\nin a multiline input".into(), &style, ParagraphKind::MultilineInput);
        assert_eq!(m.min_content_height(9, 10.0), 0.0);
        // An empty input keeps its line; an empty text has none.
        m.set(10, &"".into(), &style, ParagraphKind::LineInput);
        assert!(m.height_for_width(10, 50.0) > 0.0);
        m.set(11, &"".into(), &style, ParagraphKind::Text);
        assert_eq!((m.max_content_width(11), m.height_for_width(11, 50.0)), (0.0, 0.0));
    }

    #[test]
    fn layout_sizes_text_nodes_through_the_measurer() {
        let mut m = measurer();
        let style = TextStyle { size: 16.0, wrapping: Wrapping::Words, ..TextStyle::default() };
        let text = "Pages Layers Properties";
        m.set(2, &text.into(), &style, ParagraphKind::Text);
        let mut tree = LayoutTree::new();
        let root = Style { width: SizeValue::px(100.0), height: SizeValue::Fit, ..Style::default() };
        tree.insert_root(1, root).unwrap();
        let label = Style { content: Content::Text, ..Style::default() };
        tree.insert_child(1, 2, label).unwrap();
        let mut layout = Layout::default();
        layout.compute(&tree, &Environment::default(), &mut m);
        let node = layout.node(2).unwrap();
        let content = node.content_box;
        let p = m.place(2, TextBox::new(Some(content.width), Some(content.height))).unwrap();
        assert!(p.line_count() >= 2, "{node:?}");
        assert_eq!(p.visible_line_count(), p.line_count());
        assert!((content.height - p.visible_height()).abs() < 1e-9);
        assert!(p.lines().all(|l| l.width <= content.width + 1e-9));
    }

    #[test]
    fn text_is_shaped_on_its_first_use() {
        let mut m = measurer();
        let style = TextStyle { size: 12.0, ..TextStyle::default() };
        let hello: Rc<str> = "Hello".into();
        for node in 1..=7 {
            m.set(node, &hello, &style, ParagraphKind::Text);
        }
        assert!((1..=7).all(|node| !m.is_shaped(node)), "set shapes nothing");
        m.max_content_width(1);
        m.min_content_width(2);
        m.height_for_width(3, 50.0);
        m.min_content_height(4, 50.0);
        m.first_baseline(5, 50.0);
        m.place(6, TextBox::new(Some(50.0), Some(20.0)));
        assert!((1..=6).all(|node| m.is_shaped(node)));
        assert!(!m.is_shaped(7));
        assert!(m.paragraph(7).is_some_and(|p| p.text() == "Hello"));
        assert!(m.is_shaped(7), "a paragraph asked for is shaped then");
        // The same input keeps the shaped paragraph; another one waits for
        // its next use.
        assert!(!m.set(1, &"Hello".into(), &style, ParagraphKind::Text));
        assert!(m.is_shaped(1));
        assert!(m.set(1, &"Hello!".into(), &style, ParagraphKind::Text));
        assert!(!m.is_shaped(1));
        assert!(!m.is_shaped(99) && m.paragraph(99).is_none());
    }

    #[test]
    fn a_text_shown_again_reuses_its_shaping() {
        let mut m = measurer();
        let style = TextStyle { size: 12.0, ..TextStyle::default() };
        let first: Rc<str> = "Properties".into();
        m.set(1, &first, &style, ParagraphKind::Text);
        let width = m.max_content_width(1);
        m.remove(1);
        // A remounted row: another node, the same text in another value.
        let again: Rc<str> = "Properties".into();
        m.set(2, &again, &style, ParagraphKind::Text);
        assert_eq!(m.max_content_width(2), width);
        assert_eq!(m.paragraph(2).unwrap().text().as_ptr(), first.as_ptr(), "the kept shaping");
        // Another size shapes the text again.
        m.set(3, &again, &TextStyle { size: 13.0, ..style }, ParagraphKind::Text);
        m.place(3, TextBox::default());
        assert_eq!(m.paragraph(3).unwrap().text().as_ptr(), again.as_ptr());
    }

    /// Texts, styles and kinds that take the paragraph's different paths.
    fn inputs() -> Vec<(&'static str, TextStyle, ParagraphKind)> {
        use crate::layout::Length;
        use crate::text::bundled::BundledFamily;
        use crate::text::paragraph::TextAlign;
        let texts = [
            "",
            "Hello",
            "The quick brown fox jumps over the lazy dog  ",
            "one\ntwo\n",
            "Merhaba dünya — 你好世界 👋🏽 مرحبا",
            "tab\tand\u{A0}no-break",
        ];
        let base = TextStyle { size: 13.0, ..TextStyle::default() };
        let styles = [
            base,
            TextStyle { family: BundledFamily::Mono, italic: true, weight: 700.0, ..base },
            TextStyle { line_height: Some(1.5), tracking: Length { px: -0.5, percent: 2.0 }, ..base },
            TextStyle { alignment: TextAlign::Justify, wrapping: Wrapping::Characters, ..base },
            TextStyle { overflow: Overflow::Ellipsis, max_lines: Some(1), ..base },
            TextStyle { overflow: Overflow::MiddleEllipsis, wrapping: Wrapping::Off, ..base },
            TextStyle { direction: crate::layout::Direction::Rtl, alignment: TextAlign::End, ..base },
        ];
        let kinds = [ParagraphKind::Text, ParagraphKind::LineInput, ParagraphKind::MultilineInput];
        let mut out = Vec::new();
        for text in texts {
            for style in styles {
                for kind in kinds {
                    out.push((text, style, kind));
                }
            }
        }
        out
    }

    #[test]
    fn a_paragraph_shaped_on_use_is_the_one_built_up_front() {
        let fonts = FontRegistry::bundled().unwrap();
        let mut m = measurer();
        let frames = [TextBox::new(Some(60.0), Some(30.0)), TextBox::new(Some(400.0), None)];
        for (index, (text, style, kind)) in inputs().into_iter().enumerate() {
            let node = index as NodeId;
            m.set(node, &text.into(), &style, kind);
            let mut expected = Paragraph::new(&fonts, text, &style, kind);
            // Measured at one width, then placed in its box.
            let height = m.height_for_width(node, 60.0);
            expected.layout(TextBox::new(Some(60.0), None));
            assert_eq!(height, expected.visible_height());
            for frame in frames {
                expected.layout(frame);
                let placed = m.place(node, frame).unwrap();
                assert_eq!(format!("{placed:?}"), format!("{expected:?}"), "{text:?} {style:?} {kind:?}");
            }
            // Asked for before any use: laid out in an unbounded box.
            m.set(node, &format!("{text}.").into(), &style, kind);
            let fresh = Paragraph::new(&fonts, &format!("{text}."), &style, kind);
            assert_eq!(format!("{:?}", m.paragraph(node).unwrap()), format!("{fresh:?}"));
        }
    }
}
