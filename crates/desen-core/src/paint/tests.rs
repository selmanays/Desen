use desen_frame::{
    Blend, BorderStyle, Command, Frame, IDENTITY as FRAME_IDENTITY, Layer, Part, PartKind, Point, Rect,
    RectPart, Resource, Rgba8, Size,
};

use super::*;

const RED: Rgba8 = Rgba8::new(255, 0, 0, 255);
const BLUE: Rgba8 = Rgba8::new(0, 0, 255, 255);
const GREEN: Rgba8 = Rgba8::new(0, 255, 0, 255);

/// Every glyph is a half-em wide box standing on the baseline.
#[derive(Default)]
struct Boxes {
    asked: Vec<(u32, u32)>,
}

impl GlyphSource for Boxes {
    fn outline(&mut self, face: u32, glyph: u32) -> GlyphOutline {
        self.asked.push((face, glyph));
        let p = |x: f32, y: f32| Point { x, y };
        GlyphOutline {
            commands: vec![
                Command::Move(p(0.0, -0.7)),
                Command::Line(p(0.5, -0.7)),
                Command::Line(p(0.5, 0.0)),
                Command::Line(p(0.0, 0.0)),
                Command::Close,
            ],
            color_layers: None,
        }
    }
}

fn window(width: u32, height: u32, density: f64) -> Window {
    Window { size: Size { width, height }, density }
}

fn r(x: f64, y: f64, w: f64, h: f64) -> Rect64 {
    Rect64::new(x, y, w, h)
}

fn filled(key: u64, rect: Rect64, color: Rgba8) -> Node<'static> {
    Node { fill_color: Some(color), ..Node::new(key, rect) }
}

fn border(width: f64, placement: BorderPlacement) -> Border {
    Border { widths: Sides::all(width), paint: Paint::Solid(BLUE), style: BorderStyle::Solid, placement }
}

fn build(builder: &mut FrameBuilder, tree: &PaintTree, w: Window) -> Option<Frame> {
    builder.build(tree, w, &mut Boxes::default())
}

fn rect_part(part: &Part) -> &RectPart {
    match &part.kind {
        PartKind::Rect(rect) => rect,
        other => panic!("expected a rect part, got {other:?}"),
    }
}

fn layer_part(part: &Part) -> &Layer {
    match &part.kind {
        PartKind::Layer(layer) => layer,
        other => panic!("expected a layer part, got {other:?}"),
    }
}

fn kinds(layer: &Layer) -> Vec<&'static str> {
    layer
        .parts
        .iter()
        .map(|p| match p.kind {
            PartKind::Rect(_) => "rect",
            PartKind::Text(_) => "text",
            PartKind::Image(_) => "image",
            PartKind::Path(_) => "path",
            PartKind::Layer(_) => "layer",
        })
        .collect()
}

fn frect(x: f32, y: f32, w: f32, h: f32) -> Rect {
    Rect::new(x, y, w, h)
}

// ---- structure ----

#[test]
fn a_filled_box_is_one_rect_part_under_the_density_scaled_root() {
    let mut tree = PaintTree::new();
    tree.push(None, filled(1, r(10.0, 20.0, 100.0, 50.0), RED)).unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(400, 300, 2.0)).unwrap();
    assert_eq!(frame.size, Size { width: 400, height: 300 });
    assert_eq!(frame.root.transform, [2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1.0]);
    assert_eq!(kinds(&frame.root), ["rect"]);
    let rect = rect_part(&frame.root.parts[0]);
    assert_eq!(rect.bounds, frect(10.0, 20.0, 100.0, 50.0));
    assert_eq!(rect.fill, Some(desen_frame::Paint::Solid(RED)));
    assert_eq!(rect.borders, desen_frame::Borders::none());
    assert_eq!(frame.damage, vec![frect(0.0, 0.0, 400.0, 300.0)]);
    assert!(frame.resources.add.is_empty() && frame.resources.remove.is_empty());
}

#[test]
fn a_thing_paints_fill_content_children_then_its_border() {
    let glyphs = [Glyph { face: 0, glyph: 5, x: 4.0, mirrored: false, dy: 0.0 }];
    let runs = [TextRun {
        size: 10.0,
        baseline: 12.0,
        paint: Paint::Solid(RED),
        stroke: None,
        glyphs: &glyphs,
        decorations: &[],
    }];
    let shadows = [Shadow { x: 0.0, y: 2.0, blur: 4.0, spread: 0.0, color: RED, inset: false }];
    let mut tree = PaintTree::new();
    let parent = tree
        .push(
            None,
            Node {
                border: Some(border(1.0, BorderPlacement::Inside)),
                shadows: &shadows,
                text: Some(Text { runs: &runs, ..Text::default() }),
                ..filled(1, r(0.0, 0.0, 100.0, 100.0), GREEN)
            },
        )
        .unwrap();
    tree.push(Some(parent), filled(2, r(10.0, 10.0, 20.0, 20.0), BLUE)).unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(100, 100, 1.0)).unwrap();
    assert_eq!(kinds(&frame.root), ["rect", "text", "rect", "rect"]);
    let fill = rect_part(&frame.root.parts[0]);
    assert_eq!(fill.shadows.len(), 1);
    assert_eq!(fill.borders, desen_frame::Borders::none());
    let child = rect_part(&frame.root.parts[2]);
    assert_eq!(child.bounds, frect(10.0, 10.0, 20.0, 20.0));
    let edge = rect_part(&frame.root.parts[3]);
    assert_eq!(edge.bounds, frect(0.0, 0.0, 100.0, 100.0));
    assert_eq!(edge.fill, None);
    assert_eq!(edge.borders.top.width, 1.0);
}

#[test]
fn a_childless_box_carries_its_inside_border_on_the_fill_part() {
    let mut tree = PaintTree::new();
    tree.push(
        None,
        Node {
            border: Some(border(2.0, BorderPlacement::Inside)),
            ..filled(1, r(0.0, 0.0, 10.0, 10.0), RED)
        },
    )
    .unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(20, 20, 1.0)).unwrap();
    assert_eq!(kinds(&frame.root), ["rect"]);
    let part = rect_part(&frame.root.parts[0]);
    assert_eq!(part.fill, Some(desen_frame::Paint::Solid(RED)));
    assert_eq!(part.borders.left.width, 2.0);
    assert_eq!(part.borders.left.paint, desen_frame::Paint::Solid(BLUE));
}

