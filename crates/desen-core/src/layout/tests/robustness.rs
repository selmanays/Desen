//! No input makes layout panic, overflow its stack or produce non-finite
//! geometry from finite inputs.

use super::*;

/// A measurer that answers garbage.
struct Hostile;

impl Measure for Hostile {
    fn max_content_width(&mut self, _node: NodeId) -> f64 {
        f64::INFINITY
    }
    fn height_for_width(&mut self, _node: NodeId, _width: f64) -> f64 {
        f64::NAN
    }
    fn min_content_width(&mut self, _node: NodeId) -> f64 {
        -5.0
    }
    fn min_content_height(&mut self, _node: NodeId, _width: f64) -> f64 {
        f64::NEG_INFINITY
    }
    fn first_baseline(&mut self, _node: NodeId, _width: f64) -> Option<f64> {
        Some(f64::NAN)
    }
}

/// SplitMix64, for reproducible random trees.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }

    fn number(&mut self) -> f64 {
        match self.below(12) {
            0 => f64::NAN,
            1 => f64::INFINITY,
            2 => -50.0,
            3 => 0.0,
            4 => 1e12,
            _ => self.below(400) as f64,
        }
    }

    fn length(&mut self) -> Length {
        if self.below(3) == 0 { Length::percent(self.number()) } else { Length::px(self.number()) }
    }

    fn size(&mut self) -> SizeValue {
        match self.below(4) {
            0 => SizeValue::Fill,
            1 => SizeValue::Fit,
            _ => SizeValue::Length(self.length()),
        }
    }

    fn maybe_length(&mut self) -> Option<Length> {
        (self.below(4) == 0).then(|| self.length())
    }
}

fn random_style(rng: &mut Rng) -> Style {
    let flow = match rng.below(6) {
        0 => Flow::Horizontal,
        1 => Flow::Vertical,
        2 => Flow::Overlay,
        3 => Flow::Free,
        4 => Flow::Wrap { line_gap: Some(rng.number()), line_alignment: LineAlignment::Center },
        _ => Flow::Grid {
            columns: vec![Track::Fr(rng.number()), Track::Fit, Track::Length(rng.length())],
            rows: vec![Track::Fr(1.0)],
            row_gap: None,
        },
    };
    let position = match rng.below(8) {
        0 => PositionMode::Absolute,
        1 => PositionMode::Fixed,
        2 => PositionMode::Sticky,
        _ => PositionMode::Relative,
    };
    let aligns = [Align::TopStart, Align::Center, Align::BottomRight, Align::End];
    Style {
        visible: rng.below(10) != 0,
        position,
        x: rng.length(),
        y: rng.length(),
        alignment: (rng.below(3) == 0).then(|| aligns[rng.below(4) as usize]),
        width: rng.size(),
        height: rng.size(),
        min_width: rng.maybe_length(),
        max_height: rng.maybe_length(),
        aspect_ratio: (rng.below(5) == 0).then(|| rng.number()),
        flow,
        direction: (rng.below(4) == 0).then_some(Direction::Rtl),
        padding: Padding::all(rng.number()),
        gap: rng.number(),
        align_children: [Alignment::Start, Alignment::Stretch, Alignment::Baseline][rng.below(3) as usize],
        distribution: [Distribution::Packed, Distribution::SpaceEvenly][rng.below(2) as usize],
        grow: rng.number(),
        shrink: rng.number(),
        basis: rng.maybe_length(),
        span_columns: rng.below(5) as u32,
        span_rows: rng.below(3) as u32,
        order: rng.number(),
        scroll: (rng.below(6) == 0).then(|| Scroll {
            axis: ScrollAxis::Both,
            offset: Some(Point::new(rng.number(), rng.number())),
            zoom: rng.number(),
            virtualization: rng.below(2) == 0,
            ..Scroll::default()
        }),
        content: match rng.below(4) {
            0 => Content::Text,
            1 => Content::Natural { width: rng.number(), height: rng.number() },
            _ => Content::None,
        },
        each_group: (rng.below(3) == 0).then_some(1),
        ..Style::DEFAULT
    }
}

