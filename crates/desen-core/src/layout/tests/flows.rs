use super::*;

fn fill_root(scene: &mut Scene, flow: Flow) -> NodeId {
    scene.root(Style { width: SizeValue::Fill, height: SizeValue::Fill, flow, ..Style::DEFAULT })
}

// --- L13 roots ---------------------------------------------------------------

#[test]
fn a_fit_root_takes_its_fit_size_and_a_fill_root_the_viewport() {
    let mut scene = Scene::new(800.0, 600.0);
    let fit = scene.root(Style::DEFAULT);
    scene.add(fit, sized(px(100.0), px(50.0)));
    let fill = scene.root(sized(SizeValue::Fill, SizeValue::Fill));
    let half = scene.root(sized(pct(50.0), px(10.0)));
    scene.run();
    assert_rect(scene.frame(fit), rect(0.0, 0.0, 100.0, 50.0));
    assert_rect(scene.frame(fill), rect(0.0, 0.0, 800.0, 600.0));
    assert_rect(scene.frame(half), rect(0.0, 0.0, 400.0, 10.0));
}

#[test]
fn an_rtl_root_sits_at_the_viewport_start_edge() {
    let mut scene = Scene::new(800.0, 600.0);
    scene.env.direction = Direction::Rtl;
    let root = scene.root(sized(px(100.0), px(10.0)));
    scene.run();
    assert_rect(scene.frame(root), rect(700.0, 0.0, 100.0, 10.0));
}

// --- L1, L5 vertical ------------------------------------------------------------

#[test]
fn vertical_flow_stacks_with_gap_and_padding_and_stretches_fit_widths() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style {
        width: SizeValue::Fill,
        height: SizeValue::Fill,
        gap: 10.0,
        padding: Padding::all(8.0),
        ..Style::DEFAULT
    });
    let a = scene.add(root, sized(px(100.0), px(30.0)));
    let b = scene.text(root, Style::DEFAULT, "hello");
    scene.run();
    assert_rect(scene.frame(a), rect(8.0, 8.0, 100.0, 30.0));
    assert_rect(scene.frame(b), rect(8.0, 48.0, 784.0, 20.0));
    assert_rect(scene.layout.node(root).unwrap().content_box, rect(8.0, 8.0, 784.0, 584.0));
}

#[test]
fn cross_alignment_and_self_alignment_in_a_vertical_flow() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style {
        width: SizeValue::Fill,
        height: SizeValue::Fill,
        align_children: Alignment::Center,
        ..Style::DEFAULT
    });
    let centered = scene.add(root, sized(px(100.0), px(30.0)));
    let end = scene.add(root, Style { alignment: Some(Align::End), ..sized(px(100.0), px(30.0)) });
    let text = scene.text(root, Style::DEFAULT, "hello");
    scene.run();
    assert_rect(scene.frame(centered), rect(350.0, 0.0, 100.0, 30.0));
    assert_rect(scene.frame(end), rect(700.0, 30.0, 100.0, 30.0));
    // Not stretched: centered at its fit width.
    assert_rect(scene.frame(text), rect(380.0, 60.0, 40.0, 20.0));
}

// --- L5 horizontal: grow, shrink, distribution --------------------------------

#[test]
fn fill_children_share_free_space_by_grow_weight() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = fill_root(&mut scene, Flow::Horizontal);
    let a = scene.add(root, sized(px(200.0), SizeValue::Fit));
    let b = scene.add(root, sized(SizeValue::Fill, SizeValue::Fit));
    let c = scene.add(root, Style { grow: 3.0, ..sized(SizeValue::Fill, SizeValue::Fit) });
    scene.run();
    assert_rect(scene.frame(a), rect(0.0, 0.0, 200.0, 600.0));
    assert_rect(scene.frame(b), rect(200.0, 0.0, 150.0, 600.0));
    assert_rect(scene.frame(c), rect(350.0, 0.0, 450.0, 600.0));
}

#[test]
fn a_grower_freezes_at_its_max_and_the_rest_is_shared_again() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = fill_root(&mut scene, Flow::Horizontal);
    let a = scene.add(root, Style { max_width: Some(Length::px(100.0)), ..sized(SizeValue::Fill, px(10.0)) });
    let b = scene.add(root, sized(SizeValue::Fill, px(10.0)));
    scene.run();
    assert_rect(scene.frame(a), rect(0.0, 0.0, 100.0, 10.0));
    assert_rect(scene.frame(b), rect(100.0, 0.0, 700.0, 10.0));
}