#[test]
fn center_and_outside_borders_are_bands_around_the_box() {
    let band = |placement: BorderPlacement, radius: f64| {
        let mut tree = PaintTree::new();
        tree.push(
            None,
            Node {
                border: Some(border(2.0, placement)),
                radii: [radius; 4],
                ..Node::new(1, r(10.0, 10.0, 20.0, 20.0))
            },
        )
        .unwrap();
        let frame = build(&mut FrameBuilder::new(), &tree, window(50, 50, 1.0)).unwrap();
        assert_eq!(kinds(&frame.root), ["rect"]);
        rect_part(&frame.root.parts[0]).clone()
    };
    let center = band(BorderPlacement::Center, 4.0);
    assert_eq!(center.bounds, frect(9.0, 9.0, 22.0, 22.0));
    assert_eq!(center.borders.bottom.width, 2.0);
    assert_eq!(center.radii[0], Point { x: 5.0, y: 5.0 });
    let outside = band(BorderPlacement::Outside, 4.0);
    assert_eq!(outside.bounds, frect(8.0, 8.0, 24.0, 24.0));
    assert_eq!(outside.radii[2], Point { x: 6.0, y: 6.0 });
    let square = band(BorderPlacement::Outside, 0.0);
    assert_eq!(square.radii, desen_frame::NO_RADII);
}

#[test]
fn clipping_wraps_content_and_children_but_not_shadows_or_border() {
    let shadows = [Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 3.0, color: BLUE, inset: false }];
    let mut tree = PaintTree::new();
    let parent = tree
        .push(
            None,
            Node {
                clipping: true,
                radii: [8.0; 4],
                shadows: &shadows,
                border: Some(border(1.0, BorderPlacement::Inside)),
                ..filled(1, r(10.0, 10.0, 50.0, 50.0), GREEN)
            },
        )
        .unwrap();
    tree.push(Some(parent), filled(2, r(-5.0, -5.0, 100.0, 20.0), RED)).unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(100, 100, 1.0)).unwrap();
    assert_eq!(kinds(&frame.root), ["rect", "layer", "rect"]);
    assert_eq!(rect_part(&frame.root.parts[0]).shadows.len(), 1);
    let clip = layer_part(&frame.root.parts[1]);
    assert_eq!(clip.transform, FRAME_IDENTITY);
    let c = clip.clip.unwrap();
    assert_eq!(c.rect, frect(10.0, 10.0, 50.0, 50.0));
    assert_eq!(c.radii[1], Point { x: 8.0, y: 8.0 });
    assert_eq!(rect_part(&clip.parts[0]).bounds, frect(5.0, 5.0, 100.0, 20.0));
    assert!(rect_part(&frame.root.parts[2]).fill.is_none());
}

#[test]
fn effects_give_a_thing_its_own_layer_around_all_its_parts() {
    let filters = [Filter { kind: desen_frame::FilterKind::Grayscale, amount: 1.0 }];
    let mut tree = PaintTree::new();
    tree.push(
        None,
        Node {
            opacity: 0.5,
            blend: Blend::Multiply,
            filters: &filters,
            blur: 2.0,
            ..filled(1, r(0.0, 0.0, 10.0, 10.0), RED)
        },
    )
    .unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(20, 20, 1.0)).unwrap();
    assert_eq!(kinds(&frame.root), ["layer"]);
    let layer = layer_part(&frame.root.parts[0]);
    assert_eq!((layer.opacity, layer.blend, layer.blur), (0.5, Blend::Multiply, 2.0));
    assert_eq!(layer.filters.len(), 1);
    assert_eq!(kinds(layer), ["rect"]);
}

#[test]
fn a_backdrop_fills_the_box_shape() {
    let mut tree = PaintTree::new();
    tree.push(
        None,
        Node {
            backdrop: Some(Backdrop { blur: 20.0, saturation: 1.8 }),
            radii: [4.0; 4],
            ..Node::new(1, r(5.0, 5.0, 30.0, 20.0))
        },
    )
    .unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(50, 50, 1.0)).unwrap();
    let layer = layer_part(&frame.root.parts[0]);
    let backdrop = layer.backdrop.unwrap();
    assert_eq!(backdrop.rect, frect(5.0, 5.0, 30.0, 20.0));
    assert_eq!((backdrop.blur, backdrop.saturation), (20.0, 1.8));
    assert!(layer.parts.is_empty());
}

#[test]
fn a_transformed_thing_paints_in_its_own_local_space() {
    let mut tree = PaintTree::new();
    let parent = tree
        .push(
            None,
            Node {
                transform: Some([2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1.0]),
                ..filled(1, r(10.0, 10.0, 20.0, 20.0), RED)
            },
        )
        .unwrap();
    tree.push(Some(parent), filled(2, r(5.0, 5.0, 4.0, 4.0), BLUE)).unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(100, 100, 1.0)).unwrap();
    let layer = layer_part(&frame.root.parts[0]);
    assert_eq!(layer.transform, [2.0, 0.0, 10.0, 0.0, 2.0, 10.0, 0.0, 0.0, 1.0]);
    assert_eq!(rect_part(&layer.parts[0]).bounds, frect(0.0, 0.0, 20.0, 20.0));
    assert_eq!(rect_part(&layer.parts[1]).bounds, frect(5.0, 5.0, 4.0, 4.0));
}

#[test]
fn text_parts_carry_glyph_resources_and_editing_marks_in_order() {
    let glyphs = [
        Glyph { face: 3, glyph: 7, x: 2.0, mirrored: false, dy: 0.0 },
        Glyph { face: 3, glyph: 8, x: 8.0, mirrored: false, dy: 0.0 },
    ];
    let decorations = [Decoration { x: 2.0, width: 12.0, offset: 1.0, thickness: 1.0, color: RED }];
    let runs = [TextRun {
        size: 12.0,
        baseline: 10.0,
        paint: Paint::Solid(RED),
        stroke: None,
        glyphs: &glyphs,
        decorations: &decorations,
    }];
    let backgrounds = [Highlight { rect: r(0.0, 0.0, 20.0, 14.0), color: GREEN }];
    let selection = [r(2.0, 0.0, 6.0, 14.0)];
    let text = Text {
        clip: Some(r(0.0, 0.0, 30.0, 14.0)),
        backgrounds: &backgrounds,
        selection: &selection,
        selection_color: BLUE,
        touch_handles: [None; 2],
        touch_carets: [None; 2],
        runs: &runs,
        caret: Some(Highlight { rect: r(14.0, 0.0, 2.0, 14.0), color: RED }),
    };
    let mut tree = PaintTree::new();
    tree.push(None, Node { text: Some(text), ..Node::new(1, r(100.0, 50.0, 40.0, 20.0)) }).unwrap();
    let mut source = Boxes::default();
    let frame = FrameBuilder::new().build(&tree, window(200, 100, 1.0), &mut source).unwrap();
    assert_eq!(source.asked, [(3, 7), (3, 8)]);
    let clip = layer_part(&frame.root.parts[0]);
    assert_eq!(clip.clip.unwrap().rect, frect(100.0, 50.0, 30.0, 14.0));
    assert_eq!(kinds(clip), ["rect", "rect", "text", "path", "rect"]);
    let PartKind::Text(run) = &clip.parts[2].kind else { panic!() };
    let ids: Vec<u64> = frame.resources.add.iter().map(Resource::id).collect();
    assert_eq!(run.glyphs.iter().map(|g| g.glyph).collect::<Vec<_>>(), ids);
    assert_eq!((run.glyphs[1].x, run.glyphs[1].y, run.size), (108.0, 60.0, 12.0));
    let PartKind::Path(line) = &clip.parts[3].kind else { panic!() };
    assert_eq!(line.commands[0], Command::Move(Point { x: 102.0, y: 61.0 }));
    assert_eq!(line.commands[2], Command::Line(Point { x: 114.0, y: 62.0 }));
    assert_eq!(rect_part(&clip.parts[4]).bounds, frect(114.0, 50.0, 2.0, 14.0));
}

