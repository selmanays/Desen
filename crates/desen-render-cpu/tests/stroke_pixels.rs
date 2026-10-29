use desen_frame::*;
use desen_render_cpu::{Renderer, Skipped};
fn path(stroke: Stroke) -> Part {
    Part {
        id: 2,
        kind: PartKind::Path(PathPart {
            commands: vec![Command::Move(Point { x: 2.0, y: 4.0 }), Command::Line(Point { x: 10.0, y: 4.0 })],
            fill_rule: FillRule::NonZero,
            fill: None,
            stroke: Some(stroke),
        }),
    }
}
fn stroke(cap: LineCap, dash: Vec<f32>) -> Stroke {
    Stroke {
        paint: Paint::Solid(Rgba8::new(0, 255, 0, 255)),
        width: 2.0,
        cap,
        join: LineJoin::Miter,
        miter: 4.0,
        dash,
        offset: 0.0,
    }
}
fn render(
    part: Part,
    resources: Resources,
) -> Result<(Vec<u8>, desen_render_cpu::RenderReport), desen_render_cpu::RenderError> {
    let mut root = Layer::plain(1);
    root.parts.push(part);
    let f = Frame { size: Size { width: 12, height: 8 }, root, resources, damage: Vec::new() };
    let mut p = vec![0; 12 * 8 * 4];
    let report = Renderer::new().render(&f, &mut p)?;
    Ok((p, report))
}
fn pixel(p: &[u8], x: usize, y: usize) -> &[u8] {
    &p[(y * 12 + x) * 4..(y * 12 + x + 1) * 4]
}
#[test]
fn path_stroke_has_real_square_caps_and_no_fill() -> Result<(), desen_render_cpu::RenderError> {
    let (p, report) = render(path(stroke(LineCap::Square, Vec::new())), Resources::default())?;
    assert_eq!(pixel(&p, 1, 4), [0, 255, 0, 255]);
    assert_eq!(pixel(&p, 0, 4), [0, 0, 0, 0]);
    assert_eq!(pixel(&p, 5, 4), [0, 255, 0, 255]);
    assert!(!report.skipped.contains(Skipped::STROKE));
    Ok(())
}
#[test]
fn path_stroke_dash_uses_authored_lengths_and_preserves_gaps() -> Result<(), desen_render_cpu::RenderError> {
    let (p, report) = render(path(stroke(LineCap::Butt, vec![2.0, 2.0])), Resources::default())?;
    assert_eq!(pixel(&p, 2, 4), [0, 255, 0, 255]);
    assert_eq!(pixel(&p, 4, 4), [0, 0, 0, 0]);
    assert_eq!(pixel(&p, 6, 4), [0, 255, 0, 255]);
    assert!(!report.skipped.contains(Skipped::STROKE));
    Ok(())
}
#[test]
fn text_stroke_width_stays_in_layer_pixels_at_real_glyph_size() -> Result<(), desen_render_cpu::RenderError> {
    let glyph = GlyphResource {
        id: 7,
        commands: vec![
            Command::Move(Point { x: 0.0, y: 0.0 }),
            Command::Line(Point { x: 1.0, y: 0.0 }),
            Command::Line(Point { x: 1.0, y: 1.0 }),
            Command::Line(Point { x: 0.0, y: 1.0 }),
            Command::Close,
        ],
        color_layers: None,
    };
    let part = Part {
        id: 2,
        kind: PartKind::Text(TextPart {
            glyphs: vec![PositionedGlyph { glyph: 7, x: 3.0, y: 2.0 }],
            size: 4.0,
            paint: Paint::Solid(Rgba8::new(0, 0, 255, 255)),
            stroke: Some(TextStroke { paint: Paint::Solid(Rgba8::new(255, 0, 0, 255)), width: 2.0 }),
        }),
    };
    let (p, report) = render(part, Resources { add: vec![Resource::Glyph(glyph)], remove: Vec::new() })?;
    assert_eq!(pixel(&p, 2, 4), [255, 0, 0, 255]);
    assert_eq!(pixel(&p, 4, 3), [0, 0, 255, 255]);
    assert_eq!(pixel(&p, 1, 4), [0, 0, 0, 0]);
    assert!(!report.skipped.contains(Skipped::STROKE));
    Ok(())
}

#[test]
fn subpixel_dash_period_has_real_average_coverage_without_expanding_repetitions()
-> Result<(), desen_render_cpu::RenderError> {
    let (p, report) = render(path(stroke(LineCap::Butt, vec![0.00001, 0.00001])), Resources::default())?;
    let actual = pixel(&p, 5, 4);
    assert_eq!(actual[0], 0);
    assert!((127..=128).contains(&actual[1]), "actual dash coverage {actual:?}");
    assert_eq!(actual[2], 0);
    assert_eq!(actual[1], actual[3]);
    assert!(!report.skipped.contains(Skipped::STROKE));
    Ok(())
}

#[test]
fn zero_only_dash_list_is_a_solid_stroke() -> Result<(), desen_render_cpu::RenderError> {
    let (p, report) = render(path(stroke(LineCap::Butt, vec![0.0, 0.0])), Resources::default())?;
    assert_eq!(pixel(&p, 5, 4), [0, 255, 0, 255]);
    assert!(!report.skipped.contains(Skipped::STROKE));
    assert!(!report.skipped.contains(Skipped::NON_FINITE));
    Ok(())
}
#[test]
fn a_text_run_finishes_all_fills_before_any_stroke() -> Result<(), desen_render_cpu::RenderError> {
    let glyph = GlyphResource {
        id: 7,
        commands: vec![
            Command::Move(Point { x: 0.0, y: 0.0 }),
            Command::Line(Point { x: 1.0, y: 0.0 }),
            Command::Line(Point { x: 1.0, y: 1.0 }),
            Command::Line(Point { x: 0.0, y: 1.0 }),
            Command::Close,
        ],
        color_layers: None,
    };
    let part = Part {
        id: 2,
        kind: PartKind::Text(TextPart {
            glyphs: vec![
                PositionedGlyph { glyph: 7, x: 3.0, y: 2.0 },
                PositionedGlyph { glyph: 7, x: 6.0, y: 2.0 },
            ],
            size: 4.0,
            paint: Paint::Solid(Rgba8::new(0, 0, 255, 255)),
            stroke: Some(TextStroke { paint: Paint::Solid(Rgba8::new(255, 0, 0, 255)), width: 2.0 }),
        }),
    };
    let (p, report) = render(part, Resources { add: vec![Resource::Glyph(glyph)], remove: Vec::new() })?;
    assert_eq!(pixel(&p, 7, 4), [255, 0, 0, 255]);
    assert!(!report.skipped.contains(Skipped::STROKE));
    Ok(())
}
