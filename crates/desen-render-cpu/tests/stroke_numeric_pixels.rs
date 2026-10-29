use desen_frame::*;
use desen_render_cpu::{Renderer, Skipped};
fn line(y: f32) -> Vec<Command> {
    vec![Command::Move(Point { x: 2.0, y }), Command::Line(Point { x: 10.0, y })]
}
fn part(commands: Vec<Command>, dash: Vec<f32>, offset: f32) -> Part {
    Part {
        id: 2,
        kind: PartKind::Path(PathPart {
            commands,
            fill_rule: FillRule::NonZero,
            fill: None,
            stroke: Some(Stroke {
                paint: Paint::Solid(Rgba8::new(0, 255, 0, 255)),
                width: 2.0,
                cap: LineCap::Butt,
                join: LineJoin::Miter,
                miter: 4.0,
                dash,
                offset,
            }),
        }),
    }
}
fn render(
    part: Part,
    resources: Resources,
) -> Result<(Vec<u8>, desen_render_cpu::RenderReport), desen_render_cpu::RenderError> {
    let mut root = Layer::plain(1);
    root.parts.push(part);
    let frame = Frame { size: Size { width: 12, height: 12 }, root, resources, damage: Vec::new() };
    let mut pixels = vec![0; 12 * 12 * 4];
    let report = Renderer::new().render(&frame, &mut pixels)?;
    Ok((pixels, report))
}
fn pixel(p: &[u8], x: usize, y: usize) -> &[u8] {
    &p[(y * 12 + x) * 4..(y * 12 + x + 1) * 4]
}
fn a_subnormal_dash_period_keeps_its_real_average_after_seven_pixels()
-> Result<(), desen_render_cpu::RenderError> {
    let (p, report) = render(part(line(4.0), vec![1e-38, 1e-38], 0.0), Resources::default())?;
    let v = pixel(&p, 9, 4);
    assert_eq!(v[0], 0);
    assert!((127..=128).contains(&v[1]), "actual subnormal-period coverage {v:?}");
    assert_eq!(v[2], 0);
    assert_eq!(v[1], v[3]);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    Ok(())
}
#[test]
fn a_large_finite_dash_offset_is_reduced_before_pixel_span_integration()
-> Result<(), desen_render_cpu::RenderError> {
    let (p, report) = render(part(line(4.0), vec![1.0, 1.0], 1e20), Resources::default())?;
    assert_eq!(pixel(&p, 3, 4), [0, 0, 0, 0], "the actual even integral offset preserves this gap");
    assert_eq!(pixel(&p, 2, 4), [0, 255, 0, 255]);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    a_subnormal_dash_period_keeps_its_real_average_after_seven_pixels()?;
    Ok(())
}
#[test]
fn an_unrelated_contour_cannot_fill_another_contours_dash_gap() -> Result<(), desen_render_cpu::RenderError> {
    let mut commands = line(4.0);
    commands.extend([Command::Move(Point { x: 4.0, y: 8.0 }), Command::Line(Point { x: 12.0, y: 8.0 })]);
    let (p, report) = render(part(commands, vec![2.0, 2.0], 0.0), Resources::default())?;
    assert_eq!(pixel(&p, 5, 4), [0, 0, 0, 0], "only this contour owns this sample");
    assert_eq!(pixel(&p, 2, 4), [0, 255, 0, 255]);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    let (p, _) = render(part(line(4.5), vec![2.0, 2.0], 0.0), Resources::default())?;
    assert_eq!(pixel(&p, 2, 3), [0, 128, 0, 128], "the exact-area edge is not attenuated twice");
    Ok(())
}
#[test]
fn a_subnormal_em_size_retains_a_finite_actual_layer_pixel_stroke()
-> Result<(), desen_render_cpu::RenderError> {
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
            size: 1e-40,
            paint: Paint::Solid(Rgba8::new(0, 0, 255, 255)),
            stroke: Some(TextStroke { paint: Paint::Solid(Rgba8::new(255, 0, 0, 255)), width: 2.0 }),
        }),
    };
    let (p, report) = render(part, Resources { add: vec![Resource::Glyph(glyph)], remove: Vec::new() })?;
    assert_eq!(pixel(&p, 2, 2), [255, 0, 0, 255]);
    assert!(!report.skipped.contains(Skipped::NON_FINITE));
    assert!(!report.skipped.contains(Skipped::STROKE));
    Ok(())
}