#[test]
fn touch_selection_circles_follow_ancestor_borders_children_and_later_roots() {
    let tree_at = |x, visible| {
        let mut tree = PaintTree::new();
        let parent = tree
            .push(
                None,
                Node {
                    border: Some(border(1.0, BorderPlacement::Inside)),
                    ..filled(1, r(10.0, 10.0, 80.0, 32.0), GREEN)
                },
            )
            .unwrap();
        let owner = tree
            .push(
                Some(parent),
                Node {
                    text: Some(Text {
                        clip: Some(r(0.0, 0.0, 80.0, 20.0)),
                        touch_handles: if visible {
                            [
                                Some(Highlight { rect: r(x, 35.0, 12.0, 12.0), color: BLUE }),
                                Some(Highlight { rect: r(70.0, 35.0, 12.0, 12.0), color: BLUE }),
                            ]
                        } else {
                            [None; 2]
                        },
                        ..Text::default()
                    }),
                    ..Node::new(2, r(0.0, 0.0, 80.0, 30.0))
                },
            )
            .unwrap();
        tree.push(Some(owner), filled(3, r(25.0, 20.0, 40.0, 20.0), RED)).unwrap();
        tree.push(None, filled(4, r(40.0, 35.0, 42.0, 12.0), RED)).unwrap();
        tree
    };
    let mut builder = FrameBuilder::new();
    let w = window(100, 100, 1.0);
    let tree = tree_at(40.0, true);
    let first = build(&mut builder, &tree, w).unwrap();
    assert_eq!(kinds(&first.root), ["rect", "rect", "rect", "rect", "layer"]);
    let interaction = layer_part(&first.root.parts[4]);
    let circles = layer_part(&interaction.parts[0]);
    assert_eq!(circles.parts.len(), 2);
    for (part, x) in circles.parts.iter().zip([40.0, 70.0]) {
        let circle = rect_part(part);
        assert_eq!(circle.bounds, frect(x, 35.0, 12.0, 12.0));
        assert_eq!(circle.radii, [Point { x: 6.0, y: 6.0 }; 4]);
    }
    assert!(build(&mut builder, &tree, w).is_none());

    let moved = build(&mut builder, &tree_at(43.0, true), w).unwrap();
    let moved_interaction = layer_part(&moved.root.parts[4]);
    let moved_circles = layer_part(&moved_interaction.parts[0]);
    assert_eq!(interaction.id, moved_interaction.id);
    assert_eq!(circles.id, moved_circles.id);
    assert_eq!(circles.parts[0].id, moved_circles.parts[0].id);
    assert_eq!(circles.parts[1].id, moved_circles.parts[1].id);
    assert_eq!(moved.damage, [frect(40.0, 35.0, 15.0, 12.0)]);

    let hidden = build(&mut builder, &tree_at(43.0, false), w).unwrap();
    assert_eq!(kinds(&hidden.root), ["rect", "rect", "rect", "rect"]);
    assert_eq!(hidden.damage, [frect(43.0, 35.0, 12.0, 12.0), frect(70.0, 35.0, 12.0, 12.0)]);
}

#[test]
fn interaction_circles_replay_scene_clips_and_effects_without_repainting_the_backdrop() {
    let filters = [Filter { kind: desen_frame::FilterKind::Grayscale, amount: 0.5 }];
    let mut tree = PaintTree::new();
    let parent = tree
        .push(
            None,
            Node {
                transform: Some([2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1.0]),
                transform_in_motion: true,
                clipping: true,
                radii: [8.0; 4],
                opacity: 0.5,
                blur: 2.0,
                blend: Blend::Multiply,
                filters: &filters,
                backdrop: Some(Backdrop { blur: 3.0, saturation: 1.2 }),
                ..filled(1, r(10.0, 20.0, 100.0, 100.0), GREEN)
            },
        )
        .unwrap();
    tree.push(
        Some(parent),
        Node {
            clipping: true,
            radii: [3.0; 4],
            opacity: 0.75,
            blend: Blend::Screen,
            text: Some(Text {
                clip: Some(r(0.0, 0.0, 10.0, 5.0)),
                touch_handles: [
                    Some(Highlight { rect: r(25.0, 35.0, 12.0, 12.0), color: BLUE }),
                    Some(Highlight { rect: r(65.0, 35.0, 12.0, 12.0), color: BLUE }),
                ],
                touch_carets: [
                    Some(Highlight { rect: r(2.0, 1.0, 2.0, 8.0), color: BLUE }),
                    Some(Highlight { rect: r(8.0, 1.0, 2.0, 8.0), color: BLUE }),
                ],
                ..Text::default()
            }),
            ..Node::new(2, r(5.0, 5.0, 40.0, 20.0))
        },
    )
    .unwrap();
    tree.push(None, filled(3, r(0.0, 0.0, 100.0, 100.0), RED)).unwrap();

    for density in [1.0, 2.0, 3.0] {
        let frame = build(&mut FrameBuilder::new(), &tree, window(600, 600, density)).unwrap();
        assert_eq!(kinds(&frame.root), ["layer", "rect", "layer"]);
        assert!(layer_part(&frame.root.parts[0]).backdrop.is_some());
        let interaction = layer_part(&frame.root.parts[2]);
        let effect = layer_part(&interaction.parts[0]);
        assert_eq!((effect.opacity, effect.blend, effect.blur), (0.5, Blend::Multiply, 2.0));
        assert_eq!(
            effect.filters,
            [desen_frame::Filter { kind: desen_frame::FilterKind::Grayscale, amount: 0.5 }]
        );
        let parent_clip = layer_part(&effect.parts[0]);
        assert_eq!(parent_clip.clip.unwrap().rect, frect(0.0, 0.0, 100.0, 100.0));
        assert_eq!(parent_clip.clip.unwrap().radii, [Point { x: 8.0, y: 8.0 }; 4]);
        let owner_effect = layer_part(&parent_clip.parts[0]);
        assert_eq!((owner_effect.opacity, owner_effect.blend), (0.75, Blend::Screen));
        let owner_clip = layer_part(&owner_effect.parts[0]);
        assert_eq!(owner_clip.clip.unwrap().rect, frect(5.0, 5.0, 40.0, 20.0));
        assert_eq!(owner_clip.clip.unwrap().radii, [Point { x: 3.0, y: 3.0 }; 4]);
        let bars = layer_part(&owner_clip.parts[0]);
        assert_eq!(bars.clip.unwrap().rect, frect(5.0, 5.0, 10.0, 5.0));
        assert_eq!(rect_part(&bars.parts[0]).bounds, frect(7.0, 6.0, 2.0, 8.0));
        assert_eq!(rect_part(&bars.parts[1]).bounds, frect(13.0, 6.0, 2.0, 8.0));
        let mut bar_matrix = frame.root.transform.map(f64::from);
        for layer in [interaction, effect, parent_clip, owner_effect, owner_clip, bars] {
            assert!(layer.backdrop.is_none());
            bar_matrix = super::geom::multiply(&bar_matrix, &layer.transform.map(f64::from));
        }
        let normal_matrix = super::geom::multiply(
            &frame.root.transform.map(f64::from),
            &layer_part(&frame.root.parts[0]).transform.map(f64::from),
        );
        assert_eq!(bar_matrix[0], 2.0 * density, "bar geometry keeps the owner's scale");
        assert_eq!(bar_matrix[4], 2.0 * density);
        assert_eq!(bar_matrix, normal_matrix);
        let circles = layer_part(&owner_clip.parts[1]);
        let mut matrix = frame.root.transform.map(f64::from);
        for layer in [interaction, effect, parent_clip, owner_effect, owner_clip, circles] {
            assert!(layer.backdrop.is_none(), "a helper cannot repaint an authored backdrop");
            matrix = super::geom::multiply(&matrix, &layer.transform.map(f64::from));
        }
        assert_eq!(matrix, [density, 0.0, 0.0, 0.0, density, 0.0, 0.0, 0.0, 1.0]);
        assert_eq!(rect_part(&circles.parts[0]).bounds, frect(25.0, 35.0, 12.0, 12.0));
        assert_eq!(rect_part(&circles.parts[1]).bounds, frect(65.0, 35.0, 12.0, 12.0));
        assert!(circles.clip.is_none(), "the text content clip must not cut the circles");
    }
}