#[test]
fn min_wins_over_the_size_and_over_max() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style::DEFAULT);
    let a = scene.add(root, Style { min_height: Some(Length::px(44.0)), ..sized(px(10.0), px(28.0)) });
    let b = scene.add(
        root,
        Style {
            min_width: Some(Length::px(20.0)),
            max_width: Some(Length::px(10.0)),
            ..sized(px(50.0), px(1.0))
        },
    );
    let c = scene.add(root, Style { max_width: Some(Length::percent(50.0)), ..sized(px(900.0), px(1.0)) });
    scene.run();
    assert_close(scene.frame(a).height, 44.0);
    assert_close(scene.frame(b).width, 20.0);
    // The root is fit, so a % max has no reference while measuring and the
    // root takes 900; the child is then clamped against the 900 px box.
    assert_close(scene.frame(root).width, 900.0);
    assert_close(scene.frame(c).width, 450.0);
}

#[test]
fn justification_and_distribution_place_packed_children() {
    let cases = [
        (Justification::Center, Distribution::Packed, [250.0, 350.0, 450.0]),
        (Justification::End, Distribution::Packed, [500.0, 600.0, 700.0]),
        (Justification::Start, Distribution::SpaceBetween, [0.0, 350.0, 700.0]),
        (Justification::Start, Distribution::SpaceAround, [250.0 / 3.0, 350.0, 700.0 - 250.0 / 3.0]),
        (Justification::End, Distribution::SpaceEvenly, [125.0, 350.0, 575.0]),
    ];
    for (justification, distribution, xs) in cases {
        let mut scene = Scene::new(800.0, 600.0);
        let root = scene.root(Style {
            width: SizeValue::Fill,
            flow: Flow::Horizontal,
            justification,
            distribution,
            ..Style::DEFAULT
        });
        let kids: Vec<NodeId> = (0..3).map(|_| scene.add(root, sized(px(100.0), px(10.0)))).collect();
        scene.run();
        for (kid, x) in kids.iter().zip(xs) {
            assert_close(scene.frame(*kid).x, x);
        }
    }
}

#[test]
fn a_grower_that_takes_space_packs_from_the_start() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style {
        width: SizeValue::Fill,
        flow: Flow::Horizontal,
        justification: Justification::End,
        ..Style::DEFAULT
    });
    let a = scene.add(root, sized(px(100.0), px(10.0)));
    let b = scene.add(root, Style { grow: 1.0, ..sized(px(100.0), px(10.0)) });
    scene.run();
    assert_close(scene.frame(a).x, 0.0);
    assert_rect(scene.frame(b), rect(100.0, 0.0, 700.0, 10.0));
}

#[test]
fn shrinking_is_proportional_to_basis_and_stops_at_the_automatic_minimum() {
    let mut scene = Scene::new(800.0, 600.0);
    let row = scene.root(Style { width: px(100.0), flow: Flow::Horizontal, ..Style::DEFAULT });
    let a = scene.text(row, Style::DEFAULT, "aaaa bbbb");
    let b = scene.text(row, Style::DEFAULT, "aaaa bbbb");
    scene.run();
    assert_rect(scene.frame(a), rect(0.0, 0.0, 50.0, 40.0));
    assert_rect(scene.frame(b), rect(50.0, 0.0, 50.0, 40.0));
    assert_close(scene.frame(row).height, 40.0);

    // At 40 px both stop at their widest word (32) and overflow.
    scene.style(row).width = px(40.0);
    scene.run();
    assert_close(scene.frame(a).width, 32.0);
    assert_close(scene.frame(b).x, 32.0);

    // A clipping child has an automatic minimum of 0 (L6).
    scene.style(a).clipping = true;
    scene.run();
    assert_close(scene.frame(a).width, 8.0);
    assert_close(scene.frame(b).width, 32.0);
}

#[test]
fn px_children_do_not_shrink() {
    let mut scene = Scene::new(800.0, 600.0);
    let row = scene.root(Style { width: px(100.0), flow: Flow::Horizontal, ..Style::DEFAULT });
    let a = scene.add(row, sized(px(80.0), px(10.0)));
    let b = scene.text(row, Style::DEFAULT, "aaaaaa");
    scene.run();
    assert_close(scene.frame(a).width, 80.0);
    // The text shrinks only to its widest word.
    assert_close(scene.frame(b).width, 48.0);
}

