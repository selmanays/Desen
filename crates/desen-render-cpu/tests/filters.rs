use desen_frame::*;
use desen_render_cpu::{RenderError, RenderReport, Renderer, Skipped};

fn filtered(color: Rgba8, filters: Vec<Filter>) -> Result<([u8; 4], RenderReport), RenderError> {
    let mut root = Layer::plain(1);
    root.filters = filters;
    root.parts.push(Part {
        id: 2,
        kind: PartKind::Rect(RectPart {
            bounds: Rect::new(0.0, 0.0, 1.0, 1.0),
            radii: NO_RADII,
            fill: Some(Paint::Solid(color)),
            borders: Borders::none(),
            shadows: vec![],
        }),
    });
    let frame =
        Frame { size: Size { width: 1, height: 1 }, root, resources: Resources::default(), damage: vec![] };
    let mut pixels = [0; 4];
    let report = Renderer::new().render(&frame, &mut pixels)?;
    Ok((pixels, report))
}

#[test]
fn brightness_filters_straight_color_and_preserves_alpha() -> Result<(), RenderError> {
    let (pixels, report) =
        filtered(Rgba8::new(100, 50, 20, 128), vec![Filter { kind: FilterKind::Brightness, amount: 2.0 }])?;
    assert_eq!(pixels, [100, 50, 20, 128]);
    assert!(!report.skipped.contains(Skipped::FILTER));
    Ok(())
}

#[test]
fn contrast_filters_straight_color_and_preserves_alpha() -> Result<(), RenderError> {
    let (pixels, report) =
        filtered(Rgba8::new(255, 0, 0, 128), vec![Filter { kind: FilterKind::Contrast, amount: 0.0 }])?;
    assert_eq!(pixels, [64, 64, 64, 128]);
    assert!(!report.skipped.contains(Skipped::FILTER));
    Ok(())
}

#[test]
fn grayscale_filters_straight_color_and_preserves_alpha() -> Result<(), RenderError> {
    let (pixels, report) =
        filtered(Rgba8::new(255, 0, 0, 128), vec![Filter { kind: FilterKind::Grayscale, amount: 1.0 }])?;
    assert_eq!(pixels, [27, 27, 27, 128]);
    assert!(!report.skipped.contains(Skipped::FILTER));
    Ok(())
}

#[test]
fn hue_rotation_filters_straight_color_and_preserves_alpha() -> Result<(), RenderError> {
    let (pixels, report) =
        filtered(Rgba8::new(255, 0, 0, 128), vec![Filter { kind: FilterKind::HueRotate, amount: 180.0 }])?;
    assert_eq!(pixels, [0, 55, 55, 128]);
    assert!(!report.skipped.contains(Skipped::FILTER));
    Ok(())
}

#[test]
fn invert_filters_straight_color_and_preserves_alpha() -> Result<(), RenderError> {
    let (pixels, report) =
        filtered(Rgba8::new(255, 0, 0, 128), vec![Filter { kind: FilterKind::Invert, amount: 1.0 }])?;
    assert_eq!(pixels, [0, 128, 128, 128]);
    assert!(!report.skipped.contains(Skipped::FILTER));
    Ok(())
}

#[test]
fn saturation_filters_straight_color_and_preserves_alpha() -> Result<(), RenderError> {
    let (pixels, report) =
        filtered(Rgba8::new(255, 0, 0, 128), vec![Filter { kind: FilterKind::Saturate, amount: 0.0 }])?;
    assert_eq!(pixels, [27, 27, 27, 128]);
    assert!(!report.skipped.contains(Skipped::FILTER));
    Ok(())
}

#[test]
fn sepia_filters_straight_color_and_preserves_alpha() -> Result<(), RenderError> {
    let (pixels, report) =
        filtered(Rgba8::new(255, 0, 0, 128), vec![Filter { kind: FilterKind::Sepia, amount: 1.0 }])?;
    assert_eq!(pixels, [50, 45, 35, 128]);
    assert!(!report.skipped.contains(Skipped::FILTER));
    Ok(())
}

#[test]
fn filter_list_order_is_preserved() -> Result<(), RenderError> {
    let color = Rgba8::new(100, 50, 20, 128);
    let a = vec![
        Filter { kind: FilterKind::Brightness, amount: 2.0 },
        Filter { kind: FilterKind::Invert, amount: 1.0 },
    ];
    let b = vec![a[1], a[0]];
    let (forward, _) = filtered(color, a)?;
    let (backward, _) = filtered(color, b)?;
    assert_eq!(forward, [28, 78, 108, 128]);
    assert_ne!(forward, backward);
    Ok(())
}
