use super::*;

const VIEWPORT: SpaceRef = SpaceRef::Space(Space::Viewport);
const LOCAL: SpaceRef = SpaceRef::Space(Space::Local);
const WORLD: SpaceRef = SpaceRef::Space(Space::World);
const SCREEN: SpaceRef = SpaceRef::Space(Space::Screen);

#[track_caller]
fn assert_point(actual: Point, x: f64, y: f64) {
    assert!(
        (actual.x - x).abs() < 1e-9 && (actual.y - y).abs() < 1e-9,
        "expected ({x}, {y}), got {actual:?}"
    );
}

#[test]
fn screen_is_the_viewport_times_density() {
    let mut scene = Scene::new(800.0, 600.0);
    scene.env.density = 2.0;
    let root = scene.root(sized(px(100.0), px(50.0)));
    scene.run();
    let p = scene.layout.convert_point(&scene.tree, root, Point::new(10.0, 20.0), VIEWPORT, SCREEN).unwrap();
    assert_point(p, 20.0, 40.0);
    assert_rect(scene.layout.bounds(&scene.tree, root, SCREEN).unwrap(), rect(0.0, 0.0, 200.0, 100.0));
}

#[test]
fn local_and_thing_spaces() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style {
        width: SizeValue::Fill,
        height: SizeValue::Fill,
        flow: Flow::Free,
        ..Style::DEFAULT
    });
    let a = scene.add(root, Style { x: Length::px(30.0), y: Length::px(40.0), ..sized(px(100.0), px(50.0)) });
    let b = scene.add(root, Style { x: Length::px(200.0), y: Length::px(10.0), ..sized(px(10.0), px(10.0)) });
    scene.run();
    let tree = &scene.tree;
    let layout = &scene.layout;
    assert_point(layout.convert_point(tree, a, Point::ZERO, LOCAL, VIEWPORT).unwrap(), 30.0, 40.0);
    assert_point(
        layout.convert_point(tree, a, Point::ZERO, LOCAL, SpaceRef::Thing(b)).unwrap(),
        -170.0,
        30.0,
    );
    assert_rect(layout.bounds(tree, a, SpaceRef::Thing(b)).unwrap(), rect(-170.0, 30.0, 100.0, 50.0));
    assert_rect(layout.bounds(tree, a, LOCAL).unwrap(), rect(0.0, 0.0, 100.0, 50.0));
    let r = layout.convert_rect(tree, a, rect(1.0, 2.0, 3.0, 4.0), LOCAL, VIEWPORT).unwrap();
    assert_rect(r, rect(31.0, 42.0, 3.0, 4.0));
    // Without a scroller, world is the viewport.
    assert_point(layout.convert_point(tree, a, Point::new(5.0, 6.0), WORLD, VIEWPORT).unwrap(), 5.0, 6.0);
}

#[test]
fn world_is_the_content_space_of_the_nearest_scroller() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style {
        align_children: Alignment::Start,
        padding: Padding { start: 50.0, ..Padding::all(0.0) },
        ..Style::DEFAULT
    });
    let scroller = scene.add(
        root,
        Style {
            scroll: Some(Scroll {
                offset: Some(Point::new(0.0, 100.0)),
                zoom: 2.0,
                zoom_max: 4.0,
                ..Scroll::default()
            }),
            ..sized(px(300.0), px(200.0))
        },
    );
    let kids: Vec<NodeId> = (0..10).map(|_| scene.add(scroller, sized(px(100.0), px(50.0)))).collect();
    scene.run();
    let tree = &scene.tree;
    let layout = &scene.layout;
    let reader = kids[3];
    let p = layout.convert_point(tree, reader, Point::new(10.0, 150.0), WORLD, VIEWPORT).unwrap();
    assert_point(p, 70.0, 100.0);
    let back = layout.convert_point(tree, reader, p, VIEWPORT, WORLD).unwrap();
    assert_point(back, 10.0, 150.0);
    assert_rect(layout.bounds(tree, reader, WORLD).unwrap(), rect(0.0, 150.0, 100.0, 50.0));
    // A scroller is its own world: its box shows offset .. offset + size / zoom.
    assert_rect(layout.bounds(tree, scroller, WORLD).unwrap(), rect(0.0, 100.0, 150.0, 100.0));
    assert_point(layout.convert_point(tree, root, Point::new(1.0, 2.0), WORLD, VIEWPORT).unwrap(), 1.0, 2.0);
}

