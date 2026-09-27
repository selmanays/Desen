//! Layout time for a 5000-node tree. Run in release mode:
//! `cargo test --release -p desen-core layout_5000 -- --ignored --nocapture`.

use super::*;
use std::time::Instant;

/// A measurer with no lookups, so the timing is layout's own.
struct CheapText;

/// Counts the measurer calls of one layout.
struct Counting(usize);

impl Measure for Counting {
    fn max_content_width(&mut self, node: NodeId) -> f64 {
        self.0 += 1;
        CheapText.max_content_width(node)
    }
    fn height_for_width(&mut self, node: NodeId, width: f64) -> f64 {
        self.0 += 1;
        CheapText.height_for_width(node, width)
    }
    fn min_content_width(&mut self, node: NodeId) -> f64 {
        self.0 += 1;
        CheapText.min_content_width(node)
    }
    fn min_content_height(&mut self, node: NodeId, width: f64) -> f64 {
        self.0 += 1;
        CheapText.min_content_height(node, width)
    }
    fn first_baseline(&mut self, node: NodeId, width: f64) -> Option<f64> {
        self.0 += 1;
        CheapText.first_baseline(node, width)
    }
}

impl CheapText {
    fn width(node: NodeId) -> f64 {
        40.0 + (node % 7) as f64 * 10.0
    }
}

impl Measure for CheapText {
    fn max_content_width(&mut self, node: NodeId) -> f64 {
        CheapText::width(node)
    }
    fn height_for_width(&mut self, node: NodeId, width: f64) -> f64 {
        let lines =
            if width > 0.0 { (CheapText::width(node) / width).ceil().clamp(1.0, 100.0) } else { 100.0 };
        lines * 16.0
    }
    fn min_content_width(&mut self, node: NodeId) -> f64 {
        CheapText::width(node) / 2.0
    }
    fn min_content_height(&mut self, node: NodeId, width: f64) -> f64 {
        self.height_for_width(node, width)
    }
    fn first_baseline(&mut self, _node: NodeId, _width: f64) -> Option<f64> {
        Some(12.0)
    }
}

fn app(rows: usize, cards: usize, props: usize) -> LayoutTree {
    let mut tree = LayoutTree::new();
    let mut next = 0u32;
    let mut add = |tree: &mut LayoutTree, parent: Option<NodeId>, style: Style| {
        let id = next;
        next += 1;
        match parent {
            Some(p) => tree.insert_child(p, id, style).unwrap(),
            None => tree.insert_root(id, style).unwrap(),
        }
        id
    };
    let text = || Style { content: Content::Text, ..Style::DEFAULT };
    let root = add(
        &mut tree,
        None,
        Style { width: SizeValue::Fill, height: SizeValue::Fill, flow: Flow::Horizontal, ..Style::DEFAULT },
    );
    let sidebar = add(
        &mut tree,
        Some(root),
        Style {
            width: px(240.0),
            height: SizeValue::Fill,
            scroll: Some(Scroll::default()),
            ..Style::DEFAULT
        },
    );
    for _ in 0..rows {
        let row = add(
            &mut tree,
            Some(sidebar),
            Style { flow: Flow::Horizontal, gap: 8.0, padding: Padding::all(4.0), ..Style::DEFAULT },
        );
        add(&mut tree, Some(row), sized(px(16.0), px(16.0)));
        add(&mut tree, Some(row), Style { width: SizeValue::Fill, ..text() });
        add(&mut tree, Some(row), text());
    }
    let content = add(
        &mut tree,
        Some(root),
        Style {
            width: SizeValue::Fill,
            height: SizeValue::Fill,
            gap: 12.0,
            padding: Padding::all(16.0),
            scroll: Some(Scroll::default()),
            ..Style::DEFAULT
        },
    );
    for _ in 0..cards {
        let card =
            add(&mut tree, Some(content), Style { gap: 4.0, padding: Padding::all(8.0), ..Style::DEFAULT });
        add(&mut tree, Some(card), text());
        add(&mut tree, Some(card), text());
        let footer = add(
            &mut tree,
            Some(card),
            Style { flow: Flow::Horizontal, justification: Justification::End, gap: 4.0, ..Style::DEFAULT },
        );
        add(&mut tree, Some(footer), text());
        add(&mut tree, Some(footer), Style { padding: Padding::axes(4.0, 8.0), ..text() });
    }
    let inspector = add(
        &mut tree,
        Some(root),
        Style {
            width: px(320.0),
            height: SizeValue::Fill,
            padding: Padding::all(8.0),
            scroll: Some(Scroll::default()),
            ..Style::DEFAULT
        },
    );
    for _ in 0..props {
        let row = add(&mut tree, Some(inspector), Style { gap: 2.0, ..Style::DEFAULT });
        add(&mut tree, Some(row), text());
        add(&mut tree, Some(row), Style { padding: Padding::axes(4.0, 6.0), ..text() });
    }
    tree
}

#[test]
#[ignore = "timing; run in release mode"]
#[allow(clippy::print_stdout)]
fn layout_5000_nodes() {
    let tree = app(800, 250, 216);
    let nodes = tree.capacity();
    let env = Environment::default();
    let mut layout = Layout::new();
    let start = Instant::now();
    layout.compute(&tree, &env, &mut CheapText);
    let cold = start.elapsed();
    let runs = 200;
    let start = Instant::now();
    for _ in 0..runs {
        layout.compute(&tree, &env, &mut CheapText);
    }
    let warm = start.elapsed() / runs;
    println!("layout of {nodes} nodes: first {cold:?}, then {warm:?} per full layout");
}

#[test]
fn the_benchmark_tree_lays_out_with_linear_measuring() {
    let texts = |rows: usize, cards: usize, props: usize| 2 * rows + 4 * cards + 2 * props;
    let mut per_text = Vec::new();
    for scale in [1, 4] {
        let (rows, cards, props) = (40 * scale, 10 * scale, 10 * scale);
        let tree = app(rows, cards, props);
        let mut layout = Layout::new();
        let mut counting = Counting(0);
        layout.compute(&tree, &Environment::default(), &mut counting);
        assert_eq!(layout.node(0).unwrap().frame, Rect::new(0.0, 0.0, 1280.0, 800.0));
        per_text.push(counting.0 as f64 / texts(rows, cards, props) as f64);
    }
    // Measuring work per text node does not grow with the tree.
    assert!((per_text[0] - per_text[1]).abs() < 1e-9, "{per_text:?}");
    assert!(per_text[0] <= 4.0, "{per_text:?}");
}