/// L6: a text's automatic minimum in a column is its height at the width
/// the column gives it.
#[test]
fn a_column_shrinks_a_text_to_its_height_at_its_width() {
    let mut scene = Scene::new(800.0, 600.0);
    let column = scene.root(Style {
        width: px(80.0),
        height: px(100.0),
        align_children: Alignment::Start,
        ..Style::DEFAULT
    });
    let basis = Style { basis: Some(Length::px(100.0)), ..Style::DEFAULT };
    let text = scene.text(column, basis, "aaaa bbbb cccc");
    let fixed = scene.add(column, sized(px(10.0), px(80.0)));
    scene.run();
    // At 80 px the text breaks into two lines, so it shrinks from its basis
    // only to 40, not to the 20 that would fit.
    assert_rect(scene.frame(text), rect(0.0, 0.0, 80.0, 40.0));
    assert_close(scene.frame(fixed).y, 40.0);
}

// --- L2 direction -----------------------------------------------------------------

#[test]
fn rtl_mirrors_the_main_axis_padding_and_start_alignment_but_not_coordinates() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style {
        width: SizeValue::Fill,
        flow: Flow::Horizontal,
        direction: Some(Direction::Rtl),
        padding: Padding { top: 0.0, end: 20.0, bottom: 0.0, start: 10.0 },
        ..Style::DEFAULT
    });
    let a = scene.add(root, sized(px(100.0), px(10.0)));
    let b = scene.add(root, Style { x: Length::px(5.0), ..sized(px(50.0), px(10.0)) });
    scene.run();
    // The start padding is on the right: the content box is x 20..790.
    assert_rect(scene.layout.node(root).unwrap().content_box, rect(20.0, 0.0, 770.0, 10.0));
    assert_rect(scene.frame(a), rect(690.0, 0.0, 100.0, 10.0));
    // `x` is physical: +5 moves right even in rtl.
    assert_rect(scene.frame(b), rect(645.0, 0.0, 50.0, 10.0));

    let mut scene = Scene::new(800.0, 600.0);
    scene.env.direction = Direction::Rtl;
    let root =
        scene.root(Style { width: SizeValue::Fill, align_children: Alignment::Start, ..Style::DEFAULT });
    let start = scene.add(root, sized(px(100.0), px(10.0)));
    let left = scene.add(root, Style { alignment: Some(Align::Left), ..sized(px(100.0), px(10.0)) });
    let ltr_child = scene.add(
        root,
        Style {
            direction: Some(Direction::Ltr),
            alignment: Some(Align::Start),
            ..sized(px(100.0), px(10.0))
        },
    );
    scene.run();
    assert_close(scene.frame(start).x, 700.0);
    assert_close(scene.frame(left).x, 0.0);
    // Self-alignment follows the child's own effective direction.
    assert_close(scene.frame(ltr_child).x, 0.0);
}

// --- L4 fit ---------------------------------------------------------------------

#[test]
fn fit_hugs_text_plus_padding_and_breaks_at_the_available_width() {
    let mut scene = Scene::new(800.0, 600.0);
    let root =
        scene.root(Style { width: SizeValue::Fill, align_children: Alignment::Start, ..Style::DEFAULT });
    let label = scene.text(root, Style { padding: Padding::axes(4.0, 6.0), ..Style::DEFAULT }, "hello world");
    let narrow =
        scene.add(root, Style { width: px(50.0), align_children: Alignment::Start, ..Style::DEFAULT });
    let wrapped = scene.text(narrow, Style::DEFAULT, "hello world");
    scene.run();
    assert_rect(scene.frame(label), rect(0.0, 0.0, 100.0, 28.0));
    assert_rect(scene.frame(wrapped), rect(0.0, 0.0, 50.0, 40.0));
    assert_close(scene.frame(narrow).height, 40.0);
}

#[test]
fn a_fit_container_hugs_its_children() {
    let mut scene = Scene::new(800.0, 600.0);
    let root =
        scene.root(Style { width: SizeValue::Fill, align_children: Alignment::Start, ..Style::DEFAULT });
    let group = scene.add(root, Style { gap: 5.0, padding: Padding::all(10.0), ..Style::DEFAULT });
    scene.add(group, sized(px(100.0), px(30.0)));
    scene.add(group, sized(px(60.0), px(20.0)));
    scene.run();
    assert_rect(scene.frame(group), rect(0.0, 0.0, 120.0, 75.0));
}