// ---- scrolling ----

fn scroller(offset: Point64, zoom: f64) -> Node<'static> {
    Node { scroll: Some(Scroll { offset, zoom }), ..filled(1, r(10.0, 20.0, 100.0, 100.0), GREEN) }
}

#[test]
fn a_scroller_clips_and_scrolls_its_content_with_scrollbars_on_top() {
    let bars = Scrollbars {
        vertical: Some(ScrollbarAxis { content: 400.0, visible: 100.0, offset: 50.0, opacity: 0.5 }),
        horizontal: None,
        thickness: 6.0,
        color: Rgba8::new(128, 128, 128, 200),
        vertical_on_left: false,
    };
    let mut tree = PaintTree::new();
    let s = tree
        .push(
            None,
            Node {
                scrollbars: Some(bars),
                border: Some(border(1.0, BorderPlacement::Inside)),
                ..scroller(Point64::new(0.0, 50.0), 1.0)
            },
        )
        .unwrap();
    tree.push(Some(s), filled(2, r(0.0, 0.0, 100.0, 400.0), RED)).unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(200, 200, 1.0)).unwrap();
    assert_eq!(kinds(&frame.root), ["rect", "layer", "rect"]);
    let clip = layer_part(&frame.root.parts[1]);
    assert_eq!(clip.clip.unwrap().rect, frect(10.0, 20.0, 100.0, 100.0));
    assert_eq!(kinds(clip), ["layer", "rect"]);
    let content = layer_part(&clip.parts[0]);
    assert_eq!(content.transform, [1.0, 0.0, 10.0, 0.0, 1.0, -30.0, 0.0, 0.0, 1.0]);
    assert_eq!(rect_part(&content.parts[0]).bounds, frect(0.0, 0.0, 100.0, 400.0));
    let thumb = rect_part(&clip.parts[1]);
    // Track 22..118 in the window: a quarter of it long, a sixth of the free run down.
    assert_eq!(thumb.bounds, frect(102.0, 34.0, 6.0, 24.0));
    assert_eq!(thumb.fill, Some(desen_frame::Paint::Solid(Rgba8::new(128, 128, 128, 100))));
    assert_eq!(thumb.radii[0], Point { x: 3.0, y: 3.0 });
}

#[test]
fn a_scrollers_absolute_children_sit_between_scroll_layers() {
    let mut tree = PaintTree::new();
    let s = tree.push(None, scroller(Point64::new(0.0, 10.0), 2.0)).unwrap();
    tree.push(Some(s), filled(2, r(0.0, 0.0, 10.0, 10.0), RED)).unwrap();
    tree.push(Some(s), Node { unscrolled: true, ..filled(3, r(5.0, 5.0, 10.0, 10.0), BLUE) }).unwrap();
    tree.push(Some(s), filled(4, r(0.0, 20.0, 10.0, 10.0), RED)).unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(200, 200, 1.0)).unwrap();
    let clip = layer_part(&frame.root.parts[1]);
    assert_eq!(kinds(clip), ["layer", "rect", "layer"]);
    let (first, second) = (layer_part(&clip.parts[0]), layer_part(&clip.parts[2]));
    assert_ne!(first.id, second.id);
    let zoomed = [2.0, 0.0, 10.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1.0];
    assert_eq!((first.transform, second.transform), (zoomed, zoomed));
    assert_eq!(rect_part(&clip.parts[1]).bounds, frect(15.0, 25.0, 10.0, 10.0));
    assert_eq!(rect_part(&second.parts[0]).bounds, frect(0.0, 20.0, 10.0, 10.0));
}

// ---- snapping ----

#[test]
fn rect_edges_snap_to_device_pixels_with_halves_up() {
    let mut tree = PaintTree::new();
    tree.push(None, filled(1, r(10.5, 3.2, 20.2, 4.49), RED)).unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(100, 100, 1.0)).unwrap();
    // x: 10.5 → 11, 30.7 → 31; y: 3.2 → 3, 7.69 → 8.
    assert_eq!(rect_part(&frame.root.parts[0]).bounds, frect(11.0, 3.0, 20.0, 5.0));
}

#[test]
fn snapping_at_density_two_uses_half_pixels_and_whole_device_border_widths() {
    let mut tree = PaintTree::new();
    tree.push(
        None,
        Node {
            border: Some(Border {
                widths: Sides { top: 0.3, right: 1.3, bottom: 0.0, left: 0.8 },
                ..border(0.0, BorderPlacement::Inside)
            }),
            ..filled(1, r(10.3, 0.2, 10.0, 10.0), RED)
        },
    )
    .unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(100, 100, 2.0)).unwrap();
    let part = rect_part(&frame.root.parts[0]);
    // 20.6 → 21 and 40.6 → 41 device px; 0.4 → 0 and 20.4 → 20.
    assert_eq!(part.bounds, frect(10.5, 0.0, 10.0, 10.0));
    let widths = (
        part.borders.top.width,
        part.borders.right.width,
        part.borders.bottom.width,
        part.borders.left.width,
    );
    assert_eq!(widths, (0.5, 1.5, 0.0, 1.0));
}