#[test]
fn random_trees_with_hostile_values_never_panic() {
    for seed in 0..60 {
        let mut rng = Rng(seed);
        let mut tree = LayoutTree::new();
        tree.insert_root(0, random_style(&mut rng)).unwrap();
        let count = 2 + rng.below(80) as u32;
        for id in 1..count {
            let parent = rng.below(id as u64) as u32;
            tree.insert_child(parent, id, random_style(&mut rng)).unwrap();
        }
        let env = Environment {
            viewport: Size::new(rng.number(), rng.number()),
            density: rng.number(),
            ..Environment::default()
        };
        let mut layout = Layout::new();
        let mut text = FakeText::default();
        layout.compute(&tree, &env, &mut text);
        layout.compute(&tree, &env, &mut Hostile);
        // Anchors (S13) removed or replaced by a new thing with the same id.
        let removed = 1 + rng.below(count as u64 - 1) as u32;
        let parent = tree.parent(removed).unwrap_or(0);
        tree.remove(removed).unwrap();
        if tree.contains(parent) {
            tree.insert_child(parent, removed, random_style(&mut rng)).unwrap();
        }
        layout.skip_anchoring(rng.below(count as u64) as u32);
        layout.compute(&tree, &env, &mut text);
        for id in 0..count {
            let _ = layout.bounds(&tree, id, SpaceRef::Space(Space::Screen));
            let _ = layout.convert_point(
                &tree,
                id,
                Point::new(1.0, 1.0),
                SpaceRef::Space(Space::World),
                SpaceRef::Thing(0),
            );
        }
        let _ = layout.intrinsic_size(&tree, count - 1, &mut Hostile);
    }
}

#[test]
fn garbage_measurements_become_zero_sizes() {
    let mut tree = LayoutTree::new();
    tree.insert_root(0, Style::DEFAULT).unwrap();
    tree.insert_child(0, 1, Style { content: Content::Text, ..Style::DEFAULT }).unwrap();
    tree.insert_child(0, 2, sized(px(f64::NAN), px(f64::INFINITY))).unwrap();
    let mut layout = Layout::new();
    layout.compute(&tree, &Environment::default(), &mut Hostile);
    for id in 0..3 {
        let frame = layout.node(id).unwrap().frame;
        assert!(
            frame.x.is_finite() && frame.y.is_finite() && frame.width.is_finite() && frame.height.is_finite()
        );
    }
    assert_eq!(layout.node(1).unwrap().frame.size(), Size::ZERO);
}

#[test]
fn a_tree_at_the_depth_limit_lays_out_on_a_small_stack() {
    let handle = std::thread::Builder::new()
        .stack_size(1 << 20)
        .spawn(|| {
            let mut tree = LayoutTree::new();
            tree.insert_root(0, Style::DEFAULT).unwrap();
            for id in 1..=MAX_DEPTH {
                let style = Style { padding: Padding::all(1.0), content: Content::Text, ..Style::DEFAULT };
                tree.insert_child(id - 1, id, style).unwrap();
            }
            let mut layout = Layout::new();
            layout.compute(&tree, &Environment::default(), &mut FakeText::default());
            let intrinsic = layout.intrinsic_size(&tree, 0, &mut FakeText::default());
            (layout.node(0).unwrap().frame, layout.node(MAX_DEPTH).unwrap().seen, intrinsic)
        })
        .unwrap();
    let (root, deepest_seen, intrinsic) = handle.join().unwrap();
    assert_close(root.height, 2.0 * MAX_DEPTH as f64);
    assert_close(intrinsic.height, 2.0 * MAX_DEPTH as f64);
    assert!(deepest_seen);
}

#[test]
fn a_grid_stops_placing_at_its_cell_limit() {
    let mut tree = LayoutTree::new();
    let columns = vec![Track::Fr(1.0); 5000];
    tree.insert_root(
        0,
        Style { flow: Flow::Grid { columns, rows: vec![], row_gap: None }, ..Style::DEFAULT },
    )
    .unwrap();
    for id in 1..=6 {
        let style = Style { span_columns: u32::MAX, span_rows: u32::MAX, ..sized(px(1.0), px(1.0)) };
        tree.insert_child(0, id, style).unwrap();
    }
    let mut layout = Layout::new();
    layout.compute(&tree, &Environment::default(), &mut NoText);
    // Spans clamp to 1000 × 1000 cells, so four children fit in 4 × 2^20.
    assert!(layout.node(4).unwrap().seen);
    assert!(!layout.node(5).unwrap().seen);
}

#[test]
fn sparse_ids_are_fine() {
    let mut tree = LayoutTree::new();
    tree.insert_root(5000, Style::DEFAULT).unwrap();
    tree.insert_child(5000, 7, sized(px(3.0), px(4.0))).unwrap();
    let mut layout = Layout::new();
    layout.compute(&tree, &Environment::default(), &mut NoText);
    assert_eq!(layout.node(5000).unwrap().frame, Rect::new(0.0, 0.0, 3.0, 4.0));
    assert!(layout.node(6).is_some_and(|n| !n.seen));
}
