//! The solver lays random trees out as its straightforward references do
//! (`Reference`): measuring every in-flow child whole as soon as its flow
//! starts, and solving every input again instead of memoizing it. Every
//! scene of the other tests is checked against the eager reference too
//! (`Scene::run`).

use super::*;

/// Text whose first baseline moves with the width it is laid out at, so a
/// baseline depends on the size it is asked for.
struct Shifting(FakeText);

impl Measure for Shifting {
    fn max_content_width(&mut self, node: NodeId) -> f64 {
        self.0.max_content_width(node)
    }
    fn height_for_width(&mut self, node: NodeId, width: f64) -> f64 {
        self.0.height_for_width(node, width)
    }
    fn min_content_width(&mut self, node: NodeId) -> f64 {
        self.0.min_content_width(node)
    }
    fn min_content_height(&mut self, node: NodeId, width: f64) -> f64 {
        self.0.min_content_height(node, width)
    }
    fn first_baseline(&mut self, node: NodeId, width: f64) -> Option<f64> {
        let lines = self.0.lines(node, width) as f64;
        self.0.first_baseline(node, width).map(|b| b + 3.0 * lines + width / 7.0)
    }
}

const WORDS: [&str; 6] = ["a", "bb", "ccc dd", "eeee f gg", "hhhhhh iii", ""];

fn number(rng: &mut Rng) -> f64 {
    match rng.below(6) {
        0 => 0.0,
        1 => rng.below(8) as f64,
        _ => rng.below(300) as f64,
    }
}

fn length(rng: &mut Rng) -> Length {
    match rng.below(5) {
        0 => Length::percent(rng.below(120) as f64),
        1 => Length { px: -(rng.below(40) as f64), percent: rng.below(110) as f64 },
        _ => Length::px(number(rng)),
    }
}

fn size(rng: &mut Rng) -> SizeValue {
    match rng.below(5) {
        0 => SizeValue::Fill,
        1 | 2 => SizeValue::Fit,
        _ => SizeValue::Length(length(rng)),
    }
}

fn maybe_length(rng: &mut Rng) -> Option<Length> {
    (rng.below(5) == 0).then(|| length(rng))
}

fn tracks(rng: &mut Rng, most: u64) -> Vec<Track> {
    (0..rng.below(most + 1))
        .map(|_| match rng.below(3) {
            0 => Track::Fr(1.0 + rng.below(2) as f64),
            1 => Track::Fit,
            _ => Track::Length(length(rng)),
        })
        .collect()
}

/// Any style, with every flow, size, alignment and position; scrollers
/// virtualize only when `virtualization` is set.
fn style(rng: &mut Rng, virtualization: bool) -> Style {
    let lines = [LineAlignment::Start, LineAlignment::Center, LineAlignment::End];
    let flow = match rng.below(9) {
        0 | 1 => Flow::Horizontal,
        2 | 3 => Flow::Vertical,
        4 => Flow::Overlay,
        5 => Flow::Free,
        6 | 7 => Flow::Wrap {
            line_gap: (rng.below(2) == 0).then(|| number(rng)),
            line_alignment: lines[rng.below(3) as usize],
        },
        _ => Flow::Grid {
            columns: tracks(rng, 3),
            rows: tracks(rng, 2),
            row_gap: (rng.below(2) == 0).then(|| number(rng)),
        },
    };
    let position = match rng.below(12) {
        0 => PositionMode::Absolute,
        1 => PositionMode::Fixed,
        2 => PositionMode::Sticky,
        _ => PositionMode::Relative,
    };
    let aligns = [Align::TopStart, Align::Center, Align::BottomRight, Align::End, Align::Left];
    let alignments = [
        Alignment::Start,
        Alignment::Center,
        Alignment::End,
        Alignment::Stretch,
        Alignment::Baseline,
        Alignment::Baseline,
    ];
    let scroll = (rng.below(8) == 0).then(|| Scroll {
        axis: [ScrollAxis::Vertical, ScrollAxis::Horizontal, ScrollAxis::Both][rng.below(3) as usize],
        offset: (rng.below(2) == 0).then(|| Point::new(number(rng), number(rng))),
        zoom: [1.0, 2.0, 0.5][rng.below(3) as usize],
        zoom_max: 4.0,
        zoom_min: 0.25,
        virtualization: virtualization && rng.below(2) == 0,
        ..Scroll::default()
    });
    Style {
        visible: rng.below(12) != 0,
        exiting: rng.below(20) == 0,
        position,
        x: if rng.below(4) == 0 { length(rng) } else { Length::ZERO },
        y: if rng.below(4) == 0 { length(rng) } else { Length::ZERO },
        alignment: (rng.below(5) == 0).then(|| aligns[rng.below(5) as usize]),
        sticky_edges: EdgeSet::of(
            &[[Edge::Top, Edge::Bottom, Edge::Start, Edge::End][rng.below(4) as usize]],
        ),
        sticky_offset: number(rng) / 10.0,
        width: size(rng),
        height: size(rng),
        min_width: maybe_length(rng),
        min_height: maybe_length(rng),
        max_width: maybe_length(rng),
        max_height: maybe_length(rng),
        aspect_ratio: (rng.below(8) == 0).then(|| 0.5 + rng.below(4) as f64 / 2.0),
        flow,
        direction: (rng.below(5) == 0).then(|| [Direction::Ltr, Direction::Rtl][rng.below(2) as usize]),
        padding: Padding {
            top: number(rng) / 10.0,
            end: number(rng) / 10.0,
            bottom: number(rng) / 10.0,
            start: number(rng) / 10.0,
        },
        gap: number(rng) / 20.0 - if rng.below(8) == 0 { 10.0 } else { 0.0 },
        align_children: alignments[rng.below(6) as usize],
        justification: [Justification::Start, Justification::Center, Justification::End]
            [rng.below(3) as usize],
        distribution: [
            Distribution::Packed,
            Distribution::SpaceBetween,
            Distribution::SpaceAround,
            Distribution::SpaceEvenly,
        ][rng.below(4) as usize],
        grow: [0.0, 0.0, 1.0, 2.0][rng.below(4) as usize],
        shrink: [1.0, 1.0, 0.0, 2.0][rng.below(4) as usize],
        basis: maybe_length(rng),
        span_columns: rng.below(3) as u32,
        span_rows: rng.below(3) as u32,
        order: if rng.below(6) == 0 { rng.below(3) as f64 - 1.0 } else { 0.0 },
        clipping: rng.below(6) == 0,
        scroll,
        text_input: rng.below(15) == 0,
        content: match rng.below(6) {
            0 | 1 => Content::Text,
            2 => Content::Natural { width: number(rng), height: number(rng) },
            3 => Content::Fixed { width: number(rng), height: number(rng) },
            _ => Content::None,
        },
        each_group: (rng.below(3) == 0).then(|| rng.below(2) as u32),
        ..Style::DEFAULT
    }
}