#[test]
fn a_zoomed_scroller_snaps_in_device_space() {
    let mut tree = PaintTree::new();
    let s = tree.push(None, scroller(Point64::default(), 1.5)).unwrap();
    tree.push(Some(s), filled(2, r(3.2, 1.0, 10.0, 10.0), RED)).unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(300, 300, 2.0)).unwrap();
    let clip = layer_part(&frame.root.parts[1]);
    let content = layer_part(&clip.parts[0]);
    assert_eq!(content.transform, [1.5, 0.0, 10.0, 0.0, 1.5, 20.0, 0.0, 0.0, 1.0]);
    // Device = 3 × world + (20, 40); edges 29.6 → 30, 59.6 → 60, 43 and 73 stay.
    let b = rect_part(&content.parts[0]).bounds;
    let device = |v: f32, t: f64| v as f64 * 3.0 + t;
    assert!((device(b.x, 20.0) - 30.0).abs() < 1e-4);
    assert!((device(b.x + b.width, 20.0) - 60.0).abs() < 1e-4);
    assert_eq!((b.y, b.height), (1.0, 10.0));
}

#[test]
fn rotation_non_uniform_scale_and_motion_turn_snapping_off() {
    let unsnapped = |transform: Matrix, in_motion: bool| {
        let mut tree = PaintTree::new();
        let t = tree
            .push(
                None,
                Node {
                    transform: Some(transform),
                    transform_in_motion: in_motion,
                    ..Node::new(1, r(0.0, 0.0, 50.0, 50.0))
                },
            )
            .unwrap();
        tree.push(Some(t), filled(2, r(1.3, 2.7, 10.0, 10.0), RED)).unwrap();
        let frame = build(&mut FrameBuilder::new(), &tree, window(100, 100, 1.0)).unwrap();
        rect_part(&layer_part(&frame.root.parts[0]).parts[0]).bounds
    };
    let exact = frect(1.3, 2.7, 10.0, 10.0);
    assert_eq!(unsnapped([0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0], false), exact);
    assert_eq!(unsnapped([2.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], false), exact);
    assert_eq!(unsnapped([1.0, 0.0, 5.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], true), exact);
    // A plain translation with no motion snaps.
    assert_eq!(unsnapped([1.0, 0.0, 5.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0], false), frect(1.0, 3.0, 10.0, 10.0));
}

#[test]
fn baselines_snap_vertically_and_glyph_x_stays() {
    let glyphs = [Glyph { face: 0, glyph: 1, x: 1.3, mirrored: false, dy: 0.25 }];
    let runs = [TextRun {
        size: 10.0,
        baseline: 10.3,
        paint: Paint::Solid(RED),
        stroke: None,
        glyphs: &glyphs,
        decorations: &[],
    }];
    let mut tree = PaintTree::new();
    tree.push(
        None,
        Node { text: Some(Text { runs: &runs, ..Text::default() }), ..Node::new(1, r(0.0, 0.0, 50.0, 20.0)) },
    )
    .unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(100, 100, 2.0)).unwrap();
    let PartKind::Text(run) = &frame.root.parts[0].kind else { panic!() };
    // 20.6 device px → 21 → 10.5, plus the glyph's own offset.
    assert_eq!((run.glyphs[0].x, run.glyphs[0].y), (1.3, 10.75));
}

// ---- ids, damage and frames over time ----

#[test]
fn an_unchanged_tree_produces_no_frame() {
    let mut tree = PaintTree::new();
    tree.push(None, filled(1, r(0.0, 0.0, 10.0, 10.0), RED)).unwrap();
    let mut builder = FrameBuilder::new();
    assert!(build(&mut builder, &tree, window(50, 50, 1.0)).is_some());
    assert!(build(&mut builder, &tree, window(50, 50, 1.0)).is_none());
}

#[test]
fn a_colour_change_damages_the_part_and_keeps_its_id() {
    let mut builder = FrameBuilder::new();
    let mut tree = PaintTree::new();
    tree.push(None, filled(1, r(10.0, 10.0, 20.0, 5.0), RED)).unwrap();
    tree.push(None, filled(2, r(40.0, 40.0, 5.0, 5.0), RED)).unwrap();
    let first = build(&mut builder, &tree, window(100, 100, 2.0)).unwrap();
    tree.clear();
    tree.push(None, filled(1, r(10.0, 10.0, 20.0, 5.0), BLUE)).unwrap();
    tree.push(None, filled(2, r(40.0, 40.0, 5.0, 5.0), RED)).unwrap();
    let second = build(&mut builder, &tree, window(100, 100, 2.0)).unwrap();
    assert_eq!(first.root.id, second.root.id);
    assert_eq!(first.root.parts[0].id, second.root.parts[0].id);
    assert_eq!(second.damage, vec![frect(20.0, 20.0, 40.0, 10.0)]);
}

#[test]
fn a_move_damages_the_old_and_new_bounds() {
    let mut builder = FrameBuilder::new();
    let mut tree = PaintTree::new();
    tree.push(None, filled(1, r(0.0, 0.0, 10.0, 10.0), RED)).unwrap();
    build(&mut builder, &tree, window(100, 100, 1.0)).unwrap();
    tree.clear();
    tree.push(None, filled(1, r(50.0, 0.0, 10.0, 10.0), RED)).unwrap();
    let frame = build(&mut builder, &tree, window(100, 100, 1.0)).unwrap();
    let mut damage = frame.damage.clone();
    damage.sort_by(|a, b| a.x.total_cmp(&b.x));
    assert_eq!(damage, vec![frect(0.0, 0.0, 10.0, 10.0), frect(50.0, 0.0, 10.0, 10.0)]);
}

#[test]
fn shadows_and_layer_changes_widen_damage() {
    let shadows = [Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 4.0, color: BLUE, inset: false }];
    let mut builder = FrameBuilder::new();
    let mut tree = PaintTree::new();
    let parent =
        tree.push(None, Node { shadows: &shadows, ..filled(1, r(20.0, 20.0, 10.0, 10.0), RED) }).unwrap();
    tree.push(Some(parent), filled(2, r(0.0, 0.0, 30.0, 2.0), RED)).unwrap();
    build(&mut builder, &tree, window(100, 100, 1.0)).unwrap();
    tree.clear();
    let parent = tree
        .push(None, Node { shadows: &shadows, opacity: 0.5, ..filled(1, r(20.0, 20.0, 10.0, 10.0), RED) })
        .unwrap();
    tree.push(Some(parent), filled(2, r(0.0, 0.0, 30.0, 2.0), RED)).unwrap();
    let frame = build(&mut builder, &tree, window(100, 100, 1.0)).unwrap();
    // The spread reaches 4 px out; the child reaches to x = 50.
    assert_eq!(frame.damage, vec![frect(16.0, 16.0, 34.0, 18.0)]);
}

