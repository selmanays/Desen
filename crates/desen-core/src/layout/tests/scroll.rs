use super::*;

fn scroll(axis: ScrollAxis) -> Scroll {
    Scroll { axis, ..Scroll::default() }
}

/// A 300 × 200 scroller under a fill root, with `rows` children of 100 × 50.
fn list(scene: &mut Scene, config: Scroll, rows: usize) -> (NodeId, Vec<NodeId>) {
    let root = scene.root(Style {
        width: SizeValue::Fill,
        height: SizeValue::Fill,
        align_children: Alignment::Start,
        ..Style::DEFAULT
    });
    let scroller = scene.add(root, Style { scroll: Some(config), ..sized(px(300.0), px(200.0)) });
    let kids = (0..rows).map(|_| scene.add(scroller, sized(px(100.0), px(50.0)))).collect();
    (scroller, kids)
}

fn state(scene: &Scene, id: NodeId) -> ScrollState {
    scene.layout.node(id).unwrap().scroll.unwrap()
}

// --- S3, S4 extent and offset ---------------------------------------------------------

#[test]
fn extent_is_content_minus_viewport_and_the_offset_is_clamped_to_it() {
    let mut scene = Scene::new(800.0, 600.0);
    let config = Scroll { offset: Some(Point::new(40.0, 1000.0)), ..scroll(ScrollAxis::Vertical) };
    let (scroller, _) = list(&mut scene, config, 10);
    scene.run();
    let s = state(&scene, scroller);
    assert_eq!(s.content_size, Size::new(300.0, 500.0));
    assert_eq!(s.extent, Point::new(0.0, 300.0));
    // Clamped on the scrolled axis, 0 on the other.
    assert_eq!(s.offset, Point::new(0.0, 300.0));

    scene.style(scroller).scroll = Some(Scroll { offset: Some(Point::new(0.0, -20.0)), ..config });
    scene.run();
    assert_eq!(state(&scene, scroller).offset, Point::ZERO);
}

#[test]
fn unbounded_pan_keeps_any_offset_on_scrolled_axes() {
    let mut scene = Scene::new(800.0, 600.0);
    let config = Scroll {
        offset: Some(Point::new(-50.0, 9999.0)),
        pan_bounds: PanBounds::Unbounded,
        ..scroll(ScrollAxis::Both)
    };
    let (scroller, _) = list(&mut scene, config, 2);
    scene.run();
    assert_eq!(state(&scene, scroller).offset, Point::new(-50.0, 9999.0));
    // Content never smaller than the box (S3).
    assert_eq!(state(&scene, scroller).content_size, Size::new(300.0, 200.0));
}

#[test]
fn unbounded_free_content_keeps_authored_sizes_across_viewports() {
    let mut scene = Scene::new(800.0, 600.0);
    let scroller = scene.root(Style {
        flow: Flow::Free,
        scroll: Some(Scroll { pan_bounds: PanBounds::Unbounded, ..scroll(ScrollAxis::Both) }),
        ..sized(SizeValue::Fill, SizeValue::Fill)
    });
    let fixed = scene.add(scroller, sized(px(240.0), px(160.0)));
    let inner = scene.add(fixed, sized(SizeValue::Fill, SizeValue::Fill));
    let filled = scene.add(scroller, sized(SizeValue::Fill, SizeValue::Fill));
    scene.add(filled, sized(px(70.0), px(30.0)));
    let percent = scene.add(scroller, sized(pct(50.0), pct(50.0)));
    scene.add(percent, sized(px(90.0), px(40.0)));
    let clamped = scene.add(
        scroller,
        Style {
            max_width: Some(Length::px(160.0)),
            min_height: Some(Length::px(90.0)),
            aspect_ratio: Some(2.0),
            ..sized(SizeValue::Fill, SizeValue::Fit)
        },
    );
    scene.add(clamped, sized(px(300.0), px(10.0)));
    let natural = scene
        .add(scroller, Style { content: Content::Natural { width: 640.0, height: 480.0 }, ..Style::DEFAULT });

    for viewport in [Size::new(800.0, 600.0), Size::new(320.0, 240.0), Size::new(1200.0, 800.0)] {
        scene.env.viewport = viewport;
        assert!(!scene.run().unsettled);
        for (id, size) in [
            (fixed, Size::new(240.0, 160.0)),
            (inner, Size::new(240.0, 160.0)),
            (filled, Size::new(70.0, 30.0)),
            (percent, Size::new(90.0, 40.0)),
            (clamped, Size::new(160.0, 90.0)),
            (natural, Size::new(640.0, 480.0)),
        ] {
            assert_eq!(scene.frame(id).size(), size, "node {id} at {viewport:?}");
        }
    }
}

#[test]
fn unbounded_pan_leaves_unscrolled_axes_bounded() {
    let mut scene = Scene::new(300.0, 200.0);
    let scroller = scene.root(Style {
        flow: Flow::Free,
        scroll: Some(Scroll { pan_bounds: PanBounds::Unbounded, ..scroll(ScrollAxis::Vertical) }),
        ..sized(SizeValue::Fill, SizeValue::Fill)
    });
    let child = scene.add(scroller, sized(SizeValue::Fill, SizeValue::Fill));
    scene.add(child, sized(px(70.0), px(30.0)));
    for viewport in [Size::new(300.0, 200.0), Size::new(600.0, 400.0)] {
        scene.env.viewport = viewport;
        assert!(!scene.run().unsettled);
        assert_eq!(scene.frame(child).size(), Size::new(viewport.width, 30.0));
    }
}