#[test]
fn transforms_are_part_of_the_chain_but_not_of_layout() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style { align_children: Alignment::Start, ..Style::DEFAULT });
    let scaled = scene.add(
        root,
        Style {
            transform: Some(Transform { matrix: Matrix::scale(2.0, 2.0), ..Transform::default() }),
            flow: Flow::Free,
            ..sized(px(100.0), px(50.0))
        },
    );
    let inner =
        scene.add(scaled, Style { x: Length::px(10.0), y: Length::px(10.0), ..sized(px(10.0), px(10.0)) });
    let after = scene.add(root, sized(px(10.0), px(10.0)));
    let moved = scene.add(
        root,
        Style {
            transform: Some(Transform {
                translate: [Length::percent(50.0), Length::ZERO],
                ..Transform::default()
            }),
            ..sized(px(100.0), px(10.0))
        },
    );
    scene.run();
    assert_rect(scene.viewport(scaled), rect(-50.0, -25.0, 200.0, 100.0));
    assert_rect(scene.viewport(inner), rect(-30.0, -5.0, 20.0, 20.0));
    // Siblings never move for a transform (G12).
    assert_close(scene.frame(after).y, 50.0);
    assert_rect(scene.viewport(moved), rect(50.0, 60.0, 100.0, 10.0));
    assert_rect(scene.frame(moved), rect(0.0, 60.0, 100.0, 10.0));
}

#[test]
fn a_singular_transform_cannot_be_converted_into() {
    let mut scene = Scene::new(800.0, 600.0);
    let flat = scene.root(Style {
        transform: Some(Transform { matrix: Matrix::scale(0.0, 1.0), ..Transform::default() }),
        ..sized(px(100.0), px(50.0))
    });
    scene.run();
    let layout = &scene.layout;
    assert_eq!(
        layout.convert_point(&scene.tree, flat, Point::ZERO, VIEWPORT, LOCAL),
        Err(SpaceError::Singular)
    );
    assert_rect(scene.viewport(flat), rect(50.0, 0.0, 0.0, 50.0));
}

#[test]
fn own_local_boxes_are_exact_inside_fractional_zoom() {
    let mut scene = Scene::new(725.0, 837.0);
    scene.env.density = 2.0;
    let scroller = scene.root(Style {
        flow: Flow::Free,
        scroll: Some(Scroll {
            axis: ScrollAxis::Both,
            zoom: 0.1,
            zoom_min: 0.1,
            zoom_max: 8.0,
            pan_bounds: PanBounds::Unbounded,
            offset: Some(Point::new(23.7, 41.3)),
            ..Scroll::default()
        }),
        ..sized(SizeValue::Fill, SizeValue::Fill)
    });
    let child = scene.add(
        scroller,
        Style {
            x: Length::px(40.0),
            y: Length::px(40.0),
            padding: Padding::all(4.0),
            ..sized(px(320.0), px(58.0))
        },
    );
    let hidden = scene.add(scroller, Style { visible: false, ..Style::DEFAULT });
    scene.run();
    for space in [LOCAL, SpaceRef::Thing(child)] {
        assert_eq!(scene.layout.bounds(&scene.tree, child, space).unwrap(), rect(0.0, 0.0, 320.0, 58.0));
        assert_eq!(scene.layout.content(&scene.tree, child, space).unwrap(), rect(4.0, 4.0, 312.0, 50.0));
    }
    assert_rect(scene.viewport(child), rect(1.63, -0.13, 32.0, 5.8));
    for read in [Layout::bounds, Layout::content] {
        assert_eq!(read(&scene.layout, &scene.tree, 99, LOCAL), Err(SpaceError::NotLaidOut(99)));
        assert_eq!(
            read(&scene.layout, &scene.tree, hidden, SpaceRef::Thing(hidden)),
            Err(SpaceError::NotLaidOut(hidden))
        );
    }
    scene.style(child).transform =
        Some(Transform { matrix: Matrix::scale(0.0, 1.0), ..Transform::default() });
    scene.run();
    for space in [LOCAL, SpaceRef::Thing(child)] {
        assert_eq!(scene.layout.bounds(&scene.tree, child, space), Err(SpaceError::Singular));
        assert_eq!(scene.layout.content(&scene.tree, child, space), Err(SpaceError::Singular));
    }
}

