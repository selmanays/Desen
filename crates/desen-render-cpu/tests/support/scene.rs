//! A two-step scene that uses most of what the renderer draws, for the
//! determinism and damage tests.

use super::*;

pub const WIDTH: u32 = 160;
pub const HEIGHT: u32 = 120;

/// cos 10° and sin 10°, written out so no platform trigonometry is involved.
const COS10: f32 = 0.984_807_7;
const SIN10: f32 = 0.173_648_18;

/// A triangle with a curved side.
pub fn arch_glyph(id: u64) -> GlyphResource {
    let commands = vec![
        Command::Move(p(0.05, 0.0)),
        Command::Quad(p(0.35, -1.1), p(0.65, 0.0)),
        Command::Line(p(0.5, 0.0)),
        Command::Quad(p(0.35, -0.6), p(0.2, 0.0)),
        Command::Close,
    ];
    GlyphResource { id, commands, color_layers: None }
}

/// A circle of four cubic arcs with a square hole wound the same way,
/// which nonzero fills.
pub fn blob_glyph(id: u64) -> GlyphResource {
    let (cx, cy, r) = (0.35f32, -0.35f32, 0.3f32);
    let k = 0.552_284_8 * r;
    let mut commands = vec![
        Command::Move(p(cx, cy - r)),
        Command::Cubic(p(cx + k, cy - r), p(cx + r, cy - k), p(cx + r, cy)),
        Command::Cubic(p(cx + r, cy + k), p(cx + k, cy + r), p(cx, cy + r)),
        Command::Cubic(p(cx - k, cy + r), p(cx - r, cy + k), p(cx - r, cy)),
        Command::Cubic(p(cx - r, cy - k), p(cx - k, cy - r), p(cx, cy - r)),
        Command::Close,
    ];
    commands.extend(polygon(&[(0.3, -0.4), (0.4, -0.4), (0.4, -0.3), (0.3, -0.3)]));
    GlyphResource { id, commands, color_layers: None }
}

pub fn glyph_resources() -> Vec<Resource> {
    vec![Resource::Glyph(ring_glyph(100)), Resource::Glyph(arch_glyph(101)), Resource::Glyph(blob_glyph(102))]
}

fn text_run(id: u64, glyphs: &[u64], x: f32, advance: f32, baseline: f32, size: f32, paint: Paint) -> Part {
    let glyphs = glyphs
        .iter()
        .enumerate()
        .map(|(i, &glyph)| PositionedGlyph { glyph, x: x + i as f32 * advance, y: baseline })
        .collect();
    Part { id, kind: PartKind::Text(TextPart { glyphs, size, paint, stroke: None }) }
}

fn linear(from: Point, to: Point, a: Rgba8, b: Rgba8) -> Paint {
    Paint::Gradient(Gradient {
        stops: vec![GradientStop { at: 0.0, color: a }, GradientStop { at: 1.0, color: b }],
        kind: GradientKind::Linear { from, to },
    })
}