#[test]
fn unbounded_linear_content_uses_its_own_extent_for_fill_and_stretch() {
    let mut scene = Scene::new(300.0, 200.0);
    let scroller = scene.root(Style {
        flow: Flow::Horizontal,
        gap: 10.0,
        scroll: Some(Scroll { pan_bounds: PanBounds::Unbounded, ..scroll(ScrollAxis::Both) }),
        ..sized(SizeValue::Fill, SizeValue::Fill)
    });
    let fitted = scene.add(scroller, Style::DEFAULT);
    scene.add(fitted, sized(px(80.0), px(40.0)));
    let filled = scene.add(
        scroller,
        Style {
            grow: 1.0,
            content: Content::Natural { width: 50.0, height: 20.0 },
            ..sized(SizeValue::Fill, SizeValue::Fill)
        },
    );
    for viewport in [Size::new(300.0, 200.0), Size::new(800.0, 600.0)] {
        scene.env.viewport = viewport;
        assert!(!scene.run().unsettled);
        assert_rect(scene.frame(fitted), rect(0.0, 0.0, 80.0, 40.0));
        assert_rect(scene.frame(filled), rect(90.0, 0.0, 50.0, 40.0));
    }
}

#[test]
fn zoom_is_clamped_and_shrinks_the_extent() {
    let mut scene = Scene::new(800.0, 600.0);
    let config = Scroll { zoom: 2.0, zoom_min: 0.5, zoom_max: 4.0, ..scroll(ScrollAxis::Vertical) };
    let (scroller, _) = list(&mut scene, config, 10);
    scene.run();
    assert_eq!(state(&scene, scroller).extent, Point::new(0.0, 400.0));

    let cases = [
        (Scroll { zoom: 10.0, ..config }, 4.0),
        // A min outside its range counts as 1 (`scroll.zoom.min`).
        (Scroll { zoom: 0.5, zoom_min: 0.0, ..config }, 1.0),
        // A max below min counts as min.
        (Scroll { zoom: 1.0, zoom_min: 2.0, zoom_max: 1.5, ..config }, 2.0),
        (Scroll { zoom: f64::NAN, ..config }, 1.0),
    ];
    for (config, zoom) in cases {
        scene.style(scroller).scroll = Some(config);
        scene.run();
        assert_close(state(&scene, scroller).zoom, zoom);
    }
    scene.style(scroller).scroll = Some(Scroll { zoom: 10.0, ..config });
    scene.run();
    assert_close(state(&scene, scroller).extent.y, 450.0);
}

#[test]
fn zoom_about_a_point_keeps_the_world_point_under_it() {
    let offset = Point::new(100.0, 40.0);
    let p = Point::new(150.0, 100.0);
    let next = zoom_about(offset, 1.0, 2.0, p);
    // World point under p: before offset + p / 1, after next + p / 2.
    assert_close(next.x + p.x / 2.0, offset.x + p.x);
    assert_close(next.y + p.y / 2.0, offset.y + p.y);
    assert_eq!(zoom_about(offset, 0.0, 2.0, p), offset);
}

#[test]
fn an_uncontrolled_rtl_horizontal_scroller_starts_at_its_extent() {
    let mut scene = Scene::new(800.0, 600.0);
    scene.env.direction = Direction::Rtl;
    let root = scene.root(sized(SizeValue::Fill, SizeValue::Fill));
    let scroller = scene.add(
        root,
        Style {
            flow: Flow::Horizontal,
            scroll: Some(scroll(ScrollAxis::Horizontal)),
            ..sized(px(300.0), px(100.0))
        },
    );
    let kids: Vec<NodeId> = (0..10).map(|_| scene.add(scroller, sized(px(100.0), px(10.0)))).collect();
    scene.run();
    let s = state(&scene, scroller);
    assert_eq!(s.extent, Point::new(700.0, 0.0));
    assert_eq!(s.offset, Point::new(700.0, 0.0));
    // The px-wide scroller sits at the start (right) edge of the rtl root.
    assert_close(scene.frame(scroller).x, 500.0);
    // The first child is at the content's right end, which is in view.
    assert_close(scene.frame(kids[0]).x, 900.0);
    assert_rect(scene.viewport(kids[0]), rect(700.0, 0.0, 100.0, 10.0));
}

#[test]
fn a_fit_scroller_grows_to_its_max_then_scrolls() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style { align_children: Alignment::Start, ..Style::DEFAULT });
    let scroller = scene.add(
        root,
        Style {
            max_height: Some(Length::px(200.0)),
            scroll: Some(scroll(ScrollAxis::Vertical)),
            ..sized(px(100.0), SizeValue::Fit)
        },
    );
    for _ in 0..10 {
        scene.add(scroller, sized(px(100.0), px(50.0)));
    }
    scene.run();
    assert_close(scene.frame(scroller).height, 200.0);
    assert_close(state(&scene, scroller).extent.y, 300.0);
}

#[test]
fn fill_on_a_scrolled_axis_takes_the_scrollers_content_box() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style { align_children: Alignment::Start, ..Style::DEFAULT });
    let pager = scene.add(
        root,
        Style {
            padding: Padding::all(10.0),
            scroll: Some(scroll(ScrollAxis::Vertical)),
            ..sized(px(300.0), px(200.0))
        },
    );
    let pages: Vec<NodeId> =
        (0..3).map(|_| scene.add(pager, sized(SizeValue::Fill, SizeValue::Fill))).collect();
    scene.run();
    assert_rect(scene.frame(pages[0]), rect(10.0, 10.0, 280.0, 180.0));
    assert_rect(scene.frame(pages[2]), rect(10.0, 370.0, 280.0, 180.0));
    assert_eq!(state(&scene, pager).content_size, Size::new(300.0, 560.0));
}

#[test]
fn small_content_is_placed_as_if_there_were_no_scrolling() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style::DEFAULT);
    let scroller = scene.add(
        root,
        Style {
            justification: Justification::Center,
            scroll: Some(scroll(ScrollAxis::Vertical)),
            ..sized(px(300.0), px(200.0))
        },
    );
    let only = scene.add(scroller, sized(px(10.0), px(50.0)));
    let other =
        scene.add(root, Style { scroll: Some(scroll(ScrollAxis::Vertical)), ..sized(px(300.0), px(200.0)) });
    let fixed = scene.add(other, sized(px(10.0), px(50.0)));
    let grower = scene.add(other, Style { grow: 1.0, ..Style::DEFAULT });
    scene.run();
    assert_close(scene.frame(only).y, 75.0);
    assert_close(scene.frame(fixed).y, 0.0);
    assert_rect(scene.frame(grower), rect(0.0, 50.0, 300.0, 150.0));
    assert_close(state(&scene, other).extent.y, 0.0);
}

