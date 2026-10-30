#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::render::take_part_dispatches;
use crate::{PixelRect, RenderReport, Renderer, Skipped};
use desen_frame::*;

const REGIONS: usize = 17;
const WIDTH: u32 = REGIONS as u32 * 16;
const HEIGHT: u32 = 48;

fn square(x: f32, y: f32, w: f32, h: f32) -> Vec<Command> {
    vec![
        Command::Move(Point { x, y }),
        Command::Line(Point { x: x + w, y }),
        Command::Line(Point { x: x + w, y: y + h }),
        Command::Line(Point { x, y: y + h }),
        Command::Close,
    ]
}

fn rect(id: u64, bounds: Rect, color: Rgba8) -> Part {
    Part {
        id,
        kind: PartKind::Rect(RectPart {
            bounds,
            radii: NO_RADII,
            fill: Some(Paint::Solid(color)),
            borders: Borders::none(),
            shadows: Vec::new(),
        }),
    }
}

fn fixture() -> Frame {
    let mut root = Layer::plain(1);
    root.parts.push(rect(2, Rect::new(0.0, 0.0, WIDTH as f32, HEIGHT as f32), Rgba8::new(30, 80, 170, 255)));
    for index in 0..REGIONS as u64 {
        let mut child = Layer::plain(10 + index * 4);
        child.transform[2] = index as f32 * 16.0;
        child.parts = vec![
            rect(11 + index * 4, Rect::new(2.0, 2.0, 10.0, 40.0), Rgba8::new(80, 110, 170, 120)),
            Part {
                id: 12 + index * 4,
                kind: PartKind::Path(PathPart {
                    commands: square(2.25, 12.5, 9.0, 8.25),
                    fill_rule: FillRule::EvenOdd,
                    fill: Some(Paint::Solid(Rgba8::new(110, 25, 160, 180))),
                    stroke: None,
                }),
            },
            Part {
                id: 13 + index * 4,
                kind: PartKind::Text(TextPart {
                    glyphs: vec![PositionedGlyph { glyph: 100, x: 3.375, y: 5.0 }],
                    size: 5.5,
                    paint: Paint::Solid(Rgba8::new(220, 120, 25, 190)),
                    stroke: None,
                }),
            },
        ];
        root.parts.push(Part { id: 1000 + index, kind: PartKind::Layer(Box::new(child)) });
    }
    let glyph = GlyphResource {
        id: 100,
        commands: square(0.0, 0.0, 1.0, 1.0),
        color_layers: Some(vec![
            ColorLayer { commands: square(-0.25, 0.0, 1.25, 1.0), color: LayerColor::Foreground },
            ColorLayer {
                commands: square(0.25, 0.0, 1.0, 1.0),
                color: LayerColor::Rgba(Rgba8::new(90, 170, 40, 160)),
            },
        ]),
    };
    Frame {
        size: Size { width: WIDTH, height: HEIGHT },
        root,
        resources: Resources { add: vec![Resource::Glyph(glyph)], remove: Vec::new() },
        damage: Vec::new(),
    }
}

fn fragmented(mut frame: Frame) -> Frame {
    frame.damage = (0..REGIONS).map(|index| Rect::new(index as f32 * 16.0 + 4.0, 1.0, 4.0, 46.0)).collect();
    frame
}

fn first_child(frame: &mut Frame) -> &mut Layer {
    let PartKind::Layer(child) = &mut frame.root.parts[1].kind else { panic!("the first child layer") };
    child
}