#[test]
fn a_paint_order_change_damages_the_moved_part() {
    let mut builder = FrameBuilder::new();
    let mut tree = PaintTree::new();
    tree.push(None, filled(1, r(0.0, 0.0, 10.0, 10.0), RED)).unwrap();
    tree.push(None, filled(2, r(5.0, 5.0, 10.0, 10.0), BLUE)).unwrap();
    tree.push(None, filled(3, r(50.0, 50.0, 10.0, 10.0), GREEN)).unwrap();
    build(&mut builder, &tree, window(100, 100, 1.0)).unwrap();
    tree.clear();
    tree.push(None, filled(2, r(5.0, 5.0, 10.0, 10.0), BLUE)).unwrap();
    tree.push(None, filled(1, r(0.0, 0.0, 10.0, 10.0), RED)).unwrap();
    tree.push(None, filled(3, r(50.0, 50.0, 10.0, 10.0), GREEN)).unwrap();
    let frame = build(&mut builder, &tree, window(100, 100, 1.0)).unwrap();
    assert_eq!(frame.damage.len(), 1);
    let d = frame.damage[0];
    assert!(d.x + d.width <= 15.0 && d.y + d.height <= 15.0, "{d:?}");
}

#[test]
fn a_size_change_damages_the_whole_window() {
    let mut builder = FrameBuilder::new();
    let mut tree = PaintTree::new();
    tree.push(None, filled(1, r(0.0, 0.0, 10.0, 10.0), RED)).unwrap();
    build(&mut builder, &tree, window(100, 100, 1.0)).unwrap();
    let frame = build(&mut builder, &tree, window(120, 80, 1.0)).unwrap();
    assert_eq!(frame.damage, vec![frect(0.0, 0.0, 120.0, 80.0)]);
}

#[test]
fn ids_stay_while_mounted_and_are_new_after_a_remount() {
    let mut builder = FrameBuilder::new();
    let mut tree = PaintTree::new();
    tree.push(None, filled(7, r(0.0, 0.0, 10.0, 10.0), RED)).unwrap();
    let first = build(&mut builder, &tree, window(50, 50, 1.0)).unwrap();
    let id = first.root.parts[0].id;

    // Hidden for a frame but still mounted: the same id comes back.
    let empty = PaintTree::new();
    let hidden = build(&mut builder, &empty, window(50, 50, 1.0)).unwrap();
    assert!(hidden.root.parts.is_empty());
    assert_eq!(hidden.damage, vec![frect(0.0, 0.0, 10.0, 10.0)]);
    let shown = build(&mut builder, &tree, window(50, 50, 1.0)).unwrap();
    assert_eq!(shown.root.parts[0].id, id);

    // Unmounted and mounted again: new ids, never an old one.
    builder.release(7);
    let remounted = build(&mut builder, &tree, window(50, 50, 1.0)).unwrap();
    assert!(remounted.root.parts[0].id > id);
    assert_eq!(remounted.damage, vec![frect(0.0, 0.0, 10.0, 10.0)]);
}

#[test]
fn a_repeated_key_is_painted_once() {
    let mut tree = PaintTree::new();
    tree.push(None, filled(1, r(0.0, 0.0, 10.0, 10.0), RED)).unwrap();
    tree.push(None, filled(1, r(20.0, 0.0, 10.0, 10.0), BLUE)).unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(50, 50, 1.0)).unwrap();
    assert_eq!(frame.root.parts.len(), 1);
}

fn text_tree(tree: &mut PaintTree, glyph_ids: &[u32]) {
    let glyphs: Vec<Glyph> = glyph_ids
        .iter()
        .enumerate()
        .map(|(i, &g)| Glyph { face: 1, glyph: g, x: i as f64 * 6.0, mirrored: false, dy: 0.0 })
        .collect();
    let runs = [TextRun {
        size: 10.0,
        baseline: 10.0,
        paint: Paint::Solid(RED),
        stroke: None,
        glyphs: &glyphs,
        decorations: &[],
    }];
    tree.clear();
    tree.push(
        None,
        Node { text: Some(Text { runs: &runs, ..Text::default() }), ..Node::new(1, r(0.0, 0.0, 50.0, 20.0)) },
    )
    .unwrap();
}

#[test]
fn glyph_resources_are_added_once_and_removed_when_unused() {
    let mut builder = FrameBuilder::new();
    let mut source = Boxes::default();
    let mut tree = PaintTree::new();
    let size = window(100, 50, 1.0);

    text_tree(&mut tree, &[10, 11, 10]);
    let first = builder.build(&tree, size, &mut source).unwrap();
    assert_eq!(source.asked, [(1, 10), (1, 11)]);
    let added: Vec<u64> = first.resources.add.iter().map(Resource::id).collect();
    assert_eq!(added.len(), 2);
    let (a, b) = (added[0], added[1]);

    assert!(builder.build(&tree, size, &mut source).is_none());
    assert_eq!(source.asked.len(), 2);

    text_tree(&mut tree, &[11]);
    let second = builder.build(&tree, size, &mut source).unwrap();
    assert!(second.resources.add.is_empty());
    assert_eq!(second.resources.remove, [a]);

    text_tree(&mut tree, &[10, 11]);
    let third = builder.build(&tree, size, &mut source).unwrap();
    let readded: Vec<u64> = third.resources.add.iter().map(Resource::id).collect();
    assert_eq!(readded.len(), 1);
    assert!(readded[0] > b, "a released id is never reused");
    assert_eq!(source.asked.last(), Some(&(1, 10)));
}

#[test]
fn damage_behind_a_backdrop_reaches_it() {
    let mut builder = FrameBuilder::new();
    let glass = || Node {
        backdrop: Some(Backdrop { blur: 10.0, saturation: 1.0 }),
        ..Node::new(9, r(40.0, 40.0, 20.0, 20.0))
    };
    let mut tree = PaintTree::new();
    tree.push(None, filled(1, r(30.0, 45.0, 5.0, 5.0), RED)).unwrap();
    tree.push(None, glass()).unwrap();
    build(&mut builder, &tree, window(100, 100, 1.0)).unwrap();
    tree.clear();
    tree.push(None, filled(1, r(30.0, 45.0, 5.0, 5.0), BLUE)).unwrap();
    tree.push(None, glass()).unwrap();
    let frame = build(&mut builder, &tree, window(100, 100, 1.0)).unwrap();
    // The changed part is outside the glass but within its blur's reach.
    let mut damage = frame.damage.clone();
    damage.sort_by(|a, b| a.x.total_cmp(&b.x));
    assert_eq!(damage, vec![frect(30.0, 45.0, 5.0, 5.0), frect(40.0, 40.0, 20.0, 20.0)]);
}

