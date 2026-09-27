//! [`TextMeasurer`]: the text of every layout node with text content, as
//! paragraphs, behind [`crate::layout::Measure`].
//!
//! The runtime sets each text node's displayed text, style and kind before
//! layout; a paragraph is shaped again only when one of them changed, and
//! the heights asked at a width are remembered until then. After layout the
//! runtime places each paragraph in its content box with
//! [`TextMeasurer::place`] and paints and queries it from there.

use std::collections::BTreeMap;

use crate::layout::{Measure, NodeId};

use super::paragraph::{Overflow, Paragraph, ParagraphKind, TextBox, TextStyle};
use super::registry::FontRegistry;

/// How many widths each node remembers heights for: layout measures a node
/// at a few widths per frame (fit width, final width, minimum).
const REMEMBERED_WIDTHS: usize = 4;

#[derive(Debug, Clone)]
struct Entry {
    paragraph: Paragraph,
    /// (width bits, fit height, first baseline) of recent measurements.
    heights: Vec<(u64, f64, Option<f64>)>,
}

#[derive(Debug, Clone)]
pub struct TextMeasurer {
    fonts: FontRegistry,
    nodes: BTreeMap<NodeId, Entry>,
}

impl TextMeasurer {
    pub fn new(fonts: FontRegistry) -> TextMeasurer {
        TextMeasurer { fonts, nodes: BTreeMap::new() }
    }

    /// The faces paragraphs shape with; `&FontRegistry` is the paint
    /// `GlyphSource`.
    pub fn fonts(&self) -> &FontRegistry {
        &self.fonts
    }

    /// Sets what node `node` displays: `content.text.value`, or a text
    /// input's display text (its value with any preedit, or its placeholder
    /// when empty). Returns whether the paragraph was built again.
    pub fn set(&mut self, node: NodeId, text: &str, style: &TextStyle, kind: ParagraphKind) -> bool {
        if self.nodes.get(&node).is_some_and(|e| e.paragraph.matches(text, style, kind)) {
            return false;
        }
        let paragraph = Paragraph::new(&self.fonts, text, style, kind);
        self.nodes.insert(node, Entry { paragraph, heights: Vec::new() });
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

    pub fn paragraph(&self, node: NodeId) -> Option<&Paragraph> {
        self.nodes.get(&node).map(|e| &e.paragraph)
    }

    /// Lays a node's paragraph out in its final content box (for a text
    /// input, the box it scrolls in) and returns it for paint and queries.
    pub fn place(&mut self, node: NodeId, frame: TextBox) -> Option<&Paragraph> {
        let entry = self.nodes.get_mut(&node)?;
        entry.paragraph.layout(frame);
        Some(&entry.paragraph)
    }

    /// The fit height and first baseline at `width`.
    fn measure(&mut self, node: NodeId, width: f64) -> (f64, Option<f64>) {
        let Some(entry) = self.nodes.get_mut(&node) else { return (0.0, None) };
        let key = width.to_bits();
        if let Some(&(_, height, baseline)) = entry.heights.iter().find(|(k, _, _)| *k == key) {
            return (height, baseline);
        }
        entry.paragraph.layout(TextBox::new(Some(width), None));
        let height = entry.paragraph.visible_height();
        let baseline = entry.paragraph.first_baseline();
        if entry.heights.len() >= REMEMBERED_WIDTHS {
            entry.heights.remove(0);
        }
        entry.heights.push((key, height, baseline));
        (height, baseline)
    }
}

impl Measure for TextMeasurer {
    fn max_content_width(&mut self, node: NodeId) -> f64 {
        self.paragraph(node).map_or(0.0, Paragraph::max_content_width)
    }

    fn height_for_width(&mut self, node: NodeId, width: f64) -> f64 {
        self.measure(node, width).0
    }

    /// A `line` input scrolls its text horizontally, so its content minimum
    /// on that axis is 0 (L6, I9).
    fn min_content_width(&mut self, node: NodeId) -> f64 {
        match self.paragraph(node) {
            Some(p) if p.kind() != ParagraphKind::LineInput => p.min_content_width(),
            _ => 0.0,
        }
    }

    /// 0 for a `multiline` input, which scrolls vertically (L6, I9), and
    /// when `overflow` is not `visible`.
    fn min_content_height(&mut self, node: NodeId, width: f64) -> f64 {
        match self.paragraph(node) {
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
        assert!(m.set(1, "Hello", &style, ParagraphKind::Text));
        assert!(!m.set(1, "Hello", &style, ParagraphKind::Text));
        assert!(m.set(1, "Hello!", &style, ParagraphKind::Text));
        assert!(m.set(1, "Hello!", &TextStyle { size: 13.0, ..style }, ParagraphKind::Text));
        assert!(m.set(1, "Hello!", &TextStyle { size: 13.0, ..style }, ParagraphKind::LineInput));
        // A change TX14 makes ineffective does not rebuild an input.
        let input = TextStyle { size: 13.0, ..style };
        assert!(!m.set(1, "Hello!", &TextStyle { max_lines: Some(2), ..input }, ParagraphKind::LineInput));
        assert!(m.remove(1) && !m.remove(1));
        assert_eq!(m.max_content_width(1), 0.0);
        assert_eq!(m.first_baseline(1, 100.0), None);
    }

    #[test]
    fn measurements_are_consistent() {
        let mut m = measurer();
        let style = TextStyle { size: 14.0, ..TextStyle::default() };
        m.set(7, "The quick brown fox jumps over the lazy dog", &style, ParagraphKind::Text);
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
        m.set(8, "a long value in a line input", &style, ParagraphKind::LineInput);
        assert_eq!(m.min_content_width(8), 0.0);
        assert!(m.min_content_height(8, 10.0) > 0.0);
        assert_eq!(m.height_for_width(8, 10.0), m.min_content_height(8, 10.0), "one line, never wrapped");
        m.set(9, "a long value\nin a multiline input", &style, ParagraphKind::MultilineInput);
        assert_eq!(m.min_content_height(9, 10.0), 0.0);
        // An empty input keeps its line; an empty text has none.
        m.set(10, "", &style, ParagraphKind::LineInput);
        assert!(m.height_for_width(10, 50.0) > 0.0);
        m.set(11, "", &style, ParagraphKind::Text);
        assert_eq!((m.max_content_width(11), m.height_for_width(11, 50.0)), (0.0, 0.0));
    }

    #[test]
    fn layout_sizes_text_nodes_through_the_measurer() {
        let mut m = measurer();
        let style = TextStyle { size: 16.0, wrapping: Wrapping::Words, ..TextStyle::default() };
        let text = "Pages Layers Properties";
        m.set(2, text, &style, ParagraphKind::Text);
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
}
