//! Layout scenarios, one or more per spec rule.

mod culling;
mod depth;
mod flows;
mod perf;
mod playground;
mod reference;
mod robustness;
mod scroll;
mod spaces;

use super::engine::Reference;
use super::*;
use std::collections::BTreeMap;

// Explicit test data; production layout has no environment before compute.
impl Default for Environment {
    fn default() -> Self {
        Environment { viewport: Size::new(1280.0, 800.0), density: 1.0, direction: Direction::Ltr }
    }
}

/// Every character is `CHAR` px wide, every line `LINE` px tall and the first
/// baseline sits at `BASELINE`. Lines break greedily between words.
pub const CHAR: f64 = 8.0;
pub const LINE: f64 = 20.0;
pub const BASELINE: f64 = 16.0;

/// SplitMix64, for reproducible random trees.
pub struct Rng(pub u64);

impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

#[derive(Default)]
pub struct FakeText {
    texts: BTreeMap<NodeId, String>,
    pub calls: usize,
}

impl FakeText {
    fn words(&self, node: NodeId) -> Vec<f64> {
        self.texts
            .get(&node)
            .map(|t| {
                t.split(' ').filter(|w| !w.is_empty()).map(|w| w.chars().count() as f64 * CHAR).collect()
            })
            .unwrap_or_default()
    }

    fn lines(&self, node: NodeId, width: f64) -> usize {
        let words = self.words(node);
        if words.is_empty() {
            return 0;
        }
        let mut lines = 1;
        let mut current = 0.0;
        for w in words {
            if current == 0.0 {
                current = w;
            } else if current + CHAR + w <= width + 1e-9 {
                current += CHAR + w;
            } else {
                lines += 1;
                current = w;
            }
        }
        lines
    }
}

impl Measure for FakeText {
    fn max_content_width(&mut self, node: NodeId) -> f64 {
        self.calls += 1;
        let words = self.words(node);
        if words.is_empty() { 0.0 } else { words.iter().sum::<f64>() + CHAR * (words.len() - 1) as f64 }
    }

    fn height_for_width(&mut self, node: NodeId, width: f64) -> f64 {
        self.calls += 1;
        self.lines(node, width) as f64 * LINE
    }

    fn min_content_width(&mut self, node: NodeId) -> f64 {
        self.words(node).into_iter().fold(0.0, f64::max)
    }

    fn min_content_height(&mut self, node: NodeId, width: f64) -> f64 {
        self.lines(node, width) as f64 * LINE
    }

    fn first_baseline(&mut self, node: NodeId, _width: f64) -> Option<f64> {
        (!self.words(node).is_empty()).then_some(BASELINE)
    }
}

/// A tree under construction with its text and a layout.
pub struct Scene {
    pub tree: LayoutTree,
    pub text: FakeText,
    pub layout: Layout,
    /// Lays the same tree out as the eager reference: `run` checks that
    /// both agree.
    reference: Layout,
    pub env: Environment,
    next: NodeId,
}

impl Scene {
    pub fn new(width: f64, height: f64) -> Self {
        Scene {
            tree: LayoutTree::new(),
            text: FakeText::default(),
            layout: Layout::new(),
            reference: Layout::reference(Reference::Eager),
            env: Environment { viewport: Size::new(width, height), ..Environment::default() },
            next: 0,
        }
    }

    pub fn root(&mut self, style: Style) -> NodeId {
        let id = self.next;
        self.next += 1;
        self.tree.insert_root(id, style).unwrap();
        id
    }

    pub fn add(&mut self, parent: NodeId, style: Style) -> NodeId {
        let id = self.next;
        self.next += 1;
        self.tree.insert_child(parent, id, style).unwrap();
        id
    }

    pub fn text(&mut self, parent: NodeId, style: Style, text: &str) -> NodeId {
        let id = self.add(parent, Style { content: Content::Text, ..style });
        self.text.texts.insert(id, text.to_string());
        id
    }

    /// Lays the tree out, and checks that the eager reference lays it out
    /// the same.
    #[track_caller]
    pub fn run(&mut self) -> LayoutReport {
        let report = self.layout.compute(&self.tree, &self.env, &mut self.text);
        let expected = self.reference.compute(&self.tree, &self.env, &mut self.text);
        assert_eq!(report, expected, "the eager reference reports otherwise");
        for id in 0..self.next {
            assert_eq!(
                self.layout.node(id),
                self.reference.node(id),
                "the eager reference lays {id} out otherwise"
            );
        }
        report
    }

    pub fn skip_anchoring(&mut self, id: NodeId) {
        self.layout.skip_anchoring(id);
        self.reference.skip_anchoring(id);
    }

    pub fn lay_out(&mut self, id: NodeId) {
        self.layout.lay_out(id);
        self.reference.lay_out(id);
    }

    pub fn reveal(&mut self, id: NodeId) {
        self.layout.reveal(id);
        self.reference.reveal(id);
    }

    pub fn style(&mut self, id: NodeId) -> &mut Style {
        self.tree.style_mut(id).unwrap()
    }

    /// The border box in the parent's child space.
    pub fn frame(&self, id: NodeId) -> Rect {
        self.layout.node(id).unwrap().frame
    }

    pub fn viewport(&self, id: NodeId) -> Rect {
        self.layout.bounds(&self.tree, id, SpaceRef::Space(Space::Viewport)).unwrap()
    }
}

pub fn px(v: f64) -> SizeValue {
    SizeValue::px(v)
}

pub fn pct(v: f64) -> SizeValue {
    SizeValue::percent(v)
}

pub fn rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect::new(x, y, w, h)
}

pub fn sized(w: SizeValue, h: SizeValue) -> Style {
    Style { width: w, height: h, ..Style::DEFAULT }
}

#[track_caller]
pub fn assert_rect(actual: Rect, expected: Rect) {
    let close = |a: f64, b: f64| (a - b).abs() < 1e-6;
    assert!(
        close(actual.x, expected.x)
            && close(actual.y, expected.y)
            && close(actual.width, expected.width)
            && close(actual.height, expected.height),
        "expected {expected:?}, got {actual:?}"
    );
}

#[track_caller]
pub fn assert_close(actual: f64, expected: f64) {
    assert!((actual - expected).abs() < 1e-6, "expected {expected}, got {actual}");
}