fn check_sequence(frames: &[Frame]) -> (Vec<usize>, Vec<RenderReport>) {
    let mut subject = Renderer::new();
    let mut oracle = Renderer::without_preparation();
    let mut pixels = vec![211; WIDTH as usize * HEIGHT as usize * 4];
    let mut expected = pixels.clone();
    let mut work = Vec::new();
    let mut reports = Vec::new();
    for (index, frame) in frames.iter().enumerate() {
        if index == 1 {
            // Outside every damage rectangle: neither path may touch it.
            pixels[..4].copy_from_slice(&[1, 2, 3, 4]);
            expected[..4].copy_from_slice(&[1, 2, 3, 4]);
        }
        take_part_dispatches();
        let report = subject.render(frame, &mut pixels).unwrap();
        work.push(take_part_dispatches());
        reports.push(report);
        let expected_report = oracle.render(frame, &mut expected).unwrap();
        assert_eq!(pixels, expected, "pixels at sequence frame {index}");
        assert_eq!(report, expected_report, "report at sequence frame {index}");
        assert_eq!(subject.glyph_count(), oracle.glyph_count(), "resource lifetime at frame {index}");
        for rect in [PixelRect::new(0, 0, WIDTH as i32, HEIGHT as i32), PixelRect::new(4, 1, 8, 47)] {
            assert_eq!(subject.pixels_opaque(rect), oracle.pixels_opaque(rect), "opacity at frame {index}");
        }
    }
    (work, reports)
}