#[test]
fn things_that_never_saw_layout() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style { padding: Padding::all(5.0), ..Style::DEFAULT });
    let hidden = scene.add(root, Style { visible: false, ..sized(px(10.0), px(10.0)) });
    scene.run();
    let layout = &scene.layout;
    let tree = &scene.tree;
    // Readouts on it: a zero rect at the parent's content box origin.
    assert_rect(layout.bounds(tree, hidden, VIEWPORT).unwrap(), rect(5.0, 5.0, 0.0, 0.0));
    // As a space argument it is R7011.
    assert_eq!(
        layout.convert_point(tree, root, Point::ZERO, VIEWPORT, SpaceRef::Thing(hidden)),
        Err(SpaceError::NotLaidOut(hidden))
    );
    assert_eq!(layout.bounds(tree, 99, VIEWPORT), Err(SpaceError::NotLaidOut(99)));
    assert_eq!(
        layout.convert_point(tree, root, Point::ZERO, VIEWPORT, SpaceRef::Thing(99)),
        Err(SpaceError::NotLaidOut(99))
    );
}

#[test]
fn state_of_a_removed_id_does_not_leak_into_its_reuse() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style::DEFAULT);
    let child = scene.add(root, sized(px(10.0), px(10.0)));
    scene.run();
    assert!(scene.layout.node(child).unwrap().seen);
    scene.tree.remove(child).unwrap();
    scene.tree.insert_child(root, child, Style { visible: false, ..Style::DEFAULT }).unwrap();
    scene.run();
    assert!(!scene.layout.node(child).unwrap().seen);
}

/// `geometry.space.content` (schema/01 L1, G13): the border box inset by
/// the four paddings, in every space; `start` is the right edge in `rtl`.
#[test]
fn the_content_box_in_every_space() {
    let mut scene = Scene::new(800.0, 600.0);
    scene.env.density = 2.0;
    let root = scene.root(Style {
        width: SizeValue::Fill,
        height: SizeValue::Fill,
        flow: Flow::Free,
        ..Style::DEFAULT
    });
    let padding = Padding { top: 5.0, end: 20.0, bottom: 15.0, start: 10.0 };
    let a = scene
        .add(root, Style { x: Length::px(30.0), y: Length::px(40.0), padding, ..sized(px(100.0), px(50.0)) });
    let b = scene.add(root, Style { x: Length::px(200.0), y: Length::px(10.0), ..sized(px(10.0), px(10.0)) });
    let mirrored = scene.add(
        root,
        Style {
            y: Length::px(200.0),
            padding,
            direction: Some(Direction::Rtl),
            ..sized(px(100.0), px(50.0))
        },
    );
    // Paddings that exceed the height leave it 0 at the top padding's edge.
    let squeezed = scene
        .add(root, Style { y: Length::px(300.0), padding: Padding::all(15.0), ..sized(px(100.0), px(20.0)) });
    scene.run();
    let tree = &scene.tree;
    let layout = &scene.layout;
    assert_rect(layout.content(tree, a, LOCAL).unwrap(), rect(10.0, 5.0, 70.0, 30.0));
    assert_rect(layout.content(tree, a, VIEWPORT).unwrap(), rect(40.0, 45.0, 70.0, 30.0));
    assert_rect(layout.content(tree, a, SCREEN).unwrap(), rect(80.0, 90.0, 140.0, 60.0));
    // Without a scroller, world is the viewport.
    assert_rect(layout.content(tree, a, WORLD).unwrap(), rect(40.0, 45.0, 70.0, 30.0));
    assert_rect(layout.content(tree, a, SpaceRef::Thing(b)).unwrap(), rect(-160.0, 35.0, 70.0, 30.0));
    assert_rect(layout.content(tree, mirrored, LOCAL).unwrap(), rect(20.0, 5.0, 70.0, 30.0));
    assert_rect(layout.content(tree, squeezed, LOCAL).unwrap(), rect(15.0, 15.0, 70.0, 0.0));
    // The border box is untouched.
    assert_rect(layout.bounds(tree, a, LOCAL).unwrap(), rect(0.0, 0.0, 100.0, 50.0));
    // Things added after the layout were never laid out (schema/00 §10.7):
    // a zero-size rect at the parent's content box origin, where the
    // parent's own paddings place it when the parent has no layout either,
    // and at the viewport origin for a `fixed` thing.
    let late = scene.add(a, Style { padding: Padding::all(3.0), ..sized(px(20.0), px(20.0)) });
    let inner = scene.add(late, sized(px(5.0), px(5.0)));
    let fixed = scene.add(a, Style { position: PositionMode::Fixed, padding, ..sized(px(20.0), px(20.0)) });
    let tree = &scene.tree;
    let layout = &scene.layout;
    assert_rect(layout.content(tree, late, VIEWPORT).unwrap(), rect(40.0, 45.0, 0.0, 0.0));
    assert_rect(layout.content(tree, inner, VIEWPORT).unwrap(), rect(43.0, 48.0, 0.0, 0.0));
    assert_rect(layout.content(tree, fixed, VIEWPORT).unwrap(), rect(0.0, 0.0, 0.0, 0.0));
}