#[test]
fn a_gradient_takes_the_inset_shadows_and_the_border() {
    let shadows = [
        Shadow { x: 0.0, y: 1.0, blur: 2.0, spread: 0.0, color: RED, inset: false },
        Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 1.0, color: BLUE, inset: true },
    ];
    let gradient = Gradient {
        kind: GradientKind::Linear { from: Point64::new(0.0, 0.0), to: Point64::new(0.0, 10.0) },
        stops: vec![GradientStop { at: 0.0, color: RED }, GradientStop { at: 1.0, color: BLUE }],
    };
    let mut tree = PaintTree::new();
    tree.push(
        None,
        Node {
            shadows: &shadows,
            fill_gradient: Some(gradient),
            border: Some(border(1.0, BorderPlacement::Inside)),
            ..filled(1, r(20.0, 30.0, 10.0, 10.0), GREEN)
        },
    )
    .unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(100, 100, 1.0)).unwrap();
    assert_eq!(kinds(&frame.root), ["rect", "rect"]);
    let (color, gradient) = (rect_part(&frame.root.parts[0]), rect_part(&frame.root.parts[1]));
    assert_eq!(color.shadows.iter().map(|s| s.inset).collect::<Vec<_>>(), [false]);
    assert_eq!(color.borders, desen_frame::Borders::none());
    assert_eq!(gradient.shadows.iter().map(|s| s.inset).collect::<Vec<_>>(), [true]);
    assert_eq!(gradient.borders.top.width, 1.0);
    let Some(desen_frame::Paint::Gradient(g)) = &gradient.fill else { panic!() };
    // Gradient geometry moves from node-local px into the layer.
    let desen_frame::GradientKind::Linear { from, to } = g.kind else { panic!() };
    assert_eq!((from, to), (Point { x: 20.0, y: 30.0 }, Point { x: 20.0, y: 40.0 }));
}

#[test]
fn decorations_move_with_their_snapped_baseline_and_strokes_ride_on_text() {
    let glyphs = [Glyph { face: 0, glyph: 1, x: 0.0, mirrored: false, dy: 0.0 }];
    let decorations = [Decoration { x: 0.0, width: 10.0, offset: 1.5, thickness: 1.0, color: RED }];
    let runs = [TextRun {
        size: 10.0,
        baseline: 10.4,
        paint: Paint::Solid(RED),
        stroke: Some(TextStroke { paint: Paint::Solid(BLUE), width: 0.5 }),
        glyphs: &glyphs,
        decorations: &decorations,
    }];
    let mut tree = PaintTree::new();
    tree.push(
        None,
        Node { text: Some(Text { runs: &runs, ..Text::default() }), ..Node::new(1, r(0.0, 0.0, 50.0, 20.0)) },
    )
    .unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(100, 100, 1.0)).unwrap();
    let PartKind::Text(run) = &frame.root.parts[0].kind else { panic!() };
    assert_eq!(run.glyphs[0].y, 10.0);
    assert_eq!(
        run.stroke,
        Some(desen_frame::TextStroke { paint: desen_frame::Paint::Solid(BLUE), width: 0.5 })
    );
    let PartKind::Path(line) = &frame.root.parts[1].kind else { panic!() };
    assert_eq!(line.commands[0], Command::Move(Point { x: 0.0, y: 11.5 }));
}

#[test]
fn a_transform_in_motion_keeps_its_layer_at_the_identity() {
    let mut tree = PaintTree::new();
    tree.push(
        None,
        Node {
            transform: Some(IDENTITY),
            transform_in_motion: true,
            ..filled(1, r(0.3, 0.0, 5.0, 5.0), RED)
        },
    )
    .unwrap();
    let frame = build(&mut FrameBuilder::new(), &tree, window(20, 20, 1.0)).unwrap();
    let layer = layer_part(&frame.root.parts[0]);
    assert_eq!(layer.transform, [1.0, 0.0, 0.3, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0]);
    assert_eq!(rect_part(&layer.parts[0]).bounds, frect(0.0, 0.0, 5.0, 5.0));
}

/// SplitMix64, for reproducible random trees.
struct Random(u64);

impl Random {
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
            2 => -1e30,
            3 => -3.5,
            _ => (self.below(20_000) as f64 - 5_000.0) / 37.0,
        }
    }
}

fn random_tree(random: &mut Random, tree: &mut PaintTree) {
    tree.clear();
    let shadows = [Shadow { x: 1.0, y: 2.0, blur: 3.0, spread: -1.0, color: RED, inset: false }];
    let glyphs = [
        Glyph { face: 0, glyph: 1, x: 0.0, mirrored: false, dy: 0.0 },
        Glyph { face: 1, glyph: 2, x: 5.0, mirrored: false, dy: 1.0 },
    ];
    let runs = [TextRun {
        size: 12.0,
        baseline: 9.0,
        paint: Paint::Solid(RED),
        stroke: None,
        glyphs: &glyphs,
        decorations: &[],
    }];
    let mut ids: Vec<NodeId> = Vec::new();
    for key in 0..40 {
        let parent = if ids.is_empty() || random.below(5) == 0 {
            None
        } else {
            Some(ids[random.below(ids.len() as u64) as usize])
        };
        let mut node = filled(
            key % 37,
            r(random.number(), random.number(), random.number(), random.number()),
            Rgba8::new(key as u8, 0, 0, 255),
        );
        node.unscrolled = random.below(3) == 0;
        node.clipping = random.below(4) == 0;
        node.radii = [random.number(); 4];
        node.opacity = if random.below(4) == 0 { random.number() } else { 1.0 };
        if random.below(4) == 0 {
            node.shadows = &shadows;
        }
        if random.below(4) == 0 {
            node.border = Some(border(random.number(), BorderPlacement::Center));
        }
        if random.below(5) == 0 {
            let s = random.number();
            node.transform = Some([s, 0.0, random.number(), random.number(), s, 0.0, 0.0, 0.0, 1.0]);
        }
        if random.below(5) == 0 {
            node.scroll = Some(Scroll {
                offset: Point64::new(random.number(), random.number()),
                zoom: random.number(),
            });
            node.scrollbars = Some(Scrollbars {
                vertical: Some(ScrollbarAxis {
                    content: random.number(),
                    visible: random.number(),
                    offset: random.number(),
                    opacity: random.number(),
                }),
                horizontal: None,
                thickness: random.number(),
                color: RED,
                vertical_on_left: random.below(2) == 0,
            });
        }
        if random.below(4) == 0 {
            node.text = Some(Text { runs: &runs, clip: Some(r(0.0, 0.0, 5.0, 5.0)), ..Text::default() });
        }
        ids.push(tree.push(parent, node).unwrap());
    }
}

