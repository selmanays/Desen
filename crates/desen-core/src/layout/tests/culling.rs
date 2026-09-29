//! Visible geometry compared with a fully laid-out tree. The reference
//! removes only internal `each` eligibility, retaining the same node ids,
//! authored styles and persistent layout state.

use super::*;

struct FullLayout(Layout);

impl FullLayout {
    fn new() -> Self {
        FullLayout(Layout::new())
    }

    fn run(&mut self, scene: &mut Scene) -> LayoutTree {
        let mut tree = scene.tree.clone();
        for id in 0..tree.capacity() as NodeId {
            if let Some(style) = tree.style_mut(id) {
                style.each_group = None;
            }
        }
        assert!(!self.0.compute(&tree, &scene.env, &mut scene.text).unsettled);
        tree
    }

    #[track_caller]
    fn assert_visible(&self, scene: &Scene, tree: &LayoutTree, id: NodeId, scroller: NodeId) {
        let space = SpaceRef::Space(Space::Viewport);
        let expected = self.0.bounds(tree, id, space).unwrap();
        let viewport = self.0.bounds(tree, scroller, space).unwrap();
        assert!(expected.intersects(&viewport), "reference node {id} must be visible");
        assert!(
            scene.layout.laid_out_last(&scene.tree, id),
            "visible reference node {id} was removed with its virtual ancestor"
        );
        assert_rect(scene.layout.bounds(&scene.tree, id, space).unwrap(), expected);
    }
}

fn scroller(scene: &mut Scene, axis: ScrollAxis) -> NodeId {
    let root = scene.root(Style { align_children: Alignment::Start, ..Style::DEFAULT });
    scene.add(
        root,
        Style {
            flow: match axis {
                ScrollAxis::Horizontal => Flow::Horizontal,
                _ => Flow::Vertical,
            },
            align_children: Alignment::Start,
            scroll: Some(Scroll { axis, ..Scroll::default() }),
            ..sized(px(300.0), px(200.0))
        },
    )
}

#[test]
fn zero_sized_items_keep_visible_overflow_at_the_viewport_start() {
    for (axis, direction) in [ScrollAxis::Vertical, ScrollAxis::Horizontal]
        .into_iter()
        .flat_map(|axis| [Direction::Ltr, Direction::Rtl].map(|direction| (axis, direction)))
    {
        let mut scene = Scene::new(800.0, 600.0);
        scene.env.direction = direction;
        let scroller = scroller(&mut scene, axis);
        let (width, height) = match axis {
            ScrollAxis::Horizontal => (50.0, 0.0),
            _ => (0.0, 50.0),
        };
        let item = scene.add(
            scroller,
            Style {
                each_group: Some(7),
                flow: Flow::Free,
                align_children: Alignment::Start,
                ..sized(px(width), px(height))
            },
        );
        let child = scene.add(
            item,
            Style {
                x: Length::px(if axis == ScrollAxis::Vertical && direction == Direction::Rtl {
                    -20.0
                } else {
                    0.0
                }),
                ..sized(px(20.0), px(20.0))
            },
        );
        let mut full = FullLayout::new();
        for _ in 0..2 {
            scene.run();
            let tree = full.run(&mut scene);
            full.assert_visible(&scene, &tree, child, scroller);
            assert!(!scene.layout.node(item).unwrap().culled);
        }
    }
}

#[test]
fn offscreen_items_keep_overflowing_and_transformed_visible_descendants() {
    for case in 0..5 {
        let mut scene = Scene::new(800.0, 600.0);
        let scroller = scroller(&mut scene, ScrollAxis::Vertical);
        scene.add(scroller, sized(px(100.0), px(500.0)));
        let item = scene.add(
            scroller,
            Style {
                each_group: Some(7),
                flow: Flow::Free,
                align_children: Alignment::Start,
                transform: match case {
                    2 => Some(Transform {
                        translate: [Length::ZERO, Length::px(-500.0)],
                        ..Transform::default()
                    }),
                    4 => Some(Transform {
                        origin: [Length::ZERO; 2],
                        matrix: Matrix([1.0, 0.0, 0.0, 0.0, 1.0, -500.0, 0.0, 0.001, 1.0]),
                        ..Transform::default()
                    }),
                    _ => None,
                },
                ..sized(px(100.0), px(50.0))
            },
        );
        let parent = if case == 3 {
            scene.add(item, Style { y: Length::px(30.0), ..sized(px(100.0), px(50.0)) })
        } else {
            item
        };
        let child = scene.add(
            parent,
            Style {
                position: if case == 1 { PositionMode::Absolute } else { PositionMode::Relative },
                y: Length::px(match case {
                    2 | 4 => 0.0,
                    3 => -530.0,
                    _ => -500.0,
                }),
                ..sized(px(20.0), px(20.0))
            },
        );
        let mut full = FullLayout::new();
        scene.run();
        let tree = full.run(&mut scene);
        full.assert_visible(&scene, &tree, child, scroller);
    }
}