/// Step 1 is the first frame (resources included); step 2 changes a few
/// parts and carries the damage covering them.
pub fn scene(step: u32) -> Frame {
    let second = step == 2;
    let mut parts = vec![
        rect_part(1, Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32), Rgba8::new(240, 240, 236, 255)),
        rounded_part(
            2,
            Rect::new(8.0, 8.0, 64.0, 40.0),
            [p(10.0, 10.0); 4],
            Some(linear(
                p(8.0, 8.0),
                p(72.0, 48.0),
                Rgba8::new(255, 200, 0, 255),
                Rgba8::new(0, 160, 120, 255),
            )),
            Borders::uniform(solid_border(2.0, Rgba8::new(30, 30, 30, 255))),
        ),
        rounded_part(
            3,
            Rect::new(80.5, 8.25, 40.0, 30.0),
            [p(6.0, 6.0), p(0.0, 0.0), p(12.0, 8.0), p(0.0, 0.0)],
            Some(Paint::Solid(Rgba8::new(255, 255, 255, 200))),
            Borders {
                top: solid_border(3.0, RED),
                right: solid_border(1.5, GREEN),
                bottom: solid_border(4.0, BLUE),
                left: solid_border(1.0, BLACK),
            },
        ),
    ];
    // The outer shadow reaches into the glyph damage of step 2.
    if let Some(Part { kind: PartKind::Rect(card), .. }) = parts.get_mut(1) {
        card.shadows = vec![
            Shadow {
                x: 0.0,
                y: 0.0,
                blur: 4.0,
                spread: 1.0,
                color: Rgba8::new(255, 255, 255, 120),
                inset: true,
            },
            Shadow { x: 1.0, y: 3.0, blur: 7.0, spread: 1.0, color: Rgba8::new(0, 0, 0, 110), inset: false },
        ];
    }
    let glyph_ids: [u64; 8] = if second {
        [100, 101, 102, 100, 101, 102, 100, 101]
    } else {
        [100, 101, 102, 101, 101, 102, 100, 101]
    };
    parts.push(text_run(4, &glyph_ids, 8.0, 11.3, 70.0, 16.0, Paint::Solid(BLACK)));
    parts.push(Part {
        id: 5,
        kind: PartKind::Path(PathPart {
            commands: star(130.0, 70.0, 22.0),
            fill_rule: FillRule::EvenOdd,
            fill: Some(Paint::Solid(Rgba8::new(0, 60, 200, 160))),
            stroke: None,
        }),
    });

    let mut tilted = Layer::plain(60);
    tilted.transform = [COS10, -SIN10, 20.0, SIN10, COS10, 80.0, 0.0, 0.0, 1.0];
    tilted.opacity = if second { 0.6 } else { 0.8 };
    tilted.clip = Some(Clip { rect: Rect::new(0.0, 0.0, 60.0, 30.0), radii: [p(8.0, 8.0); 4] });
    tilted.parts = vec![
        rounded_part(
            61,
            Rect::new(-4.0, -4.0, 70.0, 40.0),
            NO_RADII,
            Some(Paint::Gradient(Gradient {
                stops: vec![
                    GradientStop { at: 0.0, color: WHITE },
                    GradientStop { at: 0.6, color: Rgba8::new(200, 0, 90, 255) },
                    GradientStop { at: 1.0, color: Rgba8::new(40, 0, 60, 255) },
                ],
                kind: GradientKind::Radial { center: p(20.0, 10.0), radius: 40.0 },
            })),
            Borders::none(),
        ),
        text_run(62, &[102, 100, 101, 102], 4.0, 9.0, 24.0, 12.0, Paint::Solid(WHITE)),
    ];
    parts.push(layer_part(6, tilted));

    let mut inner = Layer::plain(71);
    inner.transform = [1.0, 0.0, 4.0, 0.0, 1.0, 2.0, 0.0, 0.0, 1.0];
    inner.parts = vec![Part {
        id: 72,
        kind: PartKind::Path(PathPart {
            commands: vec![
                Command::Move(p(0.0, 10.0)),
                Command::Quad(p(10.0, -6.0), p(20.0, 10.0)),
                Command::Cubic(p(26.0, 16.0), p(6.0, 26.0), p(0.0, 18.0)),
                Command::Close,
            ],
            fill_rule: FillRule::NonZero,
            fill: Some(linear(p(0.0, 0.0), p(0.0, 20.0), RED, BLUE)),
            stroke: None,
        }),
    }];
    let mut scaled = Layer::plain(70);
    scaled.transform = [1.5, 0.0, 90.0, 0.0, 1.5, 85.0, 0.0, 0.0, 1.0];
    scaled.clip = Some(Clip { rect: Rect::new(0.0, 0.0, 20.0, 20.0), radii: NO_RADII });
    scaled.parts =
        vec![layer_part(73, inner), text_run(74, &[101, 102], 0.0, 8.0, 19.0, 10.0, Paint::Solid(BLACK))];
    parts.push(layer_part(7, scaled));

    let moving = if second { Rect::new(112.0, 46.0, 30.0, 20.0) } else { Rect::new(100.0, 40.0, 30.0, 20.0) };
    parts.push(rounded_part(
        20,
        moving,
        [p(5.0, 5.0); 4],
        Some(Paint::Solid(Rgba8::new(255, 120, 0, 200))),
        Borders::uniform(solid_border(1.0, Rgba8::new(120, 40, 0, 255))),
    ));

    let mut f = frame(WIDTH, HEIGHT, parts);
    if second {
        f.damage = vec![
            // The moving rect, old and new bounds.
            Rect::new(100.0, 40.0, 42.0, 26.0),
            // The fourth glyph of the text run.
            Rect::new(40.0, 54.0, 14.0, 18.0),
            // The tilted layer's clip, rotated 10°.
            Rect::new(14.0, 79.0, 66.0, 41.0),
        ];
    } else {
        f.resources.add = glyph_resources();
    }
    f
}
