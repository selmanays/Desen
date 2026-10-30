//! Pixel tests: hand-built frames checked at chosen pixels and against
//! committed reference images.

// The shared helpers are test code too: a failed unwrap is a failed test.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod support;

use desen_frame::*;
use desen_render_cpu::{PixelRect, RenderError, Renderer, Skipped};
use support::*;

fn background(width: f32, height: f32) -> Part {
    rect_part(1, Rect::new(0.0, 0.0, width, height), WHITE)
}

#[test]
fn rects_paint_in_order_with_exact_edges() {
    let f = frame(
        32,
        24,
        vec![
            background(32.0, 24.0),
            rect_part(2, Rect::new(4.0, 4.0, 16.0, 12.0), RED),
            rect_part(3, Rect::new(10.0, 8.0, 16.0, 12.0), Rgba8::new(0, 0, 255, 128)),
            rect_part(4, Rect::new(2.5, 18.0, 10.0, 3.25), BLACK),
        ],
    );
    let (pixels, report) = render(&f);
    check_reference("rects", 32, 24, &pixels);
    assert_eq!(report.painted, PixelRect::new(0, 0, 32, 24));
    assert!(report.skipped.is_empty());
    assert_eq!(px(&pixels, 32, 5, 5), [255, 0, 0, 255]);
    // Half-transparent blue over red, premultiplied source-over.
    assert_eq!(px(&pixels, 32, 12, 10), [127, 0, 128, 255]);
    // Half-transparent blue over white.
    assert_eq!(px(&pixels, 32, 24, 10), [127, 127, 255, 255]);
    // Left edge covers half a pixel; bottom edge a quarter.
    assert_eq!(px(&pixels, 32, 2, 19), [127, 127, 127, 255]);
    assert_eq!(px(&pixels, 32, 5, 21), [191, 191, 191, 255]);
    assert_eq!(px(&pixels, 32, 2, 21), [223, 223, 223, 255]);
}

#[test]
fn rounded_rect_with_elliptical_radii() {
    let radii = [p(12.0, 6.0), p(4.0, 4.0), p(0.0, 0.0), p(20.0, 20.0)];
    let f = frame(
        48,
        40,
        vec![
            background(48.0, 40.0),
            rounded_part(
                2,
                Rect::new(4.0, 4.0, 40.0, 32.0),
                radii,
                Some(Paint::Solid(BLUE)),
                Borders::none(),
            ),
        ],
    );
    let (pixels, _) = render(&f);
    check_reference("rounded-rect", 48, 40, &pixels);
    // Outside the top-left ellipse, inside the square corner at bottom-right.
    assert_eq!(px(&pixels, 48, 4, 4), [255, 255, 255, 255]);
    assert_eq!(px(&pixels, 48, 43, 35), [0, 0, 255, 255]);
    assert_eq!(px(&pixels, 48, 20, 20), [0, 0, 255, 255]);
    // The bottom-left radius (20) is scaled down with the others (PA1):
    // 20 + 0 fits the 36 wide bottom, and 6 + 20 fits the 32 high left side.
    assert_eq!(px(&pixels, 48, 5, 35), [255, 255, 255, 255]);
    let edge = px(&pixels, 48, 16, 4);
    assert!(edge[0] < 255 && edge[2] == 255, "{edge:?}");
}

#[test]
fn borders_join_at_corner_diagonals() {
    let borders = Borders {
        top: solid_border(8.0, RED),
        right: solid_border(4.0, GREEN),
        bottom: solid_border(8.0, BLUE),
        left: solid_border(4.0, BLACK),
    };
    let f = frame(
        40,
        40,
        vec![
            background(40.0, 40.0),
            rounded_part(2, Rect::new(4.0, 4.0, 32.0, 32.0), NO_RADII, Some(Paint::Solid(WHITE)), borders),
        ],
    );
    let (pixels, _) = render(&f);
    check_reference("borders", 40, 40, &pixels);
    assert_eq!(px(&pixels, 40, 20, 5), [255, 0, 0, 255]);
    assert_eq!(px(&pixels, 40, 5, 20), [0, 0, 0, 255]);
    assert_eq!(px(&pixels, 40, 34, 20), [0, 255, 0, 255]);
    assert_eq!(px(&pixels, 40, 20, 34), [0, 0, 255, 255]);
    assert_eq!(px(&pixels, 40, 20, 20), [255, 255, 255, 255]);
    // The top-left join runs from (4, 4) to (8, 12): (5, 9) is left, (7, 6) top.
    assert_eq!(px(&pixels, 40, 4, 9), [0, 0, 0, 255]);
    assert_eq!(px(&pixels, 40, 7, 5), [255, 0, 0, 255]);
    // A pixel the join crosses mixes both colours without losing coverage.
    let mixed = px(&pixels, 40, 5, 6);
    assert_eq!(mixed[3], 255);
    assert!(mixed[0] > 0 && mixed[0] < 255, "{mixed:?}");
}