#[track_caller]
fn assert_same(fast: &Layout, slow: &Layout, count: u32, what: &str) {
    for id in 0..count {
        assert_eq!(fast.node(id), slow.node(id), "{what}: node {id}");
    }
}

/// Lays a random tree of 2 to `most + 1` things out three times with the
/// solver and with `reference`, then asks for an intrinsic size, replaces a
/// thing and lays it out again, and checks that both agree throughout.
fn agree(seed: u64, reference: Reference, most: u64, virtualization: bool) {
    let mut rng = Rng(seed);
    let mut tree = LayoutTree::new();
    let mut text = Shifting(FakeText::default());
    tree.insert_root(0, style(&mut rng, virtualization)).unwrap();
    let count = 2 + rng.below(most) as u32;
    for id in 1..count {
        // Parents near the end more often, for deeper trees.
        let parent = if rng.below(2) == 0 { id - 1 } else { rng.below(u64::from(id)) as u32 };
        let style = style(&mut rng, virtualization);
        if style.content == Content::Text {
            text.0.texts.insert(id, WORDS[rng.below(6) as usize].to_string());
        }
        tree.insert_child(parent, id, style).unwrap();
    }
    let env = Environment {
        viewport: Size::new(100.0 + rng.below(900) as f64, 100.0 + rng.below(700) as f64),
        density: 1.0,
        direction: [Direction::Ltr, Direction::Rtl][rng.below(2) as usize],
    };
    let mut fast = Layout::new();
    let mut slow = Layout::reference(reference);
    let what = |step: &str| format!("seed {seed}, {reference:?} reference, {step}");
    for round in 0..3 {
        let report = fast.compute(&tree, &env, &mut text);
        assert_eq!(report, slow.compute(&tree, &env, &mut text), "{}", what("report"));
        assert_same(&fast, &slow, count, &what(&format!("layout {round}")));
    }
    let id = rng.below(u64::from(count)) as u32;
    let intrinsic = fast.intrinsic_size(&tree, id, &mut text);
    assert_eq!(intrinsic, slow.intrinsic_size(&tree, id, &mut text), "{}", what("intrinsic size"));
    // A thing replaced by another with the same id, and one scroller's
    // offset applied as given.
    let replaced = 1 + rng.below(u64::from(count) - 1) as u32;
    let parent = tree.parent(replaced).unwrap_or(0);
    tree.remove(replaced).unwrap();
    if tree.contains(parent) {
        tree.insert_child(parent, replaced, style(&mut rng, virtualization)).unwrap();
    }
    let skipped = rng.below(u64::from(count)) as u32;
    fast.skip_anchoring(skipped);
    slow.skip_anchoring(skipped);
    let report = fast.compute(&tree, &env, &mut text);
    assert_eq!(report, slow.compute(&tree, &env, &mut text), "{}", what("report after the change"));
    assert_same(&fast, &slow, count, &what("layout after the change"));
}

#[test]
fn random_trees_lay_out_as_the_eager_reference() {
    for seed in 0..500 {
        agree(seed, Reference::Eager, if seed % 3 == 0 { 60 } else { 25 }, true);
    }
}

/// A virtual item's estimate moves as its group is measured (S7 step 2), so
/// solving its size again can give another one than the memoized size, which
/// keeps the estimate it was first measured with. These trees do not
/// virtualize; they are small, as the plain reference's work doubles with
/// every level.
#[test]
fn random_trees_lay_out_as_the_plain_reference() {
    for seed in 0..500 {
        agree(seed, Reference::Plain, 12, false);
    }
}