#[test]
fn content_moves_with_offset_and_zoom_but_absolute_children_do_not() {
    let mut scene = Scene::new(800.0, 600.0);
    let config = Scroll {
        offset: Some(Point::new(0.0, 100.0)),
        zoom: 2.0,
        zoom_max: 4.0,
        ..scroll(ScrollAxis::Vertical)
    };
    let (scroller, kids) = list(&mut scene, config, 10);
    let badge = scene.add(
        scroller,
        Style {
            position: PositionMode::Absolute,
            alignment: Some(Align::TopEnd),
            ..sized(px(20.0), px(20.0))
        },
    );
    scene.run();
    assert_rect(scene.frame(kids[3]), rect(0.0, 150.0, 100.0, 50.0));
    assert_rect(scene.viewport(kids[3]), rect(0.0, 100.0, 200.0, 100.0));
    assert_rect(scene.viewport(badge), rect(280.0, 0.0, 20.0, 20.0));
}

// --- G9 sticky ------------------------------------------------------------------------

#[test]
fn a_sticky_header_holds_to_the_top_of_the_visible_area() {
    let mut scene = Scene::new(800.0, 600.0);
    let config = Scroll { offset: Some(Point::new(0.0, 100.0)), ..scroll(ScrollAxis::Vertical) };
    let root = scene.root(Style::DEFAULT);
    let scroller = scene.add(root, Style { scroll: Some(config), ..sized(px(300.0), px(200.0)) });
    let header =
        scene.add(scroller, Style { position: PositionMode::Sticky, ..sized(SizeValue::Fit, px(30.0)) });
    for _ in 0..10 {
        scene.add(scroller, sized(px(100.0), px(50.0)));
    }
    let footer = scene.add(
        scroller,
        Style {
            position: PositionMode::Sticky,
            sticky_edges: EdgeSet::of(&[Edge::Bottom]),
            sticky_offset: 4.0,
            ..sized(px(10.0), px(30.0))
        },
    );
    scene.run();
    assert_rect(scene.frame(header), rect(0.0, 100.0, 300.0, 30.0));
    assert!(scene.layout.node(header).unwrap().sticky_stuck);
    assert_close(scene.viewport(header).y, 0.0);
    // The footer (world y 530) is held 4 px above the visible bottom (300).
    assert_close(scene.frame(footer).y, 266.0);

    scene.style(scroller).scroll = Some(Scroll { offset: Some(Point::ZERO), ..config });
    scene.run();
    assert_close(scene.frame(header).y, 0.0);
    assert!(!scene.layout.node(header).unwrap().sticky_stuck);
}

#[test]
fn a_sticky_thing_never_leaves_its_parents_content_box() {
    let mut scene = Scene::new(800.0, 600.0);
    let config = Scroll { offset: Some(Point::new(0.0, 100.0)), ..scroll(ScrollAxis::Vertical) };
    let root = scene.root(Style::DEFAULT);
    let scroller = scene.add(root, Style { scroll: Some(config), ..sized(px(300.0), px(200.0)) });
    let section = scene.add(scroller, Style::DEFAULT);
    let header = scene.add(section, Style { position: PositionMode::Sticky, ..sized(px(50.0), px(30.0)) });
    scene.add(section, sized(px(50.0), px(50.0)));
    scene.add(scroller, sized(px(50.0), px(500.0)));
    let loose = scene.add(root, Style { position: PositionMode::Sticky, ..sized(px(5.0), px(5.0)) });
    scene.run();
    assert_close(scene.frame(header).y, 50.0);
    // Without an ancestor scroller sticky is relative.
    assert_close(scene.frame(loose).y, 200.0);
    assert!(!scene.layout.node(loose).unwrap().sticky_stuck);
}

// --- S7 virtualization ------------------------------------------------------------------

/// A virtualizing 300 × 200 list of `count` rows; each row is an `each` copy
/// with a fit height set by its inner block.
fn virtual_list(scene: &mut Scene, count: usize, offset: f64) -> (NodeId, Vec<NodeId>, Vec<NodeId>) {
    let root = scene.root(Style::DEFAULT);
    let scroller = scene.add(
        root,
        Style {
            scroll: Some(Scroll {
                offset: Some(Point::new(0.0, offset)),
                virtualization: true,
                ..Scroll::default()
            }),
            ..sized(px(300.0), px(200.0))
        },
    );
    let mut rows = Vec::new();
    let mut inners = Vec::new();
    for _ in 0..count {
        let row = scene.add(scroller, Style { each_group: Some(7), ..Style::DEFAULT });
        inners.push(scene.add(row, sized(px(10.0), px(50.0))));
        rows.push(row);
    }
    (scroller, rows, inners)
}

#[test]
fn virtual_items_outside_the_window_are_culled() {
    let mut scene = Scene::new(800.0, 600.0);
    let (scroller, rows, inners) = virtual_list(&mut scene, 1000, 0.0);
    scene.text.calls = 0;
    let report = scene.run();
    assert!(!report.unsettled);
    // The first copy is measured; the others are estimated from it.
    assert_close(state(&scene, scroller).content_size.height, 50_000.0);
    // Window: offset 0 ± one viewport (200) → rows 0..=7 are laid out.
    for (index, row) in rows.iter().enumerate().take(12) {
        let node = scene.layout.node(*row).unwrap();
        assert_eq!(node.culled, index >= 8, "row {index}");
        assert_rect(node.frame, rect(0.0, 50.0 * index as f64, 300.0, 50.0));
    }
    assert!(scene.layout.laid_out_last(&scene.tree, inners[7]));
    assert!(!scene.layout.node(inners[8]).unwrap().seen);
    // A never-laid-out descendant of a culled item sits at the item's origin.
    assert!(scene.layout.has_geometry(&scene.tree, inners[8]));
    assert_rect(
        scene.layout.bounds(&scene.tree, inners[8], SpaceRef::Thing(rows[8])).unwrap(),
        rect(0.0, 0.0, 0.0, 0.0),
    );

    let config =
        Scroll { offset: Some(Point::new(0.0, 10_000.0)), virtualization: true, ..Scroll::default() };
    scene.style(scroller).scroll = Some(config);
    scene.run();
    assert!(scene.layout.node(rows[0]).unwrap().culled);
    assert!(scene.layout.node(rows[195]).unwrap().culled);
    assert!(!scene.layout.node(rows[196]).unwrap().culled);
    assert!(!scene.layout.node(rows[207]).unwrap().culled);
    assert!(scene.layout.node(rows[208]).unwrap().culled);
}