fn check_offscreen_diagnostics() {
    // Each flag is checked independently: another unsupported part must
    // not hide a diagnostic lost by culling this part or its plain parent.
    type DiagnosticCase = (fn(&mut Frame), Skipped);
    let cases: &[DiagnosticCase] = &[
        (
            |frame| {
                let PartKind::Rect(rect) = &mut first_child(frame).parts[0].kind else { panic!("rect") };
                rect.bounds.width = f32::NAN;
                rect.fill = None;
            },
            Skipped::NON_FINITE,
        ),
        (
            |frame| {
                let PartKind::Rect(rect) = &mut first_child(frame).parts[0].kind else { panic!("rect") };
                rect.shadows.push(Shadow {
                    x: f32::NAN,
                    y: 0.0,
                    blur: 0.0,
                    spread: 0.0,
                    color: Rgba8::new(0, 0, 0, 255),
                    inset: false,
                });
            },
            Skipped::NON_FINITE,
        ),
        (
            |frame| {
                let child = first_child(frame);
                child.transform[6] = 0.005;
                let PartKind::Rect(rect) = &mut child.parts[0].kind else { panic!("rect") };
                rect.shadows.push(Shadow {
                    x: 0.0,
                    y: 0.0,
                    blur: 1.0,
                    spread: 0.0,
                    color: Rgba8::new(0, 0, 0, 255),
                    inset: false,
                });
            },
            Skipped::NONE,
        ),
        (
            |frame| {
                let PartKind::Rect(rect) = &mut first_child(frame).parts[0].kind else { panic!("rect") };
                rect.shadows.push(Shadow {
                    x: 0.0,
                    y: 0.0,
                    blur: 200.0,
                    spread: 0.0,
                    color: Rgba8::new(0, 0, 0, 255),
                    inset: false,
                });
            },
            Skipped::NONE,
        ),
        (
            |frame| {
                let PartKind::Path(path) = &mut first_child(frame).parts[1].kind else { panic!("path") };
                path.fill = None;
                path.stroke = Some(Stroke {
                    paint: Paint::Solid(Rgba8::TRANSPARENT),
                    width: 1.0,
                    cap: LineCap::Butt,
                    join: LineJoin::Miter,
                    miter: 4.0,
                    dash: Vec::new(),
                    offset: 0.0,
                });
            },
            Skipped::NONE,
        ),
        (
            |frame| {
                let PartKind::Text(text) = &mut first_child(frame).parts[2].kind else { panic!("text") };
                text.stroke = Some(TextStroke { paint: Paint::Solid(Rgba8::TRANSPARENT), width: 1.0 });
            },
            Skipped::NONE,
        ),
        (
            |frame| {
                let PartKind::Text(text) = &mut first_child(frame).parts[2].kind else { panic!("text") };
                text.glyphs[0].glyph = 9000;
            },
            Skipped::MISSING_GLYPH,
        ),
        (
            |frame| {
                let PartKind::Text(text) = &mut first_child(frame).parts[2].kind else { panic!("text") };
                text.glyphs[0].x = f32::NAN;
            },
            Skipped::NON_FINITE,
        ),
        (
            |frame| {
                let PartKind::Text(text) = &mut first_child(frame).parts[2].kind else { panic!("text") };
                text.size = f32::NAN;
            },
            Skipped::NON_FINITE,
        ),
        (
            |frame| {
                frame.resources.add.push(Resource::Glyph(GlyphResource {
                    id: 9000,
                    commands: vec![Command::Move(Point { x: f32::NAN, y: 0.0 })],
                    color_layers: None,
                }));
                let PartKind::Text(text) = &mut first_child(frame).parts[2].kind else { panic!("text") };
                text.glyphs[0].glyph = 9000;
            },
            Skipped::NON_FINITE,
        ),
        (
            |frame| {
                first_child(frame).parts.push(Part {
                    id: 3000,
                    kind: PartKind::Image(ImagePart {
                        image: 9000,
                        source: Rect::new(0.0, 0.0, 1.0, 1.0),
                        dest: Rect::new(0.0, 0.0, 1.0, 1.0),
                        sampling: Sampling::Smooth,
                        addressing: desen_frame::ImageAddress::Clamp,
                    }),
                });
            },
            Skipped::IMAGE,
        ),
        (
            |frame| {
                first_child(frame).blur = 1.0;
            },
            Skipped::NONE,
        ),
        (
            |frame| {
                first_child(frame).filters.push(Filter { kind: FilterKind::Brightness, amount: f32::NAN });
            },
            Skipped::FILTER,
        ),
        (
            |frame| {
                first_child(frame).backdrop = Some(Backdrop {
                    rect: Rect::new(0.0, 0.0, 4.0, 4.0),
                    radii: NO_RADII,
                    blur: 1.0,
                    saturation: 1.0,
                });
            },
            Skipped::NONE,
        ),
        (
            |frame| {
                first_child(frame).transform[0] = f32::NAN;
            },
            Skipped::NON_FINITE,
        ),
        (
            |frame| {
                first_child(frame).clip =
                    Some(Clip { rect: Rect::new(f32::NAN, 0.0, 4.0, 4.0), radii: NO_RADII });
            },
            Skipped::NON_FINITE,
        ),
        (
            |frame| {
                let PartKind::Rect(rect) = &mut first_child(frame).parts[0].kind else { panic!("rect") };
                rect.shadows.push(Shadow {
                    x: 0.0,
                    y: 0.0,
                    blur: f32::MAX,
                    spread: 0.0,
                    color: Rgba8::new(0, 0, 0, 255),
                    inset: false,
                });
            },
            Skipped::SHADOW,
        ),
        (
            |frame| {
                first_child(frame).blur = f32::NAN;
            },
            Skipped::LAYER_BLUR,
        ),
        (
            |frame| {
                first_child(frame).backdrop = Some(Backdrop {
                    rect: Rect::new(0.0, 0.0, 4.0, 4.0),
                    radii: NO_RADII,
                    blur: 1.0,
                    saturation: f32::NAN,
                });
            },
            Skipped::BACKDROP,
        ),
        (
            |frame| {
                // These sanitized inputs do not produce a diagnostic today.
                let PartKind::Rect(rect) = &mut first_child(frame).parts[0].kind else { panic!("rect") };
                rect.radii[0].x = f32::NAN;
                rect.borders.top.width = f32::NAN;
                rect.fill = Some(Paint::Gradient(Gradient {
                    stops: vec![
                        GradientStop { at: 0.0, color: Rgba8::new(255, 0, 0, 255) },
                        GradientStop { at: 1.0, color: Rgba8::new(0, 0, 255, 255) },
                    ],
                    kind: GradientKind::Radial { center: Point { x: 0.0, y: 0.0 }, radius: f32::NAN },
                }));
            },
            Skipped::NONE,
        ),
        (
            |frame| {
                // An inset shadow is considered only after the box intersects
                // damage. Preparation must not move its diagnostics earlier.
                let PartKind::Rect(rect) = &mut first_child(frame).parts[0].kind else { panic!("rect") };
                rect.shadows.push(Shadow {
                    x: f32::NAN,
                    y: 0.0,
                    blur: 0.0,
                    spread: 0.0,
                    color: Rgba8::new(0, 0, 0, 255),
                    inset: true,
                });
            },
            Skipped::NONE,
        ),
        (
            |frame| {
                let child = first_child(frame);
                child.opacity = 0.0;
                child.blur = 1.0;
                let PartKind::Text(text) = &mut child.parts[2].kind else { panic!("text") };
                text.glyphs[0].glyph = 9000;
            },
            Skipped::NONE,
        ),
    ];
    for (index, (configure, skipped)) in cases.iter().enumerate() {
        let mut first = fixture();
        first_child(&mut first).transform[2] = WIDTH as f32 + 100.0;
        configure(&mut first);
        let mut single = first.clone();
        single.resources.add.clear();
        // The single rectangle and all fragments have the same bounding box.
        single.damage = vec![Rect::new(4.0, 1.0, WIDTH as f32 - 12.0, 46.0)];
        let multi = fragmented(single.clone());
        let (_, reports) = check_sequence(&[first, single, multi]);
        assert_eq!(reports[1], reports[2], "single/multi report for offscreen case {index}");
        assert_eq!(reports[0].skipped, *skipped, "full-frame offscreen diagnostic case {index}");
        assert_eq!(reports[1].skipped, *skipped, "offscreen diagnostic case {index}");
    }
}