#[test]
fn rounded_borders_follow_inner_radii() {
    let uniform = Borders::uniform(solid_border(3.0, Rgba8::new(40, 40, 40, 255)));
    let mixed = Borders {
        top: solid_border(6.0, RED),
        right: solid_border(2.0, GREEN),
        bottom: solid_border(2.0, BLUE),
        left: solid_border(6.0, Rgba8::new(255, 160, 0, 255)),
    };
    let f = frame(
        80,
        48,
        vec![
            background(80.0, 48.0),
            rounded_part(
                2,
                Rect::new(4.0, 4.0, 32.0, 40.0),
                [p(10.0, 10.0); 4],
                Some(Paint::Solid(WHITE)),
                uniform,
            ),
            rounded_part(
                3,
                Rect::new(42.0, 4.0, 34.0, 40.0),
                [p(16.0, 12.0), p(4.0, 4.0), p(0.0, 0.0), p(8.0, 8.0)],
                None,
                mixed,
            ),
        ],
    );
    let (pixels, _) = render(&f);
    check_reference("rounded-borders", 80, 48, &pixels);
    // Inner radius 10 − 3 = 7: the inner corner stays white.
    assert_eq!(px(&pixels, 80, 10, 10), [255, 255, 255, 255]);
    assert_eq!(px(&pixels, 80, 5, 20), [40, 40, 40, 255]);
}

#[test]
fn dashed_borders_follow_width_and_restart_on_each_side() {
    let mut border = solid_border(2.0, BLACK);
    border.style = BorderStyle::Dashed;
    let f = frame(
        40,
        32,
        vec![
            background(40.0, 32.0),
            rounded_part(2, Rect::new(4.0, 4.0, 32.0, 24.0), NO_RADII, None, Borders::uniform(border)),
        ],
    );
    let (pixels, report) = render(&f);
    assert!(report.skipped.is_empty());
    // Every side has six painted pixels, then four empty pixels, starting
    // again at its clockwise corner rather than continuing the perimeter.
    for offset in 2..20 {
        let expected = if offset % 10 < 6 { [0, 0, 0, 255] } else { [255; 4] };
        assert_eq!(px(&pixels, 40, 4 + offset, 4), expected, "top {offset}");
        assert_eq!(px(&pixels, 40, 35, 4 + offset), expected, "right {offset}");
        assert_eq!(px(&pixels, 40, 35 - offset, 27), expected, "bottom {offset}");
        assert_eq!(px(&pixels, 40, 4, 27 - offset), expected, "left {offset}");
    }
}