#[test]
fn a_measurement_that_differs_from_the_estimate_asks_for_another_pass() {
    let mut scene = Scene::new(800.0, 600.0);
    let (_, rows, inners) = virtual_list(&mut scene, 100, 0.0);
    scene.style(inners[3]).height = px(100.0);
    let report = scene.run();
    assert!(report.unsettled);
    assert_eq!(scene.layout.node(rows[3]).unwrap().measured, Some(Size::new(300.0, 100.0)));
    // Placed with the estimate this pass: the next row still sits at 200.
    assert_close(scene.frame(rows[4]).y, 200.0);

    let report = scene.run();
    assert!(!report.unsettled);
    assert_close(scene.frame(rows[4]).y, 250.0);
}

#[test]
fn a_measured_virtual_container_uses_real_nested_fit_sizes() {
    let mut scene = Scene::new(800.0, 600.0);
    let scroller = scene.root(Style {
        scroll: Some(Scroll { virtualization: true, ..Scroll::default() }),
        ..sized(px(300.0), px(200.0))
    });
    let group = scene.add(scroller, Style { each_group: Some(1), ..Style::DEFAULT });
    let mut rows = Vec::new();
    let mut children = Vec::new();
    for index in 0..40 {
        let row = scene.add(group, Style { each_group: Some(2), ..Style::DEFAULT });
        rows.push(row);
        children.push(scene.add(row, sized(px(10.0), px(if index % 2 == 0 { 20.0 } else { 60.0 }))));
    }
    scene.run();
    assert_eq!(scene.layout.node(group).unwrap().measured, Some(Size::new(300.0, 1600.0)));
    assert_eq!(scene.frame(group).height, 1600.0);
    assert!(scene.layout.node(*rows.last().unwrap()).unwrap().culled);
    assert!(!scene.layout.laid_out_last(&scene.tree, *children.last().unwrap()));
}

#[test]
fn an_unbounded_fit_scroller_measures_nested_virtual_items_to_size_its_viewport() {
    let mut scene = Scene::new(800.0, 600.0);
    let scroller = scene.root(Style {
        scroll: Some(Scroll { virtualization: true, ..Scroll::default() }),
        gap: 4.0,
        padding: Padding::all(8.0),
        ..sized(px(320.0), SizeValue::Fit)
    });
    let mut groups = Vec::new();
    for count in [1, 0, 0, 0, 2] {
        let group = scene
            .add(scroller, Style { width: SizeValue::Fill, each_group: Some(1), gap: 2.0, ..Style::DEFAULT });
        groups.push(group);
        let header = scene.add(
            group,
            Style {
                width: SizeValue::Fill,
                each_group: Some(2),
                flow: Flow::Horizontal,
                gap: 6.0,
                padding: Padding::all(6.0),
                ..Style::DEFAULT
            },
        );
        scene.text(header, Style { each_group: Some(3), ..Style::DEFAULT }, "v");
        scene.text(header, Style { each_group: Some(3), ..Style::DEFAULT }, "Heading");
        for index in 0..count {
            let row = scene.add(
                group,
                Style { each_group: Some(2), gap: 2.0, padding: Padding::all(4.0), ..Style::DEFAULT },
            );
            scene.text(row, Style { each_group: Some(4), ..Style::DEFAULT }, "Label");
            scene.text(
                row,
                Style { each_group: Some(4), text_input: true, padding: Padding::all(4.0), ..Style::DEFAULT },
                "Value",
            );
            if index == 1 {
                scene.text(
                    row,
                    Style { each_group: Some(4), ..Style::DEFAULT },
                    "This longer note wraps below the field's value.",
                );
            }
        }
    }
    assert!(!scene.run().unsettled);
    assert_rect(scene.frame(scroller), rect(0.0, 0.0, 320.0, 414.0));
    assert_close(state(&scene, scroller).content_size.height, 414.0);
    assert_eq!(state(&scene, scroller).extent, Point::ZERO);
    for (group, (y, height)) in
        groups.iter().zip([(8.0, 92.0), (104.0, 32.0), (140.0, 32.0), (176.0, 32.0), (212.0, 194.0)])
    {
        assert_rect(scene.frame(*group), rect(8.0, y, 304.0, height));
        assert!(!scene.layout.node(*group).unwrap().culled);
    }

    // A max or aspect ratio bounds a fit viewport, so off-window copies
    // still use estimates and stay culled.
    for ratio in [false, true] {
        let mut bounded = Scene::new(800.0, 600.0);
        let (scroller, rows, _) = virtual_list(&mut bounded, 1000, 0.0);
        let style = bounded.style(scroller);
        style.height = SizeValue::Fit;
        if ratio {
            style.aspect_ratio = Some(1.5);
        } else {
            style.max_height = Some(Length::px(200.0));
        }
        assert!(!bounded.run().unsettled);
        assert_close(bounded.frame(scroller).height, 200.0);
        assert!(bounded.layout.node(rows[8]).unwrap().culled);
    }
}