#[test]
fn zero_size_reference_agrees_after_scroll_zoom_and_nested_edits() {
    for axis in [ScrollAxis::Vertical, ScrollAxis::Horizontal] {
        let mut scene = Scene::new(800.0, 600.0);
        let scroller = scroller(&mut scene, axis);
        let (width, height) = match axis {
            ScrollAxis::Horizontal => (50.0, 0.0),
            _ => (0.0, 50.0),
        };
        let mut children = Vec::new();
        for _ in 0..30 {
            let item = scene.add(
                scroller,
                Style { each_group: Some(7), flow: Flow::Free, ..sized(px(width), px(height)) },
            );
            let nested = scene
                .add(item, Style { each_group: Some(8), flow: Flow::Free, ..sized(px(width), px(height)) });
            children.push(scene.add(nested, sized(px(20.0), px(20.0))));
        }
        let mut full = FullLayout::new();
        for (offset, zoom) in [(0.0, 1.0), (175.0, 2.0), (650.0, 0.5), (100.0, 1.0)] {
            scene.style(scroller).scroll = Some(Scroll {
                axis,
                offset: Some(match axis {
                    ScrollAxis::Horizontal => Point::new(offset, 0.0),
                    _ => Point::new(0.0, offset),
                }),
                zoom,
                zoom_min: 0.5,
                zoom_max: 2.0,
                ..Scroll::default()
            });
            scene.skip_anchoring(scroller);
            full.0.skip_anchoring(scroller);
            for &child in &children {
                scene.style(child).width = px(20.0 + zoom);
            }
            scene.run();
            let tree = full.run(&mut scene);
            assert_eq!(scene.layout.node(scroller).unwrap().scroll, full.0.node(scroller).unwrap().scroll);
            let space = SpaceRef::Space(Space::Viewport);
            let viewport = full.0.bounds(&tree, scroller, space).unwrap();
            let mut visible = 0;
            for &child in &children {
                if full.0.bounds(&tree, child, space).unwrap().intersects(&viewport) {
                    full.assert_visible(&scene, &tree, child, scroller);
                    visible += 1;
                }
            }
            assert!(visible > 0);
        }
    }
}

#[test]
fn ancestor_transforms_keep_nested_copies_in_the_visible_window() {
    let mut scene = Scene::new(800.0, 600.0);
    let scroller = scroller(&mut scene, ScrollAxis::Vertical);
    let parent = scene.add(
        scroller,
        Style {
            y: Length::px(500.0),
            transform: Some(Transform {
                translate: [Length::ZERO, Length::px(-500.0)],
                ..Transform::default()
            }),
            ..sized(px(100.0), px(50.0))
        },
    );
    let item = scene.add(parent, Style { each_group: Some(7), ..sized(px(100.0), px(50.0)) });
    let child = scene.add(item, sized(px(20.0), px(20.0)));
    let mut full = FullLayout::new();
    scene.run();
    let tree = full.run(&mut scene);
    full.assert_visible(&scene, &tree, child, scroller);
}

#[test]
fn clips_prove_containment_except_for_fixed_and_unknown_paint() {
    let mut scene = Scene::new(800.0, 600.0);
    let scroller = scroller(&mut scene, ScrollAxis::Vertical);
    scene.add(scroller, sized(px(100.0), px(500.0)));
    let fixed_item =
        scene.add(scroller, Style { each_group: Some(7), clipping: true, ..sized(px(100.0), px(50.0)) });
    let fixed = scene.add(fixed_item, Style { position: PositionMode::Fixed, ..sized(px(20.0), px(20.0)) });
    let unknown = scene
        .add(scroller, Style { each_group: Some(7), paint_contained: false, ..sized(px(100.0), px(50.0)) });
    let clipped =
        scene.add(scroller, Style { each_group: Some(7), clipping: true, ..sized(px(100.0), px(50.0)) });
    let inside_clip = scene
        .add(clipped, Style { y: Length::px(-600.0), paint_contained: false, ..sized(px(20.0), px(20.0)) });
    let mut full = FullLayout::new();
    scene.run();
    let tree = full.run(&mut scene);
    full.assert_visible(&scene, &tree, fixed, scroller);
    assert!(!scene.layout.node(unknown).unwrap().culled, "unknown paint cannot prove absence");
    assert!(scene.layout.node(clipped).unwrap().culled, "an ordinary child cannot escape its clip");
    assert!(!scene.layout.laid_out_last(&scene.tree, inside_clip));
}

#[test]
fn virtual_descendants_follow_their_sticky_ancestors() {
    for clipped in [false, true] {
        let mut scene = Scene::new(800.0, 600.0);
        let scroller = scroller(&mut scene, ScrollAxis::Vertical);
        let sticky = scene.add(
            scroller,
            Style {
                position: PositionMode::Sticky,
                sticky_edges: EdgeSet::of(&[Edge::Top]),
                clipping: clipped,
                ..sized(px(100.0), px(100.0))
            },
        );
        let item = scene.add(sticky, Style { each_group: Some(7), ..sized(px(50.0), px(40.0)) });
        let child = scene.add(item, sized(px(20.0), px(20.0)));
        scene.add(scroller, sized(px(100.0), px(1000.0)));
        let mut full = FullLayout::new();
        for offset in [600.0, 300.0, 0.0, 700.0] {
            scene.style(scroller).scroll.as_mut().unwrap().offset = Some(Point::new(0.0, offset));
            scene.run();
            let tree = full.run(&mut scene);
            full.assert_visible(&scene, &tree, child, scroller);
            assert!(!scene.layout.node(item).unwrap().culled);
        }
    }
}