fn check_deep_preparation() {
    std::thread::Builder::new()
        .stack_size(256 << 10)
        .spawn(|| {
            let mut frame = fixture();
            // Build, prepare, paint and dispose of a deep source without recursion.
            // The partial render activates preparation; the full render does not.
            for level in 0..5000 {
                let mut parent = Layer::plain(10_000 + level * 2);
                parent
                    .parts
                    .push(Part { id: 10_001 + level * 2, kind: PartKind::Layer(Box::new(frame.root)) });
                frame.root = parent;
            }
            let mut subject = Renderer::new();
            let mut oracle = Renderer::without_preparation();
            let mut pixels = vec![211; WIDTH as usize * HEIGHT as usize * 4];
            let mut expected = pixels.clone();
            let mut results = Vec::new();
            for partial in [false, true, true] {
                if partial {
                    frame = fragmented(frame);
                    frame.resources.add.clear();
                }
                let report = subject.render(&frame, &mut pixels).unwrap();
                let expected_report = oracle.render(&frame, &mut expected).unwrap();
                results.push((
                    pixels == expected,
                    report,
                    expected_report,
                    subject.glyph_count(),
                    oracle.glyph_count(),
                ));
            }
            let mut layers = vec![std::mem::replace(&mut frame.root, Layer::plain(1))];
            while let Some(mut layer) = layers.pop() {
                layers.extend(layer.mask.take().map(|mask| *mask));
                for part in layer.parts.drain(..) {
                    if let PartKind::Layer(child) = part.kind {
                        layers.push(*child);
                    }
                }
            }
            for (pixels_match, report, expected_report, glyphs, expected_glyphs) in results {
                assert!(pixels_match, "deep-tree pixels");
                assert_eq!(report, expected_report, "deep-tree report");
                assert_eq!(glyphs, expected_glyphs);
            }
        })
        .unwrap()
        .join()
        .unwrap();
}