#[test]
fn dotted_borders_draw_round_dots_with_width_sized_gaps() {
    let mut border = solid_border(6.0, BLACK);
    border.style = BorderStyle::Dotted;
    let mut borders = Borders::none();
    borders.top = border;
    let f = frame(
        40,
        20,
        vec![
            background(40.0, 20.0),
            rounded_part(2, Rect::new(4.0, 4.0, 32.0, 12.0), NO_RADII, None, borders),
        ],
    );
    let (pixels, report) = render(&f);
    assert!(report.skipped.is_empty());
    assert_eq!(px(&pixels, 40, 6, 6), [0, 0, 0, 255]);
    assert_eq!(px(&pixels, 40, 18, 6), [0, 0, 0, 255]);
    assert_eq!(px(&pixels, 40, 12, 6), [255; 4]);
    assert!(px(&pixels, 40, 4, 4)[0] > 245, "dot corner should be almost uncovered");
    let edge = px(&pixels, 40, 4, 6);
    assert!(edge[0] > 0 && edge[0] < 255, "circular edge: {edge:?}");
    // Width may exceed the box: the first dot then extends beyond its
    // side and is clipped by the border band, without reversing the path.
    let mut wide = solid_border(20.0, BLACK);
    wide.style = BorderStyle::Dotted;
    let part = rounded_part(3, Rect::new(4.0, 4.0, 8.0, 8.0), NO_RADII, None, Borders::uniform(wide));
    let wide_frame = frame(20, 20, vec![background(20.0, 20.0), part.clone()]);
    let (wide_pixels, report) = render(&wide_frame);
    assert!(report.skipped.is_empty());
    assert_eq!(px(&wide_pixels, 20, 8, 6), [0, 0, 0, 255]);
    let mut layer = Layer::plain(4);
    layer.transform = [0.0, -1.0, 16.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    layer.parts = vec![part];
    let (rotated, _) = render(&frame(20, 20, vec![background(20.0, 20.0), layer_part(5, layer)]));
    assert_eq!(wide_pixels, rotated, "oversized round dots changed under a quarter turn");
}

#[test]
fn patterned_rounded_borders_transform_and_repaint_without_changing_the_band() {
    let styles = [BorderStyle::Dashed, BorderStyle::Dotted, BorderStyle::Dashed, BorderStyle::Dotted];
    let widths = [2.0, 4.0, 3.0, 6.0];
    let make = |patterned: bool| {
        let sides = std::array::from_fn::<_, 4, _>(|i| Border {
            width: widths[i],
            paint: Paint::Solid(BLACK),
            style: if patterned { styles[i] } else { BorderStyle::Solid },
        });
        let mut layer = Layer::plain(3);
        layer.transform = [0.0, -1.5, 56.0, 1.5, 0.0, 4.0, 0.0, 0.0, 1.0];
        layer.parts = vec![rounded_part(
            4,
            Rect::new(0.0, 0.0, 28.0, 32.0),
            [p(10.0, 7.0), p(5.0, 8.0), p(12.0, 10.0), p(7.0, 12.0)],
            None,
            Borders {
                top: sides[0].clone(),
                right: sides[1].clone(),
                bottom: sides[2].clone(),
                left: sides[3].clone(),
            },
        )];
        frame(64, 52, vec![background(64.0, 52.0), layer_part(5, layer)])
    };
    let (solid, _) = render(&make(false));
    let mut f = make(true);
    let (patterned, report) = render(&f);
    assert!(report.skipped.is_empty());
    let mut paint = 0;
    let mut gaps = 0;
    for (s, p) in solid.chunks_exact(4).zip(patterned.chunks_exact(4)) {
        assert!(p[0] >= s[0], "pattern painted outside the rounded border band");
        paint += usize::from(p[0] < 255);
        gaps += usize::from(s[0] < 255 && p[0] == 255);
    }
    assert!(paint > 100 && gaps > 100, "paint {paint}, gaps {gaps}");
    let mut renderer = Renderer::new();
    let mut pixels = vec![0; patterned.len()];
    renderer.render(&f, &mut pixels).unwrap();
    f.damage = vec![Rect::new(7.0, 7.0, 35.0, 24.0), Rect::new(18.0, 20.0, 39.0, 25.0)];
    renderer.render(&f, &mut pixels).unwrap();
    assert_eq!(pixels, patterned, "partial damage changed pattern phase or coverage");
}

#[test]
fn layer_clips_pixel_aligned_and_smooth() {
    let mut sharp = Layer::plain(10);
    sharp.clip = Some(Clip { rect: Rect::new(4.0, 4.0, 12.0, 12.0), radii: NO_RADII });
    sharp.parts = vec![rect_part(11, Rect::new(0.0, 0.0, 40.0, 40.0), RED)];
    let mut round = Layer::plain(20);
    round.clip = Some(Clip { rect: Rect::new(20.0, 4.0, 24.0, 24.0), radii: [p(12.0, 12.0); 4] });
    round.parts = vec![rect_part(21, Rect::new(0.0, 0.0, 48.0, 48.0), BLUE)];
    let f = frame(48, 32, vec![background(48.0, 32.0), layer_part(12, sharp), layer_part(22, round)]);
    let (pixels, _) = render(&f);
    check_reference("clips", 48, 32, &pixels);
    assert_eq!(px(&pixels, 48, 3, 3), [255, 255, 255, 255]);
    assert_eq!(px(&pixels, 48, 4, 4), [255, 0, 0, 255]);
    assert_eq!(px(&pixels, 48, 15, 15), [255, 0, 0, 255]);
    assert_eq!(px(&pixels, 48, 16, 16), [255, 255, 255, 255]);
    // The circle clip: centre filled, corner empty, edge anti-aliased.
    assert_eq!(px(&pixels, 48, 32, 16), [0, 0, 255, 255]);
    assert_eq!(px(&pixels, 48, 21, 5), [255, 255, 255, 255]);
    let edge = px(&pixels, 48, 20, 16);
    assert!(edge[0] > 0 && edge[0] < 255, "{edge:?}");
}

#[test]
fn nested_transforms_compose() {
    // Outer: translate (10, 6) and scale 2; inner: translate (3, 2).
    let mut inner = Layer::plain(3);
    inner.transform = [1.0, 0.0, 3.0, 0.0, 1.0, 2.0, 0.0, 0.0, 1.0];
    inner.parts = vec![rect_part(4, Rect::new(0.0, 0.0, 4.0, 3.0), RED)];
    let mut outer = Layer::plain(2);
    outer.transform = [2.0, 0.0, 10.0, 0.0, 2.0, 6.0, 0.0, 0.0, 1.0];
    outer.parts = vec![layer_part(5, inner)];
    // A rotated square: 45° about its own centre (36, 16).
    let c = std::f32::consts::FRAC_1_SQRT_2;
    let mut rotated = Layer::plain(6);
    rotated.transform = [c, -c, 36.0, c, c, 16.0, 0.0, 0.0, 1.0];
    rotated.parts = vec![rect_part(7, Rect::new(-6.0, -6.0, 12.0, 12.0), BLUE)];
    let f = frame(48, 32, vec![background(48.0, 32.0), layer_part(8, outer), layer_part(9, rotated)]);
    let (pixels, _) = render(&f);
    check_reference("transforms", 48, 32, &pixels);
    // Device rect: x 10 + 2·3 = 16 .. 24, y 6 + 2·2 = 10 .. 16.
    assert_eq!(px(&pixels, 48, 16, 10), [255, 0, 0, 255]);
    assert_eq!(px(&pixels, 48, 23, 15), [255, 0, 0, 255]);
    assert_eq!(px(&pixels, 48, 15, 10), [255, 255, 255, 255]);
    assert_eq!(px(&pixels, 48, 24, 16), [255, 255, 255, 255]);
    // The diamond reaches 6·√2 ≈ 8.49 from its centre along the axes.
    assert_eq!(px(&pixels, 48, 36, 9), [0, 0, 255, 255]);
    assert_eq!(px(&pixels, 48, 42, 10), [255, 255, 255, 255]);
}

#[test]
fn projective_layer_is_drawn() {
    let mut tilted = Layer::plain(2);
    tilted.transform = [1.0, 0.0, 8.0, 0.0, 1.0, 8.0, 0.012, 0.0, 1.0];
    tilted.parts = vec![
        rect_part(3, Rect::new(0.0, 0.0, 48.0, 32.0), Rgba8::new(0, 120, 255, 255)),
        rounded_part(
            4,
            Rect::new(6.0, 6.0, 20.0, 20.0),
            [p(10.0, 10.0); 4],
            Some(Paint::Solid(WHITE)),
            Borders::none(),
        ),
    ];
    let f = frame(64, 48, vec![background(64.0, 48.0), layer_part(5, tilted)]);
    let (pixels, _) = render(&f);
    check_reference("projective", 64, 48, &pixels);
    // w = 1 + 0.012·x: the far edge x = 48 lands at (48 + 8) / 1.576 ≈ 35.5.
    assert_eq!(px(&pixels, 64, 34, 20), [0, 120, 255, 255]);
    assert_eq!(px(&pixels, 64, 37, 20), [255, 255, 255, 255]);
}

#[test]
fn fill_rules_on_a_star() {
    let f = frame(
        64,
        32,
        vec![
            background(64.0, 32.0),
            path_part(2, star(16.0, 17.0, 14.0), FillRule::NonZero, BLACK),
            path_part(3, star(48.0, 17.0, 14.0), FillRule::EvenOdd, BLACK),
        ],
    );
    let (pixels, _) = render(&f);
    check_reference("star-fill-rules", 64, 32, &pixels);
    assert_eq!(px(&pixels, 64, 16, 17), [0, 0, 0, 255]);
    assert_eq!(px(&pixels, 64, 48, 17), [255, 255, 255, 255]);
    // Inside the top point, black under both rules.
    assert_eq!(px(&pixels, 64, 15, 8), [0, 0, 0, 255]);
    assert_eq!(px(&pixels, 64, 47, 8), [0, 0, 0, 255]);
}

fn glyph_frame(parts: Vec<Part>) -> Frame {
    let mut f = frame(64, 32, parts);
    f.resources.add.push(Resource::Glyph(ring_glyph(100)));
    f
}

#[test]
fn text_draws_glyph_outlines_at_positions() {
    let f = glyph_frame(vec![
        background(64.0, 32.0),
        text_part(2, &[(100, 2.0, 24.0), (100, 18.25, 24.0), (100, 34.5, 24.0)], 20.0, BLACK),
        text_part(3, &[(100, 50.0, 12.0)], 10.0, Rgba8::new(200, 0, 0, 255)),
    ]);
    let (pixels, report) = render(&f);
    check_reference("text", 64, 32, &pixels);
    assert!(report.skipped.is_empty());
    // The ring's outer square at size 20 spans x 4..14 and y 10..24 from
    // origin (2, 24); its hole spans about x 6..12 and y 12..22.
    assert_eq!(px(&pixels, 64, 5, 11), [0, 0, 0, 255]);
    assert_eq!(px(&pixels, 64, 7, 14), [255, 255, 255, 255]);
    assert_eq!(px(&pixels, 64, 13, 23), [0, 0, 0, 255]);
    assert_eq!(px(&pixels, 64, 14, 23), [255, 255, 255, 255]);
}

#[test]
fn cached_glyphs_match_the_same_glyph_drawn_as_a_path() {
    // Under a uniform scale glyphs come from the cache; a scale that is
    // uniform only up to rounding forces the path route. Phase 0 origins
    // make both routes see identical geometry.
    let mut cached = Layer::plain(2);
    cached.transform = [2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1.0];
    cached.parts = vec![text_part(3, &[(100, 1.0, 12.0), (100, 11.0, 12.0)], 10.0, BLACK)];
    let mut direct = cached.clone();
    direct.transform[4] = 2.000_000_2;
    let a = render(&glyph_frame(vec![background(64.0, 32.0), layer_part(4, cached)])).0;
    let b = render(&glyph_frame(vec![background(64.0, 32.0), layer_part(4, direct)])).0;
    let differing = a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count();
    let max = a.iter().zip(&b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0);
    assert!(max <= 2, "max channel difference {max} over {differing} pixels");
}

#[test]
fn cached_glyphs_are_drawn_at_their_exact_positions() {
    // The renderer never snaps (09 §3.4): a cached glyph at a fractional
    // device origin matches the same glyph filled as a path there. The
    // origins are 2.1, 22.62 and 42.85 across and 24.3 down in device px.
    let mut cached = Layer::plain(2);
    cached.transform = [2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1.0];
    cached.parts =
        vec![text_part(3, &[(100, 1.05, 12.15), (100, 11.31, 12.15), (100, 21.425, 12.15)], 10.0, BLACK)];
    let mut direct = cached.clone();
    direct.transform[4] = 2.000_000_2;
    let a = render(&glyph_frame(vec![background(64.0, 32.0), layer_part(4, cached)])).0;
    let b = render(&glyph_frame(vec![background(64.0, 32.0), layer_part(4, direct)])).0;
    let differing = a.chunks(4).zip(b.chunks(4)).filter(|(x, y)| x != y).count();
    let max = a.iter().zip(&b).map(|(x, y)| x.abs_diff(*y)).max().unwrap_or(0);
    assert!(max <= 2, "max channel difference {max} over {differing} pixels");
}

#[test]
fn glyph_resources_live_until_removed() {
    let mut renderer = Renderer::new();
    let mut pixels = vec![0u8; 64 * 32 * 4];
    let first = glyph_frame(vec![text_part(2, &[(100, 2.0, 24.0)], 20.0, BLACK)]);
    renderer.render(&first, &mut pixels).unwrap();
    assert_eq!(renderer.glyph_count(), 1);

    let mut second = frame(64, 32, vec![text_part(2, &[(100, 2.0, 24.0)], 20.0, BLACK)]);
    second.damage = vec![Rect::new(0.0, 0.0, 64.0, 32.0)];
    second.resources.remove = vec![100];
    let report = renderer.render(&second, &mut pixels).unwrap();
    assert!(report.skipped.is_empty(), "the glyph is still usable in the frame that removes it");
    assert_eq!(renderer.glyph_count(), 0);

    let report = renderer.render(&second, &mut pixels).unwrap();
    assert!(report.skipped.contains(Skipped::MISSING_GLYPH));
}

#[test]
fn colour_glyph_layers_use_their_colours() {
    let mut glyph = ring_glyph(7);
    glyph.color_layers = Some(vec![
        ColorLayer {
            commands: polygon(&[(0.0, -1.0), (1.0, -1.0), (1.0, 0.0), (0.0, 0.0)]),
            color: LayerColor::Rgba(RED),
        },
        ColorLayer {
            commands: polygon(&[(0.25, -0.75), (0.75, -0.75), (0.75, -0.25), (0.25, -0.25)]),
            color: LayerColor::Foreground,
        },
    ]);
    let mut f = frame(32, 32, vec![background(32.0, 32.0), text_part(2, &[(7, 4.0, 28.0)], 24.0, BLUE)]);
    f.resources.add.push(Resource::Glyph(glyph));
    let (pixels, _) = render(&f);
    assert_eq!(px(&pixels, 32, 5, 5), [255, 0, 0, 255]);
    assert_eq!(px(&pixels, 32, 16, 16), [0, 0, 255, 255]);
}

#[test]
fn opacity_applies_to_the_layer_as_a_whole() {
    let mut group = Layer::plain(2);
    group.opacity = 0.5;
    group.parts = vec![
        rect_part(3, Rect::new(0.0, 0.0, 12.0, 8.0), BLACK),
        rect_part(4, Rect::new(6.0, 0.0, 12.0, 8.0), BLACK),
    ];
    let f = frame(24, 8, vec![background(24.0, 8.0), layer_part(5, group)]);
    let (pixels, _) = render(&f);
    // Overlapping parts do not fade separately (schema/02 PA10).
    assert_eq!(px(&pixels, 24, 2, 2), [127, 127, 127, 255]);
    assert_eq!(px(&pixels, 24, 8, 2), [127, 127, 127, 255]);
    assert_eq!(px(&pixels, 24, 20, 2), [255, 255, 255, 255]);
}

#[test]
fn blend_mode_multiplies_with_the_backdrop() {
    let mut layer = Layer::plain(2);
    layer.blend = Blend::Multiply;
    layer.parts = vec![rect_part(3, Rect::new(0.0, 0.0, 8.0, 8.0), Rgba8::new(128, 255, 0, 255))];
    let f = frame(
        8,
        8,
        vec![
            rect_part(1, Rect::new(0.0, 0.0, 8.0, 8.0), Rgba8::new(255, 128, 255, 255)),
            layer_part(4, layer),
        ],
    );
    let (pixels, _) = render(&f);
    assert_eq!(px(&pixels, 8, 3, 3), [128, 128, 0, 255]);
}

#[test]
fn mask_layer_multiplies_alpha() {
    let mut mask = Layer::plain(3);
    mask.parts = vec![rect_part(4, Rect::new(0.0, 0.0, 4.0, 8.0), Rgba8::new(0, 0, 0, 128))];
    let mut layer = Layer::plain(2);
    layer.mask = Some(Box::new(mask));
    layer.parts = vec![rect_part(5, Rect::new(0.0, 0.0, 8.0, 8.0), RED)];
    let f = frame(8, 8, vec![layer_part(6, layer)]);
    let (pixels, _) = render(&f);
    assert_eq!(px(&pixels, 8, 1, 1), [128, 0, 0, 128]);
    assert_eq!(px(&pixels, 8, 6, 1), [0, 0, 0, 0]);
}

/// Drops a layer tree one layer at a time: dropping a deep tree whole
/// recurses once per level.
fn drop_flat(root: Layer) {
    let mut layers = vec![root];
    while let Some(mut layer) = layers.pop() {
        layers.extend(layer.mask.take().map(|mask| *mask));
        for part in layer.parts.drain(..) {
            if let PartKind::Layer(child) = part.kind {
                layers.push(*child);
            }
        }
    }
}

#[test]
fn layers_nested_at_any_depth_are_painted_on_a_small_stack() {
    // Every frame carries the whole layer tree (09 §3.2 item 6), however
    // deep. Every fourth layer clips to a rounded rect, has a mask or
    // clips to pixels, so isolated surfaces nest too.
    let handle = std::thread::Builder::new()
        .stack_size(256 << 10)
        .spawn(|| {
            let depth = 5000;
            let mut layer = Layer::plain(1);
            layer.parts = vec![rect_part(2, Rect::new(2.0, 2.0, 4.0, 4.0), RED)];
            for level in 1..=depth {
                let id = 10 * level;
                let mut parent = Layer::plain(id);
                match level % 4 {
                    1 => {
                        parent.clip =
                            Some(Clip { rect: Rect::new(0.0, 0.0, 8.0, 8.0), radii: [p(1.0, 1.0); 4] })
                    }
                    2 => {
                        let mut mask = Layer::plain(id + 1);
                        mask.parts = vec![rect_part(id + 2, Rect::new(0.0, 0.0, 8.0, 8.0), BLACK)];
                        parent.mask = Some(Box::new(mask));
                    }
                    3 => parent.clip = Some(Clip { rect: Rect::new(1.0, 1.0, 6.0, 6.0), radii: NO_RADII }),
                    _ => {}
                }
                parent.parts = vec![layer_part(id + 3, layer)];
                layer = parent;
            }
            let mut f = frame(8, 8, vec![background(8.0, 8.0), layer_part(3, layer)]);
            let (pixels, report) = render(&f);
            drop_flat(std::mem::replace(&mut f.root, Layer::plain(1)));
            (pixels, report.skipped)
        })
        .unwrap();
    let (pixels, skipped) = handle.join().unwrap();
    assert!(skipped.is_empty(), "{skipped:?}");
    assert_eq!(px(&pixels, 8, 3, 3), [255, 0, 0, 255]);
    assert_eq!(px(&pixels, 8, 5, 5), [255, 0, 0, 255]);
    assert_eq!(px(&pixels, 8, 1, 1), [255, 255, 255, 255]);
    assert_eq!(px(&pixels, 8, 6, 3), [255, 255, 255, 255]);
}

#[test]
fn gradients_fill_in_layer_space() {
    let gradient = Paint::Gradient(Gradient {
        stops: vec![GradientStop { at: 0.0, color: RED }, GradientStop { at: 1.0, color: BLUE }],
        kind: GradientKind::Linear { from: p(0.0, 0.0), to: p(32.0, 0.0) },
    });
    let radial = Paint::Gradient(Gradient {
        stops: vec![
            GradientStop { at: 0.0, color: WHITE },
            GradientStop { at: 1.0, color: Rgba8::new(0, 0, 0, 0) },
        ],
        kind: GradientKind::Radial { center: p(16.0, 24.0), radius: 8.0 },
    });
    let mut layer = Layer::plain(2);
    layer.transform = [1.0, 0.0, 16.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    layer.parts = vec![
        rounded_part(3, Rect::new(0.0, 0.0, 32.0, 16.0), NO_RADII, Some(gradient), Borders::none()),
        rounded_part(4, Rect::new(8.0, 16.0, 16.0, 16.0), [p(8.0, 8.0); 4], Some(radial), Borders::none()),
    ];
    let angular = Paint::Gradient(Gradient {
        stops: vec![
            GradientStop { at: 0.0, color: RED },
            GradientStop { at: 0.5, color: GREEN },
            GradientStop { at: 1.0, color: BLUE },
        ],
        kind: GradientKind::Angular { center: p(8.0, 24.0), start: 90.0 },
    });
    let f = frame(
        64,
        32,
        vec![
            rect_part(1, Rect::new(0.0, 0.0, 64.0, 32.0), BLACK),
            layer_part(5, layer),
            rounded_part(6, Rect::new(0.0, 16.0, 16.0, 16.0), NO_RADII, Some(angular), Borders::none()),
        ],
    );
    let (pixels, _) = render(&f);
    check_reference("gradients", 64, 32, &pixels);
    // Device x 16 is layer x 0: pixel centre 16.5 → t = 0.5 / 32.
    assert_eq!(px(&pixels, 64, 16, 4), [251, 0, 4, 255]);
    assert_eq!(px(&pixels, 64, 47, 4), [4, 0, 251, 255]);
    let centre = px(&pixels, 64, 32, 24);
    assert!(centre[0] > 230 && centre[0] == centre[2], "{centre:?}");
    // The angular gradient starts at 90°: red to the right of its centre,
    // green (t = 0.5) to the left.
    let right = px(&pixels, 64, 15, 24);
    assert!(right[0] > 245 && right[1] < 10, "{right:?}");
    let left = px(&pixels, 64, 0, 23);
    assert!(left[1] > 245 && left[0] < 10, "{left:?}");
}

#[test]
fn unsupported_content_is_reported() {
    let mut layer = Layer::plain(2);
    layer.blur = f32::NAN;
    layer.parts = vec![Part {
        id: 3,
        kind: PartKind::Image(ImagePart {
            image: 9,
            source: Rect::new(0.0, 0.0, 1.0, 1.0),
            dest: Rect::new(0.0, 0.0, 4.0, 4.0),
            sampling: Sampling::Smooth,
            addressing: desen_frame::ImageAddress::Clamp,
        }),
    }];
    let mut dashed = Borders::uniform(solid_border(2.0, BLACK));
    dashed.top.style = BorderStyle::Dashed;
    let f = frame(
        8,
        8,
        vec![
            layer_part(4, layer),
            rounded_part(5, Rect::new(0.0, 0.0, 8.0, 8.0), NO_RADII, None, dashed),
            text_part(6, &[(42, 0.0, 8.0)], 8.0, BLACK),
        ],
    );
    let (pixels, report) = render(&f);
    for flag in [Skipped::LAYER_BLUR, Skipped::IMAGE, Skipped::MISSING_GLYPH] {
        assert!(report.skipped.contains(flag), "{flag:?}");
    }
    assert!(!report.skipped.contains(Skipped::BORDER_STYLE));
    // Supported patterned sides still paint beside unsupported content.
    assert_eq!(px(&pixels, 8, 0, 4), [0, 0, 0, 255]);
    assert_eq!(px(&pixels, 8, 4, 0), [0, 0, 0, 255]);
}

fn shadowed(bounds: Rect, radius: f32, fill: Rgba8, shadow: Shadow) -> Part {
    Part {
        id: 2,
        kind: PartKind::Rect(RectPart {
            bounds,
            radii: [p(radius, radius); 4],
            fill: Some(Paint::Solid(fill)),
            borders: Borders::none(),
            shadows: vec![shadow],
        }),
    }
}

#[test]
fn shadows_blur_outside_or_inside_the_box() {
    let outer =
        Shadow { x: 2.0, y: 4.0, blur: 8.0, spread: 0.0, color: Rgba8::new(0, 0, 0, 128), inset: false };
    let inset =
        Shadow { x: 0.0, y: 0.0, blur: 6.0, spread: 2.0, color: Rgba8::new(0, 0, 255, 200), inset: true };
    let ring =
        Shadow { x: 0.0, y: 0.0, blur: 0.0, spread: 3.0, color: Rgba8::new(0, 120, 255, 255), inset: false };
    let mut b = shadowed(Rect::new(56.0, 8.0, 32.0, 24.0), 0.0, Rgba8::new(240, 240, 255, 255), inset);
    b.id = 3;
    let mut c = shadowed(Rect::new(8.0, 44.0, 32.0, 12.0), 4.0, WHITE, ring);
    c.id = 4;
    let f = frame(
        96,
        64,
        vec![background(96.0, 64.0), shadowed(Rect::new(8.0, 8.0, 32.0, 24.0), 6.0, WHITE, outer), b, c],
    );
    let (pixels, report) = render(&f);
    check_reference("shadows", 96, 64, &pixels);
    assert!(report.skipped.is_empty());
    // The outer shadow never paints inside the box, is symmetric about the
    // offset centre x = 26 and fades with distance.
    assert_eq!(px(&pixels, 96, 20, 20), [255, 255, 255, 255]);
    let below = px(&pixels, 96, 20, 34);
    assert!(below[0] < 230 && below[0] == below[2], "{below:?}");
    assert_eq!(below, px(&pixels, 96, 31, 34));
    assert!(px(&pixels, 96, 20, 38)[0] > below[0]);
    // The inset shadow darkens the inside edge and leaves the centre.
    let edge = px(&pixels, 96, 56, 20);
    assert!(edge[0] < 150 && edge[2] == 255, "{edge:?}");
    assert_eq!(px(&pixels, 96, 72, 20), [240, 240, 255, 255]);
    assert_eq!(px(&pixels, 96, 55, 20), [255, 255, 255, 255]);
    // The focus ring: a spread shadow without blur, 3 px around the box.
    assert_eq!(px(&pixels, 96, 6, 50), [0, 120, 255, 255]);
    assert_eq!(px(&pixels, 96, 4, 50), [255, 255, 255, 255]);
    assert_eq!(px(&pixels, 96, 20, 50), [255, 255, 255, 255]);
}

#[test]
fn unrepresentable_projective_shadow_kernel_is_reported() {
    let shadow = Shadow { x: 0.0, y: 0.0, blur: f32::MAX, spread: 0.0, color: BLACK, inset: false };
    let mut layer = Layer::plain(5);
    layer.transform = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.01, 0.0, 1.0];
    layer.parts = vec![shadowed(Rect::new(4.0, 4.0, 8.0, 8.0), 0.0, RED, shadow)];
    let (pixels, report) = render(&frame(16, 16, vec![layer_part(6, layer)]));
    assert!(report.skipped.contains(Skipped::SHADOW));
    assert_eq!(px(&pixels, 16, 6, 6)[3], 255);
}

#[test]
fn buffer_size_is_checked() {
    let f = frame(8, 8, vec![]);
    let mut renderer = Renderer::new();
    let mut small = vec![0u8; 10];
    assert_eq!(renderer.render(&f, &mut small), Err(RenderError::BufferSize { expected: 256, actual: 10 }));
}