#[test]
fn a_fit_container_of_long_text_is_bounded_by_its_parent_and_wraps() {
    let mut scene = Scene::new(800.0, 600.0);
    let column = scene.root(Style { width: px(100.0), align_children: Alignment::Start, ..Style::DEFAULT });
    let card = scene.add(column, Style { padding: Padding::all(5.0), ..Style::DEFAULT });
    let body = scene.text(card, Style::DEFAULT, "aaaa bbbb cccc dddd");
    scene.run();
    // Measured unbounded, the card wants 162 px; its parent bounds it to 100
    // and the text then breaks at 90: "aaaa bbbb" / "cccc dddd".
    assert_rect(scene.frame(card), rect(0.0, 0.0, 100.0, 50.0));
    assert_rect(scene.frame(body), rect(5.0, 5.0, 90.0, 40.0));
}

// --- G11 aspect ratio -------------------------------------------------------------

#[test]
fn aspect_ratio_derives_the_fit_axis_then_clamps() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style { align_children: Alignment::Start, ..Style::DEFAULT });
    let a = scene.add(root, Style { aspect_ratio: Some(2.0), ..sized(px(200.0), SizeValue::Fit) });
    let b = scene.text(root, Style { aspect_ratio: Some(0.5), ..Style::DEFAULT }, "abcd");
    let c = scene.add(
        root,
        Style {
            aspect_ratio: Some(1.0),
            max_height: Some(Length::px(50.0)),
            ..sized(px(80.0), SizeValue::Fit)
        },
    );
    let ignored = scene.add(root, Style { aspect_ratio: Some(3.0), ..sized(px(30.0), px(30.0)) });
    let invalid = scene.add(root, Style { aspect_ratio: Some(-1.0), ..sized(px(30.0), SizeValue::Fit) });
    scene.run();
    assert_close(scene.frame(a).height, 100.0);
    assert_rect(scene.frame(b), rect(0.0, 100.0, 32.0, 64.0));
    assert_close(scene.frame(c).height, 50.0);
    assert_close(scene.frame(ignored).height, 30.0);
    assert_close(scene.frame(invalid).height, 0.0);
}

// --- L9 overlay --------------------------------------------------------------------

#[test]
fn overlay_places_children_at_the_same_place_with_alignment_and_offsets() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = fill_root(&mut scene, Flow::Overlay);
    let back = scene.add(root, sized(SizeValue::Fill, SizeValue::Fill));
    let toolbar = scene.add(
        root,
        Style { alignment: Some(Align::Bottom), y: Length::px(-16.0), ..sized(px(100.0), px(50.0)) },
    );
    let label = scene.text(root, Style::DEFAULT, "hello");
    scene.run();
    assert_rect(scene.frame(back), rect(0.0, 0.0, 800.0, 600.0));
    assert_rect(scene.frame(toolbar), rect(350.0, 534.0, 100.0, 50.0));
    // `stretch` gives a fit width the content box width.
    assert_rect(scene.frame(label), rect(0.0, 0.0, 800.0, 20.0));

    scene.style(root).justification = Justification::End;
    scene.style(root).align_children = Alignment::Center;
    scene.run();
    assert_rect(scene.frame(label), rect(380.0, 580.0, 40.0, 20.0));
}

#[test]
fn an_overlay_fits_its_largest_child() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style { flow: Flow::Overlay, padding: Padding::all(2.0), ..Style::DEFAULT });
    scene.add(root, sized(px(100.0), px(10.0)));
    scene.add(root, sized(px(40.0), px(70.0)));
    scene.run();
    assert_rect(scene.frame(root), rect(0.0, 0.0, 104.0, 74.0));
}

// --- L10 free ------------------------------------------------------------------------