/// A scroller's content box is its own box's, which does not scroll
/// (schema/03 S2); in its world space it is what the box shows of the
/// content, offset and zoom applied.
#[test]
fn a_scrollers_content_box_does_not_scroll() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style {
        align_children: Alignment::Start,
        padding: Padding { start: 50.0, ..Padding::all(0.0) },
        ..Style::DEFAULT
    });
    let scroller = scene.add(
        root,
        Style {
            padding: Padding::all(20.0),
            scroll: Some(Scroll {
                offset: Some(Point::new(0.0, 100.0)),
                zoom: 2.0,
                zoom_max: 4.0,
                ..Scroll::default()
            }),
            ..sized(px(300.0), px(200.0))
        },
    );
    for _ in 0..10 {
        scene.add(scroller, sized(px(100.0), px(50.0)));
    }
    scene.run();
    let tree = &scene.tree;
    let layout = &scene.layout;
    assert_rect(layout.content(tree, scroller, LOCAL).unwrap(), rect(20.0, 20.0, 260.0, 160.0));
    assert_rect(layout.content(tree, scroller, VIEWPORT).unwrap(), rect(70.0, 20.0, 260.0, 160.0));
    assert_rect(layout.content(tree, scroller, WORLD).unwrap(), rect(10.0, 110.0, 130.0, 80.0));
}

/// A transformed thing's content box follows the settled transform: the
/// bounding box of its corners (G12).
#[test]
fn a_transformed_content_box_is_the_bounding_box_of_its_corners() {
    let mut scene = Scene::new(800.0, 600.0);
    let root = scene.root(Style { align_children: Alignment::Start, ..Style::DEFAULT });
    let scaled = scene.add(
        root,
        Style {
            transform: Some(Transform { matrix: Matrix::scale(2.0, 2.0), ..Transform::default() }),
            padding: Padding::all(10.0),
            ..sized(px(100.0), px(50.0))
        },
    );
    // A quarter turn: x' = -y, y' = x.
    let turned = scene.add(
        root,
        Style {
            transform: Some(Transform {
                matrix: Matrix([0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0]),
                ..Transform::default()
            }),
            padding: Padding::all(10.0),
            ..sized(px(100.0), px(50.0))
        },
    );
    scene.run();
    let tree = &scene.tree;
    let layout = &scene.layout;
    // Scaled around its center (50, 25): (10, 10)–(90, 40) becomes
    // (-30, -5)–(130, 55).
    assert_rect(layout.content(tree, scaled, VIEWPORT).unwrap(), rect(-30.0, -5.0, 160.0, 60.0));
    assert_rect(layout.content(tree, scaled, LOCAL).unwrap(), rect(10.0, 10.0, 80.0, 30.0));
    // Turned around its center (50, 25) below `scaled`: (10, 10)–(90, 40)
    // has corners at x 35 and 65, y -15 and 65, then 50 px down.
    assert_rect(layout.content(tree, turned, VIEWPORT).unwrap(), rect(35.0, 35.0, 30.0, 80.0));
}
