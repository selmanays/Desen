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