#[test]
fn free_flow_places_by_x_y_and_fits_the_largest_far_edge() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = fill_root(&mut scene, Flow::Free);
    let a = scene.add(root, Style { x: Length::px(30.0), y: Length::px(40.0), ..sized(px(100.0), px(50.0)) });
    let b = scene.add(
        root,
        Style { alignment: Some(Align::Center), x: Length::px(10.0), ..sized(px(100.0), px(50.0)) },
    );
    let board = scene.add(root, Style { flow: Flow::Free, padding: Padding::all(1.0), ..Style::DEFAULT });
    scene.add(board, Style { x: Length::px(30.0), y: Length::px(5.0), ..sized(px(100.0), px(10.0)) });
    scene.add(board, Style { x: Length::px(-50.0), ..sized(px(20.0), px(10.0)) });
    scene.run();
    assert_rect(scene.frame(a), rect(30.0, 40.0, 100.0, 50.0));
    assert_rect(scene.frame(b), rect(360.0, 275.0, 100.0, 50.0));
    assert_rect(scene.frame(board), rect(0.0, 0.0, 132.0, 17.0));
}

// --- G1, G5 absolute and fixed -----------------------------------------------------

#[test]
fn absolute_children_use_the_parent_bounds_and_never_count_for_fit() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style { align_children: Alignment::Start, ..Style::DEFAULT });
    let panel = scene.add(root, Style { padding: Padding::all(20.0), ..sized(px(400.0), px(300.0)) });
    let corner = scene.add(
        panel,
        Style {
            position: PositionMode::Absolute,
            alignment: Some(Align::BottomRight),
            x: Length::px(-4.0),
            ..sized(px(100.0), px(100.0))
        },
    );
    let half =
        scene.add(panel, Style { position: PositionMode::Absolute, ..sized(pct(50.0), SizeValue::Fill) });
    let hugging = scene.add(root, Style { padding: Padding::all(3.0), ..Style::DEFAULT });
    scene.add(hugging, Style { position: PositionMode::Absolute, ..sized(px(500.0), px(500.0)) });
    scene.run();
    assert_rect(scene.frame(corner), rect(296.0, 200.0, 100.0, 100.0));
    assert_rect(scene.frame(half), rect(0.0, 0.0, 200.0, 300.0));
    assert_rect(scene.frame(hugging), rect(0.0, 300.0, 6.0, 6.0));
}

#[test]
fn fixed_things_are_placed_in_the_viewport_whatever_their_ancestors() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = fill_root(&mut scene, Flow::Vertical);
    let scroller = scene.add(
        root,
        Style {
            scroll: Some(Scroll { offset: Some(Point::new(0.0, 100.0)), ..Scroll::default() }),
            padding: Padding::all(30.0),
            ..sized(px(300.0), px(200.0))
        },
    );
    scene.add(scroller, sized(px(10.0), px(1000.0)));
    let fixed = scene.add(
        scroller,
        Style {
            position: PositionMode::Fixed,
            alignment: Some(Align::BottomEnd),
            ..sized(px(50.0), pct(10.0))
        },
    );
    scene.run();
    assert_rect(scene.frame(fixed), rect(750.0, 540.0, 50.0, 60.0));
    assert_rect(scene.viewport(fixed), rect(750.0, 540.0, 50.0, 60.0));
}

// --- E1 visibility -------------------------------------------------------------------

#[test]
fn an_invisible_thing_takes_no_space_and_keeps_its_last_readouts() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style { gap: 10.0, ..Style::DEFAULT });
    let a = scene.add(root, sized(px(10.0), px(30.0)));
    let b = scene.add(root, sized(px(10.0), px(30.0)));
    let c = scene.add(root, sized(px(10.0), px(30.0)));
    scene.run();
    assert_close(scene.frame(c).y, 80.0);
    scene.style(b).visible = false;
    scene.run();
    assert_close(scene.frame(a).y, 0.0);
    assert_close(scene.frame(c).y, 40.0);
    assert_close(scene.frame(root).height, 70.0);
    assert_rect(scene.frame(b), rect(0.0, 40.0, 10.0, 30.0));
    assert!(!scene.layout.laid_out_last(&scene.tree, b));
    assert!(scene.layout.laid_out_last(&scene.tree, c));

    // An exiting thing keeps its place (E1, L1).
    scene.style(b).exiting = true;
    scene.run();
    assert_close(scene.frame(c).y, 80.0);

    // Invisibility is inherited: a visible child of a hidden parent is out.
    scene.style(b).exiting = false;
    let inner = scene.add(b, sized(px(5.0), px(5.0)));
    scene.run();
    assert!(!scene.layout.laid_out_last(&scene.tree, inner));
    assert!(!scene.layout.node(inner).unwrap().seen);
}