#[test]
fn a_thing_to_lay_out_keeps_its_culled_item_for_one_layout() {
    let mut scene = Scene::new(800.0, 600.0);
    let (_, rows, inners) = virtual_list(&mut scene, 1000, 0.0);
    scene.style(inners[500]).height = px(80.0);
    scene.run();
    assert!(scene.layout.node(rows[500]).unwrap().culled);
    assert_close(scene.frame(rows[500]).height, 50.0);
    // Focus moves into row 500 (S7 item 7): its block is laid out, so the
    // row is measured, where it is placed, with its real size.
    scene.lay_out(inners[500]);
    let report = scene.run();
    assert!(report.unsettled, "the measurement differs from the estimate");
    assert!(scene.layout.laid_out_last(&scene.tree, rows[500]));
    assert!(scene.layout.laid_out_last(&scene.tree, inners[500]));
    assert_rect(scene.frame(rows[500]), rect(0.0, 25_000.0, 300.0, 80.0));
    assert!(scene.layout.node(rows[499]).unwrap().culled);
    // The mark lasts one layout; the row keeps its measured size.
    scene.run();
    assert!(scene.layout.node(rows[500]).unwrap().culled);
    assert_eq!(scene.layout.node(rows[500]).unwrap().measured, Some(Size::new(300.0, 80.0)));
}

#[test]
fn virtualization_ends_at_absolute_things_and_inner_scrollers() {
    let mut scene = Scene::new(800.0, 600.0);
    let (scroller, _, _) = virtual_list(&mut scene, 0, 0.0);
    let absolute = scene.add(scroller, Style { position: PositionMode::Absolute, ..Style::DEFAULT });
    let not_item =
        scene.add(absolute, Style { each_group: Some(1), y: Length::px(5000.0), ..sized(px(5.0), px(5.0)) });
    let spacer = scene.add(scroller, sized(px(5.0), px(5000.0)));
    let far = scene.add(scroller, Style { each_group: Some(2), ..sized(px(5.0), px(5.0)) });
    scene.run();
    assert!(!scene.layout.node(not_item).unwrap().culled);
    assert!(scene.layout.laid_out_last(&scene.tree, spacer));
    assert!(scene.layout.node(far).unwrap().culled);
}

// --- S13 anchoring ------------------------------------------------------------------------

/// What the engine does after a layout (S4): the effective offset becomes
/// the scroller's offset, held for an uncontrolled scroller or written back
/// to a two-way lvalue by the sync step.
fn adopt(scene: &mut Scene, scroller: NodeId) {
    let offset = state(scene, scroller).offset;
    if let Some(scroll) = scene.style(scroller).scroll.as_mut() {
        scroll.offset = Some(offset);
    }
}

fn at(offset: f64) -> Scroll {
    Scroll { offset: Some(Point::new(0.0, offset)), ..scroll(ScrollAxis::Vertical) }
}

#[test]
fn content_inserted_above_the_viewport_keeps_the_visible_content_in_place() {
    let mut scene = Scene::new(800.0, 600.0);
    let (scroller, kids) = list(&mut scene, at(100.0), 10);
    scene.run();
    assert_close(scene.viewport(kids[2]).y, 0.0);
    let new = scene.add(scroller, sized(px(100.0), px(50.0)));
    let order: Vec<NodeId> = std::iter::once(new).chain(kids.iter().copied()).collect();
    scene.tree.reorder_children(scroller, &order).unwrap();
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 150.0);
    assert_close(scene.viewport(kids[2]).y, 0.0);

    adopt(&mut scene, scroller);
    scene.tree.remove(new).unwrap();
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 100.0);
    assert_close(scene.viewport(kids[2]).y, 0.0);
}

#[test]
fn the_shift_is_the_anchors_displacement_in_world_px_at_any_zoom() {
    let mut scene = Scene::new(800.0, 600.0);
    // At zoom 2 the 300 × 200 box shows 150 × 100 world px from y 120.
    let (scroller, kids) = list(&mut scene, Scroll { zoom: 2.0, zoom_max: 2.0, ..at(120.0) }, 10);
    scene.run();
    // kids[2], at world 100..150, is the anchor.
    assert_close(scene.viewport(kids[2]).y, -40.0);
    scene.style(kids[0]).height = px(80.0);
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 150.0);
    assert_close(scene.viewport(kids[2]).y, -40.0);
}

#[test]
fn anchoring_with_the_same_virtual_membership_does_not_request_a_redundant_pass() {
    let mut scene = Scene::new(800.0, 600.0);
    let (scroller, rows) = list(&mut scene, Scroll { virtualization: true, ..at(1025.0) }, 100);
    // Establish real measurements, including the row edited outside the
    // window. This case contains no unresolved group-size estimates.
    for &row in &rows {
        scene.style(row).each_group = Some(7);
        scene.lay_out(row);
    }
    scene.run();
    scene.run();
    let before = scene.viewport(rows[20]);
    let membership =
        |scene: &Scene| rows.iter().map(|&row| scene.layout.node(row).unwrap().culled).collect::<Vec<_>>();
    let was = membership(&scene);
    scene.style(rows[0]).height = px(70.0);
    let report = scene.run();
    assert_close(state(&scene, scroller).offset.y, 1045.0);
    assert_close(scene.viewport(rows[20]).y, before.y);
    assert_eq!(membership(&scene), was);
    let geometry = |scene: &Scene| {
        std::iter::once(scroller)
            .chain(rows.iter().copied())
            .map(|id| {
                let node = scene.layout.node(id).unwrap();
                (node.frame, node.content_box, node.transform, node.scroll, node.culled, node.measured)
            })
            .collect::<Vec<_>>()
    };
    let settled = geometry(&scene);
    let effective = state(&scene, scroller).offset;
    scene.style(scroller).scroll.as_mut().unwrap().offset = Some(effective);
    assert!(!scene.run().unsettled);
    assert_eq!(geometry(&scene), settled, "another pass must produce the same complete geometry");
    assert!(!report.unsettled, "unchanged culling membership needs no redundant layout pass");
}

#[test]
fn a_zoom_correction_and_anchoring_compose() {
    let mut scene = Scene::new(800.0, 600.0);
    let config = Scroll { zoom_max: 2.0, ..at(120.0) };
    let (scroller, kids) = list(&mut scene, config, 10);
    scene.run();
    // The box's centre shows world y 220 at zoom 1. The engine zooms to 2
    // about it (S6) while the first row grows by 30 px (S13): the same
    // content, now at world y 250, stays at the centre.
    let offset = zoom_about(Point::new(0.0, 120.0), 1.0, 2.0, Point::new(150.0, 100.0));
    scene.style(scroller).scroll = Some(Scroll { zoom: 2.0, offset: Some(offset), ..config });
    scene.style(kids[0]).height = px(80.0);
    scene.run();
    let s = state(&scene, scroller);
    assert_close(s.offset.y, 200.0);
    assert_close(s.offset.y + 100.0 / s.zoom, 250.0);
}