#[test]
fn random_trees_never_panic_and_repeat_to_no_frame() {
    let mut random = Random(7);
    let mut tree = PaintTree::new();
    let mut builder = FrameBuilder::new();
    let mut twin = FrameBuilder::new();
    for round in 0..50 {
        random_tree(&mut random, &mut tree);
        let density = [1.0, 2.0, 1.5, f64::NAN][round % 4];
        let frame = build(&mut builder, &tree, window(640, 480, density));
        // The same inputs give bit-identical frames on another instance.
        assert_eq!(frame, build(&mut twin, &tree, window(640, 480, density)));
        assert!(build(&mut builder, &tree, window(640, 480, density)).is_none());
        assert!(build(&mut twin, &tree, window(640, 480, density)).is_none());
        if let Some(frame) = frame {
            for rect in &frame.damage {
                assert!(
                    rect.x >= 0.0
                        && rect.y >= 0.0
                        && rect.x + rect.width <= 640.0
                        && rect.y + rect.height <= 480.0
                );
            }
        }
    }
}

// Public engine path: source archive -> runtime leaves -> paint -> Frame.
fn effect_frame(properties: &str) -> Frame {
    use crate::base::archive::{Archive, Entry};
    use crate::engine::{Engine, Reply, default_environment};
    use desen_frame::{Launch, Load, Message, MessageBody, Viewport};
    let source = format!(
        "page app\n\nthing app\n  structure.screen: true\n  geometry.size.width: 100\n  geometry.size.height: 40\n  appearance.fill.color: #FF0000\n{properties}"
    );
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes:
                b"desen 1\n\npackage test/effects\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n"
                    .to_vec(),
        },
        Entry { path: "pages/app.dsn".into(), bytes: source.into_bytes() },
    ])
    .unwrap()
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(result) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        panic!("load result")
    };
    assert!(result.ok, "{:#?}", result.diagnostics);
    let mut environment = default_environment();
    environment.viewport =
        Viewport { width: 400.0, height: 300.0, safe_area: environment.viewport.safe_area };
    environment.density = 1.0;
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment,
            storage: Vec::new(),
            deep_link: None,
            cursors: Vec::new(),
        }),
    });
    let Reply::Tick(out) = engine.send(Message { t: 3.0, body: MessageBody::Tick }) else {
        panic!("tick result")
    };
    assert!(out.diagnostics.is_empty(), "{:#?}", out.diagnostics);
    out.frame.unwrap()
}

fn effect_layers(root: &Layer) -> Vec<&Layer> {
    let mut result = Vec::new();
    let mut pending = vec![root];
    while let Some(layer) = pending.pop() {
        result.push(layer);
        for part in &layer.parts {
            if let PartKind::Layer(child) = &part.kind {
                pending.push(child);
            }
        }
    }
    result
}

#[test]
fn engine_filter_and_blend_properties_reach_the_frame() {
    let frame = effect_frame(
        "  appearance.effect.filter: [{ kind: invert, amount: 1 }, { kind: brightness, amount: 0.5 }]\n  appearance.effect.blend: multiply\n",
    );
    let layers = effect_layers(&frame.root);
    let layer =
        layers.iter().find(|l| !l.filters.is_empty()).expect("runtime filters must reach the renderer");
    assert_eq!(
        layer.filters,
        vec![
            desen_frame::Filter { kind: desen_frame::FilterKind::Invert, amount: 1.0 },
            desen_frame::Filter { kind: desen_frame::FilterKind::Brightness, amount: 0.5 }
        ]
    );
    assert_eq!(layer.blend, Blend::Multiply);
}

#[test]
fn engine_gradient_geometry_uses_its_authored_paint_box() {
    let frame = effect_frame(
        "  appearance.fill.gradient: { kind: linear, angle: 90deg, offset: 0.25, stops: [{ at: 0, color: #FF0000 }, { at: 1, color: #0000FF }] }\n",
    );
    let gradient = effect_layers(&frame.root)
        .iter()
        .flat_map(|l| &l.parts)
        .find_map(|part| match &part.kind {
            PartKind::Rect(rect) => match &rect.fill {
                Some(desen_frame::Paint::Gradient(g)) => Some(g.clone()),
                _ => None,
            },
            _ => None,
        })
        .expect("runtime gradient must reach the renderer");
    assert_eq!(gradient.stops.iter().map(|s| s.at).collect::<Vec<_>>(), vec![0.25, 1.25]);
    let desen_frame::GradientKind::Linear { from, to } = gradient.kind else { panic!("linear") };
    assert!((from.x - 0.0).abs() < 0.001 && (to.x - 100.0).abs() < 0.001);
    assert!((from.y - 20.0).abs() < 0.001 && (to.y - 20.0).abs() < 0.001);
}

#[test]
fn engine_shadow_and_blur_properties_reach_the_frame() {
    let frame = effect_frame(
        "  appearance.effect.shadow: [{ color: #0000FF, x: 2, y: 3, blur: 4, spread: 1 }]\n  appearance.effect.blur: 6\n",
    );
    let layers = effect_layers(&frame.root);
    assert!(layers.iter().any(|l| l.blur == 6.0), "runtime blur must reach the renderer");
    let shadows: Vec<_> = layers
        .iter()
        .flat_map(|l| &l.parts)
        .filter_map(|p| match &p.kind {
            PartKind::Rect(r) => Some(r.shadows.as_slice()),
            _ => None,
        })
        .flatten()
        .collect();
    assert!(shadows.iter().any(|s| s.color == BLUE
        && s.x == 2.0
        && s.y == 3.0
        && s.blur == 4.0
        && s.spread == 1.0));
}

#[test]
fn engine_material_uses_normative_backdrop_radius_and_saturation() {
    let frame = effect_frame("  appearance.fill.material: regular\n");
    let layers = effect_layers(&frame.root);
    let backdrop = layers.iter().find_map(|l| l.backdrop).expect("runtime material must reach the renderer");
    assert_eq!(backdrop.blur, 20.0);
    assert_eq!(backdrop.saturation, 1.8);
    assert_eq!(backdrop.rect.width, 100.0);
    assert_eq!(backdrop.rect.height, 40.0);
}

#[test]
fn engine_filter_source_produces_reference_cpu_pixels() {
    let frame = effect_frame("  appearance.effect.filter: [{ kind: invert, amount: 1 }]\n");
    let mut pixels = vec![0; frame.size.width as usize * frame.size.height as usize * 4];
    let report = desen_render_cpu::Renderer::new().render(&frame, &mut pixels).unwrap();
    assert_eq!(&pixels[..4], &[0, 255, 255, 255], "source red + invert must render cyan");
    assert!(!report.skipped.contains(desen_render_cpu::Skipped::FILTER));
    let last = pixels.len() - 4;
    assert_eq!(&pixels[last..], &[0; 4], "authored box does not fill the device");
}