// --- layout.child.order ------------------------------------------------------------

#[test]
fn order_changes_layout_order_stably() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style::DEFAULT);
    let a = scene.add(root, Style { order: 1.0, ..sized(px(10.0), px(10.0)) });
    let b = scene.add(root, sized(px(10.0), px(10.0)));
    let c = scene.add(root, Style { order: -1.0, ..sized(px(10.0), px(10.0)) });
    let d = scene.add(root, sized(px(10.0), px(10.0)));
    scene.run();
    let ys: Vec<f64> = [a, b, c, d].iter().map(|id| scene.frame(*id).y).collect();
    assert_eq!(ys, vec![30.0, 10.0, 0.0, 20.0]);
}

// --- L7 wrap -------------------------------------------------------------------------

#[test]
fn wrap_breaks_lines_and_stacks_them_with_the_line_gap() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style { align_children: Alignment::Start, ..Style::DEFAULT });
    let tags = scene.add(
        root,
        Style {
            width: px(100.0),
            gap: 5.0,
            flow: Flow::Wrap { line_gap: None, line_alignment: LineAlignment::Start },
            ..Style::DEFAULT
        },
    );
    let kids: Vec<NodeId> = (0..5).map(|_| scene.add(tags, sized(px(30.0), px(10.0)))).collect();
    scene.run();
    let positions: Vec<(f64, f64)> = kids.iter().map(|k| (scene.frame(*k).x, scene.frame(*k).y)).collect();
    assert_eq!(positions, vec![(0.0, 0.0), (35.0, 0.0), (70.0, 0.0), (0.0, 15.0), (35.0, 15.0)]);
    assert_close(scene.frame(tags).height, 25.0);

    // A fit-width wrap takes min(available width, one line).
    scene.style(tags).width = SizeValue::Fit;
    scene.style(root).width = px(120.0);
    scene.run();
    assert_close(scene.frame(tags).width, 120.0);
    assert_close(scene.frame(tags).height, 25.0);
}

// --- L8 grid -------------------------------------------------------------------------

#[test]
fn grid_sizes_tracks_and_places_spans_with_a_forward_cursor() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style { align_children: Alignment::Start, ..Style::DEFAULT });
    let grid = scene.add(
        root,
        Style {
            width: px(300.0),
            gap: 10.0,
            flow: Flow::Grid {
                columns: vec![Track::Length(Length::px(100.0)), Track::Fr(1.0), Track::Fr(2.0)],
                rows: vec![],
                row_gap: None,
            },
            ..Style::DEFAULT
        },
    );
    let a = scene.add(grid, sized(px(20.0), px(20.0)));
    let b = scene.add(grid, Style { span_columns: 2, ..sized(SizeValue::Fill, px(20.0)) });
    let c = scene.add(grid, sized(px(20.0), px(20.0)));
    let d = scene.add(grid, Style { span_columns: 3, ..sized(px(20.0), px(20.0)) });
    let e = scene.text(grid, Style::DEFAULT, "ab");
    scene.run();
    assert_rect(scene.frame(a), rect(0.0, 0.0, 20.0, 20.0));
    assert_rect(scene.frame(b), rect(110.0, 0.0, 190.0, 20.0));
    assert_rect(scene.frame(c), rect(0.0, 30.0, 20.0, 20.0));
    assert_rect(scene.frame(d), rect(0.0, 60.0, 20.0, 20.0));
    // A fit row gets its text height, and `stretch` gives the height.
    assert_rect(scene.frame(e), rect(0.0, 90.0, 16.0, 20.0));
    assert_close(scene.frame(grid).height, 110.0);
}

#[test]
fn grid_fit_columns_take_their_widest_single_column_child() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style { align_children: Alignment::Start, ..Style::DEFAULT });
    let grid = scene.add(
        root,
        Style {
            flow: Flow::Grid { columns: vec![Track::Fit, Track::Fr(1.0)], rows: vec![], row_gap: Some(4.0) },
            ..Style::DEFAULT
        },
    );
    scene.text(grid, Style::DEFAULT, "abc");
    let wide = scene.add(grid, sized(px(70.0), px(5.0)));
    let long = scene.text(grid, Style::DEFAULT, "abcdef");
    scene.run();
    // A fit-width grid treats fr tracks as fit.
    assert_rect(scene.frame(grid), rect(0.0, 0.0, 48.0 + 70.0, 20.0 + 4.0 + 20.0));
    assert_close(scene.frame(wide).x, 48.0);
    assert_close(scene.frame(long).y, 24.0);
}