#[test]
fn the_anchor_is_the_deepest_visible_thing() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style::DEFAULT);
    let scroller = scene.add(root, Style { scroll: Some(at(120.0)), ..sized(px(300.0), px(200.0)) });
    let section = scene.add(scroller, Style::DEFAULT);
    let top = scene.add(section, sized(px(100.0), px(50.0)));
    let rows: Vec<NodeId> = (0..10).map(|_| scene.add(section, sized(px(100.0), px(50.0)))).collect();
    scene.run();
    assert_close(scene.viewport(rows[1]).y, -20.0);
    // The section spans the viewport; the row inside it is the anchor.
    scene.style(top).height = px(80.0);
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 150.0);
    assert_close(scene.viewport(rows[1]).y, -20.0);
}

#[test]
fn a_skipped_layout_applies_the_offset_as_given_and_records_a_new_anchor() {
    let mut scene = Scene::new(800.0, 600.0);
    let (scroller, kids) = list(&mut scene, at(100.0), 10);
    scene.run();
    // A one-way offset, or a layout applying a scroll action or a reveal.
    scene.style(kids[0]).height = px(80.0);
    scene.skip_anchoring(scroller);
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 100.0);
    // The mark lasts one layout; the anchor it recorded (kids[1] at 80)
    // corrects the next one.
    scene.style(kids[0]).height = px(50.0);
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 70.0);
}

#[test]
fn the_shifted_offset_is_clamped_and_a_removed_anchor_shifts_nothing() {
    let mut scene = Scene::new(800.0, 600.0);
    let (scroller, kids) = list(&mut scene, at(300.0), 10);
    scene.run();
    assert_close(state(&scene, scroller).extent.y, 300.0);
    // The anchor (kids[6]) moves from 300 to 400, but the extent is now
    // 350: the shift comes before the clamp.
    scene.style(kids[0]).height = px(150.0);
    scene.tree.remove(kids[9]).unwrap();
    scene.run();
    assert_close(state(&scene, scroller).extent.y, 350.0);
    assert_close(state(&scene, scroller).offset.y, 350.0);

    adopt(&mut scene, scroller);
    let (scroller, kids) = list(&mut scene, at(100.0), 10);
    scene.run();
    scene.tree.remove(kids[2]).unwrap();
    scene.style(kids[0]).height = px(80.0);
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 100.0);
}

#[test]
fn a_user_scroll_under_a_stuck_sticky_header_is_not_corrected() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style::DEFAULT);
    let scroller = scene.add(root, Style { scroll: Some(at(10.0)), ..sized(px(300.0), px(200.0)) });
    let header =
        scene.add(scroller, Style { position: PositionMode::Sticky, ..sized(SizeValue::Fit, px(30.0)) });
    for _ in 0..10 {
        scene.add(scroller, sized(px(100.0), px(50.0)));
    }
    scene.run();
    assert!(scene.layout.node(header).unwrap().sticky_stuck);
    scene.style(scroller).scroll = Some(at(20.0));
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 20.0);
}

#[test]
fn an_inner_scrollers_content_is_not_the_outer_anchor() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style::DEFAULT);
    let outer = scene.add(root, Style { scroll: Some(at(50.0)), ..sized(px(300.0), px(200.0)) });
    let inner = scene.add(outer, Style { scroll: Some(at(0.0)), ..sized(px(300.0), px(150.0)) });
    let inner_rows: Vec<NodeId> = (0..10).map(|_| scene.add(inner, sized(px(100.0), px(50.0)))).collect();
    for _ in 0..10 {
        scene.add(outer, sized(px(100.0), px(50.0)));
    }
    scene.run();
    scene.style(inner_rows[0]).height = px(80.0);
    scene.run();
    assert_close(state(&scene, outer).offset.y, 50.0);
    assert_close(state(&scene, inner).offset.y, 0.0);
}

#[test]
fn measurements_replacing_estimates_do_not_move_the_visible_rows() {
    let mut scene = Scene::new(800.0, 600.0);
    let (scroller, rows, inners) = virtual_list(&mut scene, 100, 1000.0);
    for inner in &inners[1..] {
        scene.style(*inner).height = px(80.0);
    }
    let report = scene.run();
    assert!(report.unsettled);
    // Row 19, placed with the estimate at 950 and measured 80 tall, is the
    // first row in the viewport: its inner block is the anchor.
    assert_close(scene.viewport(rows[19]).y, -50.0);
    // The next pass places every row above it with the new average, moving
    // it by far more than the window's margin; it keeps its place anyway.
    let mut settled = false;
    for _ in 0..6 {
        adopt(&mut scene, scroller);
        let report = scene.run();
        assert!(scene.layout.laid_out_last(&scene.tree, rows[19]));
        assert_close(scene.viewport(rows[19]).y, -50.0);
        if !report.unsettled {
            settled = true;
            break;
        }
    }
    assert!(settled);
    assert!(state(&scene, scroller).offset.y > 1500.0);
    // Settled: every row in the viewport is laid out.
    assert!(scene.layout.laid_out_last(&scene.tree, rows[21]));
}

// --- 06 §7.8 reveal ----------------------------------------------------------------------

#[test]
fn a_reveal_scrolls_the_least_that_shows_the_thing() {
    let mut scene = Scene::new(800.0, 600.0);
    let (scroller, kids) = list(&mut scene, at(0.0), 10);
    scene.run();
    // kids[5], at 250..300, ends where the viewport ends.
    scene.reveal(kids[5]);
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 100.0);
    assert_eq!(scene.layout.revealed(), [scroller]);
    // kids[1], at 50..100, starts where it starts.
    adopt(&mut scene, scroller);
    scene.reveal(kids[1]);
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 50.0);
    // A thing already shown whole moves nothing.
    adopt(&mut scene, scroller);
    scene.reveal(kids[2]);
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 50.0);
    assert!(scene.layout.revealed().is_empty());
    // A thing taller than the viewport shows its start edge.
    scene.style(kids[7]).height = px(300.0);
    scene.reveal(kids[7]);
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 350.0);
    // The request lasts one layout.
    adopt(&mut scene, scroller);
    scene.style(scroller).scroll = Some(at(0.0));
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 0.0);
}