#[test]
fn fragmented_damage_culls_parts_after_exact_pixel_oracles() {
    let first = fixture();
    let mut changed = fragmented(first.clone());
    changed.resources.add.clear();
    let (work, _) = check_sequence(&[first.clone(), changed.clone(), changed.clone()]);
    let mut fallbacks = Vec::new();

    let mut shadow = changed.clone();
    let PartKind::Rect(shadow_rect) = &mut first_child(&mut shadow).parts[0].kind else { panic!("rect") };
    shadow_rect.bounds = Rect::new(0.0, 14.0, 2.0, 6.0);
    shadow_rect.shadows.push(Shadow {
        x: 6.0,
        y: 0.0,
        blur: 4.0,
        spread: 0.5,
        color: Rgba8::new(0, 0, 0, 190),
        inset: false,
    });
    fallbacks.push(shadow);

    let mut clipped = changed.clone();
    first_child(&mut clipped).clip =
        Some(Clip { rect: Rect::new(3.25, 2.0, 6.0, 40.0), radii: [Point { x: 2.0, y: 2.0 }; 4] });
    fallbacks.push(clipped);
    let mut bordered = changed.clone();
    let PartKind::Rect(border_rect) = &mut first_child(&mut bordered).parts[0].kind else { panic!("rect") };
    border_rect.radii = [Point { x: 2.25, y: 3.5 }; 4];
    border_rect.borders = Borders::uniform(Border {
        width: 1.5,
        style: BorderStyle::Dashed,
        paint: Paint::Gradient(Gradient {
            stops: vec![
                GradientStop { at: 0.0, color: Rgba8::new(120, 0, 200, 170) },
                GradientStop { at: 1.0, color: Rgba8::new(30, 180, 20, 255) },
            ],
            kind: GradientKind::Linear { from: Point { x: 2.0, y: 2.0 }, to: Point { x: 12.0, y: 42.0 } },
        }),
    });
    fallbacks.push(bordered);
    let mut isolated = changed.clone();
    let child = first_child(&mut isolated);
    child.opacity = 0.65;
    child.blend = Blend::Multiply;
    let mut mask = Layer::plain(2000);
    mask.parts.push(rect(2001, Rect::new(0.0, 0.0, 8.0, 40.0), Rgba8::new(255, 255, 255, 170)));
    child.mask = Some(Box::new(mask));
    fallbacks.push(isolated);

    let mut unsupported = changed.clone();
    let child = first_child(&mut unsupported);
    child.transform[2] = WIDTH as f32 + 100.0;
    child.blur = 2.0;
    child.filters.push(Filter { kind: FilterKind::Brightness, amount: 1.0 });
    child.backdrop =
        Some(Backdrop { rect: Rect::new(0.0, 0.0, 4.0, 4.0), radii: NO_RADII, blur: 1.0, saturation: 1.0 });
    fallbacks.push(unsupported);
    let mut invalid = changed.clone();
    first_child(&mut invalid).transform[0] = f32::NAN;
    fallbacks.push(invalid);
    let mut horizon = changed.clone();
    first_child(&mut horizon).transform[6] = -0.2;
    fallbacks.push(horizon);
    let mut transformed = changed.clone();
    first_child(&mut transformed).transform = [0.9, 0.05, 0.125, -0.02, 1.1, 0.25, 0.0, 0.0, 1.0];
    fallbacks.push(transformed);
    let mut missing = changed.clone();
    let PartKind::Text(text) = &mut first_child(&mut missing).parts[2].kind else { panic!("text") };
    text.glyphs[0].glyph = 9000;
    fallbacks.push(missing);
    let mut bad_glyph = changed.clone();
    let PartKind::Text(text) = &mut first_child(&mut bad_glyph).parts[2].kind else { panic!("text") };
    text.glyphs[0].x = f32::NAN;
    fallbacks.push(bad_glyph);
    let mut stroke = changed.clone();
    let PartKind::Text(text) = &mut first_child(&mut stroke).parts[2].kind else { panic!("text") };
    text.stroke = Some(TextStroke { paint: Paint::Solid(Rgba8::new(10, 20, 30, 255)), width: 1.0 });
    fallbacks.push(stroke);
    for fallback in fallbacks {
        let mut full = fallback.clone();
        full.damage.clear();
        full.resources.add = first.resources.add.clone();
        check_sequence(&[full, fallback]);
    }

    // The resource remains usable in the frame removing it; later frames
    // retain the missing-glyph report, even outside their damage.
    let mut removed = changed.clone();
    removed.resources.remove.push(100);
    let mut quiet = changed.clone();
    quiet.damage.clear();
    check_sequence(&[first, removed, changed, quiet]);
    check_offscreen_diagnostics();
    check_deep_preparation();
    // Counters are measured on actual paint dispatches, after every output
    // oracle. The old traversal dispatches all 52 parts for each region.
    assert_eq!(
        &work[1..],
        &[REGIONS * 4; 2],
        "each region reaches its background and three overlapping parts"
    );
}