// --- L12 baselines ------------------------------------------------------------------

#[test]
fn baseline_alignment_lines_up_first_baselines() {
    let mut scene = Scene::new(800.0, 600.0);
    let row =
        scene.root(Style { flow: Flow::Horizontal, align_children: Alignment::Baseline, ..Style::DEFAULT });
    let padded =
        scene.text(row, Style { padding: Padding { top: 10.0, ..Padding::all(0.0) }, ..Style::DEFAULT }, "a");
    let plain = scene.text(row, Style::DEFAULT, "b");
    let boxy = scene.add(row, sized(px(50.0), px(40.0)));
    let nested = scene.add(row, Style { padding: Padding::all(2.0), ..Style::DEFAULT });
    scene.text(nested, Style::DEFAULT, "c");
    scene.run();
    assert_close(scene.frame(padded).y, 14.0);
    assert_close(scene.frame(plain).y, 24.0);
    assert_close(scene.frame(boxy).y, 0.0);
    assert_close(scene.frame(nested).y, 22.0);
}

// --- L1 box model, L15 percentages, basis, content kinds ---------------------------

#[test]
fn an_over_padded_content_box_is_empty_at_the_start_padding_edge() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style::DEFAULT);
    let padding = Padding { start: 8.0, end: 6.0, ..Padding::all(0.0) };
    let ltr = scene.add(root, Style { padding, ..sized(px(10.0), px(10.0)) });
    let rtl =
        scene.add(root, Style { direction: Some(Direction::Rtl), padding, ..sized(px(10.0), px(10.0)) });
    let inside = scene.add(rtl, sized(px(4.0), px(4.0)));
    scene.run();
    assert_rect(scene.layout.node(ltr).unwrap().content_box, rect(8.0, 0.0, 0.0, 10.0));
    assert_rect(scene.layout.node(rtl).unwrap().content_box, rect(2.0, 0.0, 0.0, 10.0));
    // The rtl child starts at the empty box's right (start) edge.
    assert_close(scene.frame(inside).x, -2.0);
}

#[test]
fn percentages_and_basis_resolve_against_the_parent_content_box() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style {
        width: SizeValue::Fill,
        flow: Flow::Horizontal,
        padding: Padding::axes(0.0, 50.0),
        ..Style::DEFAULT
    });
    let quarter = scene.add(root, sized(pct(25.0), px(10.0)));
    let a = scene
        .add(root, Style { basis: Some(Length::px(100.0)), grow: 1.0, ..sized(SizeValue::Fit, px(10.0)) });
    let b =
        scene.add(root, Style { basis: Some(Length::percent(10.0)), grow: 1.0, ..sized(px(5.0), px(10.0)) });
    scene.run();
    // Content box 700: 25% is 175, basis 10% is 70, and a and b share the
    // remaining 700 − 175 − 100 − 70 = 355 equally.
    assert_rect(scene.frame(quarter), rect(50.0, 0.0, 175.0, 10.0));
    assert_rect(scene.frame(a), rect(225.0, 0.0, 277.5, 10.0));
    assert_rect(scene.frame(b), rect(502.5, 0.0, 247.5, 10.0));
}

#[test]
fn images_scale_down_to_the_available_width_and_vectors_never_scale() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style { width: px(100.0), align_children: Alignment::Start, ..Style::DEFAULT });
    let image = scene
        .add(root, Style { content: Content::Natural { width: 400.0, height: 200.0 }, ..Style::DEFAULT });
    let small =
        scene.add(root, Style { content: Content::Natural { width: 40.0, height: 20.0 }, ..Style::DEFAULT });
    let vector =
        scene.add(root, Style { content: Content::Fixed { width: 300.0, height: 30.0 }, ..Style::DEFAULT });
    scene.run();
    assert_rect(scene.frame(image), rect(0.0, 0.0, 100.0, 50.0));
    assert_rect(scene.frame(small), rect(0.0, 50.0, 40.0, 20.0));
    // The vector keeps its extent, bounded by Cc as a fit cross size (L5 step 1).
    assert_rect(scene.frame(vector), rect(0.0, 70.0, 100.0, 30.0));
}