#[test]
fn a_reveal_works_in_world_px_and_aligns_the_logical_start_in_rtl() {
    let mut scene = Scene::new(800.0, 600.0);
    // At zoom 2 the 300 × 200 box shows 150 × 100 world px.
    let (scroller, kids) = list(&mut scene, Scroll { zoom: 2.0, zoom_max: 2.0, ..at(0.0) }, 10);
    scene.run();
    scene.reveal(kids[6]);
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 250.0);
    assert_rect(scene.viewport(kids[6]), rect(0.0, 100.0, 200.0, 100.0));

    let mut scene = Scene::new(800.0, 600.0);
    scene.env.direction = Direction::Rtl;
    let root = scene.root(sized(SizeValue::Fill, SizeValue::Fill));
    let scroller = scene.add(
        root,
        Style {
            flow: Flow::Horizontal,
            scroll: Some(scroll(ScrollAxis::Horizontal)),
            ..sized(px(100.0), px(100.0))
        },
    );
    let kids: Vec<NodeId> = (0..10).map(|_| scene.add(scroller, sized(px(100.0), px(10.0)))).collect();
    scene.style(kids[4]).width = px(300.0);
    scene.run();
    // The rtl scroller starts at its extent, 1100; kids[4] spans world
    // 500..800 and is wider than the viewport: its right edge shows.
    assert_close(state(&scene, scroller).offset.x, 1100.0);
    scene.reveal(kids[4]);
    scene.run();
    assert_close(state(&scene, scroller).offset.x, 700.0);
}

/// An outer 300 × 200 scroller over a 150 px block, an inner 300 × 100
/// scroller of ten 50 px rows, and ten more rows.
fn nested(scene: &mut Scene) -> (NodeId, NodeId, Vec<NodeId>) {
    let root = scene.root(Style::DEFAULT);
    let outer = scene.add(root, Style { scroll: Some(at(0.0)), ..sized(px(300.0), px(200.0)) });
    scene.add(outer, sized(px(100.0), px(150.0)));
    let inner = scene.add(outer, Style { scroll: Some(at(0.0)), ..sized(px(300.0), px(100.0)) });
    let rows = (0..10).map(|_| scene.add(inner, sized(px(100.0), px(50.0)))).collect();
    for _ in 0..10 {
        scene.add(outer, sized(px(100.0), px(50.0)));
    }
    (outer, inner, rows)
}

#[test]
fn a_reveal_scrolls_the_inner_scroller_then_the_outer() {
    let mut scene = Scene::new(800.0, 600.0);
    let (outer, inner, rows) = nested(&mut scene);
    scene.run();
    // rows[6] (inner world 300..350) ends at the inner viewport's end, 250
    // in outer world; the outer then shows the inner viewport's end.
    scene.reveal(rows[6]);
    scene.run();
    assert_close(state(&scene, inner).offset.y, 250.0);
    assert_close(state(&scene, outer).offset.y, 50.0);
    assert_eq!(scene.layout.revealed(), [inner, outer]);
    assert_rect(scene.viewport(rows[6]), rect(0.0, 150.0, 100.0, 50.0));

    // A one-way inner offset stays; the outer shows the row where that
    // leaves it, unclipped: outer world 450..500.
    let mut scene = Scene::new(800.0, 600.0);
    let (outer, inner, rows) = nested(&mut scene);
    scene.run();
    scene.skip_anchoring(inner);
    scene.reveal(rows[6]);
    scene.run();
    assert_close(state(&scene, inner).offset.y, 0.0);
    assert_close(state(&scene, outer).offset.y, 300.0);
}

#[test]
fn a_reveal_moves_only_the_scrollers_whose_offset_moves_the_thing() {
    let mut scene = Scene::new(800.0, 600.0);
    let (scroller, _) = list(&mut scene, at(0.0), 10);
    let badge = scene.add(
        scroller,
        Style { position: PositionMode::Absolute, y: Length::px(400.0), ..sized(px(20.0), px(20.0)) },
    );
    let fixed = scene.add(
        scroller,
        Style { position: PositionMode::Fixed, y: Length::px(500.0), ..sized(px(20.0), px(20.0)) },
    );
    scene.run();
    for thing in [badge, fixed] {
        scene.reveal(thing);
        scene.run();
        assert_close(state(&scene, scroller).offset.y, 0.0);
    }
}

#[test]
fn a_stuck_sticky_thing_is_shown_where_it_is_stuck() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style::DEFAULT);
    let scroller = scene.add(root, Style { scroll: Some(at(300.0)), ..sized(px(300.0), px(200.0)) });
    let header =
        scene.add(scroller, Style { position: PositionMode::Sticky, ..sized(SizeValue::Fit, px(30.0)) });
    let button = scene.add(header, sized(px(40.0), px(20.0)));
    for _ in 0..10 {
        scene.add(scroller, sized(px(100.0), px(50.0)));
    }
    scene.run();
    assert_close(scene.viewport(button).y, 0.0);
    scene.reveal(button);
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 300.0);
    assert!(scene.layout.node(header).unwrap().sticky_stuck);
    assert_close(scene.viewport(button).y, 0.0);
}

#[test]
fn a_reveal_shows_the_thing_where_the_layout_that_applies_it_puts_it() {
    let mut scene = Scene::new(800.0, 600.0);
    let (scroller, kids) = list(&mut scene, at(0.0), 10);
    scene.run();
    // A row inserted above in the same layout moves kids[5] to 300..350:
    // the reveal shows it there.
    let new = scene.add(scroller, sized(px(100.0), px(50.0)));
    let order: Vec<NodeId> = std::iter::once(new).chain(kids.iter().copied()).collect();
    scene.tree.reorder_children(scroller, &order).unwrap();
    scene.reveal(kids[5]);
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 150.0);
    assert_rect(scene.viewport(kids[5]), rect(0.0, 150.0, 100.0, 50.0));
    // The anchor recorded is under the revealed offset: a row growing
    // above the viewport in the next layout moves nothing in view.
    adopt(&mut scene, scroller);
    scene.style(new).height = px(80.0);
    scene.run();
    assert_close(state(&scene, scroller).offset.y, 180.0);
    assert_rect(scene.viewport(kids[5]), rect(0.0, 150.0, 100.0, 50.0));
}

#[test]
fn a_culled_thing_is_laid_out_and_shown_with_its_measured_size() {
    let mut scene = Scene::new(800.0, 600.0);
    let (scroller, rows, inners) = virtual_list(&mut scene, 1000, 0.0);
    scene.style(inners[500]).height = px(80.0);
    scene.run();
    assert!(scene.layout.node(rows[500]).unwrap().culled);
    // Placed at 25 000 with the estimate and measured 80 tall (S7 item 7):
    // its end meets the viewport's.
    scene.reveal(inners[500]);
    let report = scene.run();
    assert!(report.unsettled);
    assert_close(state(&scene, scroller).offset.y, 24_880.0);
    assert_rect(scene.viewport(rows[500]), rect(0.0, 120.0, 300.0, 80.0));
    // The next layouts estimate the other rows with the new average and
    // measure the rows entering the window; anchoring absorbs it, so the
    // row stays in view, up to the rounding of positions this far down.
    for _ in 0..6 {
        adopt(&mut scene, scroller);
        scene.run();
        let shown = scene.viewport(rows[500]);
        let inside = shown.y >= -1e-9 && shown.y + shown.height <= 200.0 + 1e-9;
        assert!(inside && shown.height == 80.0, "{shown:?}");
    }
    assert!(state(&scene, scroller).offset.y > 25_000.0);
}

// --- geometry.size.intrinsic -------------------------------------------------------------

#[test]
fn intrinsic_size_is_the_unconstrained_natural_size() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(sized(px(50.0), SizeValue::Fit));
    let card = scene.add(root, Style { padding: Padding::all(2.0), ..Style::DEFAULT });
    scene.text(card, Style::DEFAULT, "hello world");
    scene.run();
    assert_close(scene.frame(card).width, 50.0);
    let intrinsic = scene.layout.intrinsic_size(&scene.tree, card, &mut scene.text);
    assert_eq!(intrinsic, Size::new(92.0, 24.0));
}

#[test]
fn changed_descendants_invalidate_virtual_item_measurements() {
    let mut scene = Scene::new(300.0, 400.0);
    let scroller = scene.root(Style {
        scroll: Some(Scroll { virtualization: true, ..scroll(ScrollAxis::Vertical) }),
        ..sized(px(300.0), px(400.0))
    });
    let mut bodies = Vec::new();
    let mut groups = Vec::new();
    for _ in 0..20 {
        let group = scene.add(scroller, Style { each_group: Some(1), ..Style::DEFAULT });
        scene.add(group, sized(px(100.0), px(20.0)));
        bodies.push(scene.add(group, sized(px(100.0), px(180.0))));
        groups.push(group);
    }
    for _ in 0..3 {
        if !scene.run().unsettled {
            break;
        }
    }
    for body in bodies {
        scene.style(body).visible = false;
    }
    assert!(!scene.run().unsettled);
    assert_eq!(state(&scene, scroller).content_size.height, 400.0);
    for (i, group) in groups.iter().enumerate() {
        assert_eq!(scene.frame(*group).height, 20.0);
        assert_eq!(scene.frame(*group).y, i as f64 * 20.0);
    }
}

#[test]
fn a_remeasured_culled_item_keeps_its_real_size_on_later_layouts() {
    let mut scene = Scene::new(800.0, 600.0);
    let (_, rows, inners) = virtual_list(&mut scene, 100, 0.0);
    assert!(!scene.run().unsettled);
    let row = rows[90];
    assert!(scene.layout.node(row).unwrap().culled);
    assert_eq!(scene.layout.node(row).unwrap().measured, None);

    scene.style(inners[90]).height = px(80.0);
    assert!(!scene.run().unsettled);
    assert!(scene.layout.node(row).unwrap().culled);
    assert_eq!(scene.frame(row).height, 80.0);
    assert_eq!(scene.layout.node(row).unwrap().measured, Some(Size::new(300.0, 80.0)));
    assert!(!scene.layout.laid_out_last(&scene.tree, inners[90]));

    for _ in 0..3 {
        assert!(!scene.run().unsettled);
        assert!(scene.layout.node(row).unwrap().culled);
        assert_eq!(scene.frame(row).height, 80.0);
        assert_eq!(scene.layout.node(row).unwrap().measured, Some(Size::new(300.0, 80.0)));
        assert!(!scene.layout.laid_out_last(&scene.tree, inners[90]));
    }
}

#[test]
fn moving_a_culled_item_preserves_its_previously_measured_size() {
    let mut scene = Scene::new(800.0, 600.0);
    let (_, rows, inners) = virtual_list(&mut scene, 100, 0.0);
    scene.style(inners[90]).height = px(80.0);
    assert!(!scene.run().unsettled);
    let row = rows[90];
    assert!(scene.layout.node(row).unwrap().culled);
    assert_eq!(scene.frame(row).height, 50.0);

    scene.lay_out(inners[90]);
    scene.run();
    assert_eq!(scene.layout.node(row).unwrap().measured, Some(Size::new(300.0, 80.0)));
    scene.run();
    assert!(scene.layout.node(row).unwrap().culled);
    assert_eq!(scene.frame(row).height, 80.0);

    scene.style(row).x = Length::px(1.0);
    for _ in 0..3 {
        assert!(!scene.run().unsettled);
        assert!(scene.layout.node(row).unwrap().culled);
        assert_eq!(scene.frame(row).height, 80.0);
        assert_eq!(scene.layout.node(row).unwrap().measured, Some(Size::new(300.0, 80.0)));
    }
}
