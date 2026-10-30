use desen_frame::*;
use desen_render_cpu::{RenderError, RenderReport, Renderer};
fn rectangle(id: u64, bounds: Rect, color: Rgba8) -> Part {
    Part {
        id,
        kind: PartKind::Rect(RectPart {
            bounds,
            radii: NO_RADII,
            fill: Some(Paint::Solid(color)),
            borders: Borders::none(),
            shadows: vec![],
        }),
    }
}
fn child(id: u64, layer: Layer) -> Part {
    Part { id, kind: PartKind::Layer(Box::new(layer)) }
}
fn frame(parts: Vec<Part>) -> Frame {
    let mut root = Layer::plain(1);
    root.parts = parts;
    Frame { size: Size { width: 32, height: 32 }, root, resources: Resources::default(), damage: vec![] }
}
fn render(frame: &Frame) -> Result<(Vec<u8>, RenderReport), RenderError> {
    let mut pixels = vec![0; 32 * 32 * 4];
    let report = Renderer::new().render(frame, &mut pixels)?;
    Ok((pixels, report))
}
fn pixel(pixels: &[u8], x: usize, y: usize) -> [u8; 4] {
    let i = (y * 32 + x) * 4;
    [pixels[i], pixels[i + 1], pixels[i + 2], pixels[i + 3]]
}
#[test]
fn layer_gaussian_blurs_actual_premultiplied_channels_once() -> Result<(), RenderError> {
    let mut layer = Layer::plain(2);
    layer.blur = 2.0;
    layer.parts.push(rectangle(3, Rect::new(16.0, 16.0, 1.0, 1.0), Rgba8::new(255, 0, 0, 128)));
    let (pixels, report) = render(&frame(vec![child(4, layer)]))?;
    // sigma1: normalized centre weight0.39905028, squared, times alpha128.
    assert_eq!(pixel(&pixels, 16, 16), [20, 0, 0, 20]);
    assert_eq!(pixel(&pixels, 17, 16), [12, 0, 0, 12]);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    Ok(())
}
#[test]
fn layer_clip_filter_gaussian_mask_opacity_follow_native_order() -> Result<(), RenderError> {
    let mut layer = Layer::plain(2);
    layer.blur = 2.0;
    layer.opacity = 0.5;
    layer.clip = Some(Clip { rect: Rect::new(16.0, 16.0, 1.0, 1.0), radii: NO_RADII });
    layer.filters = vec![Filter { kind: FilterKind::Invert, amount: 1.0 }];
    layer.parts.push(rectangle(3, Rect::new(0.0, 0.0, 32.0, 32.0), Rgba8::new(255, 0, 0, 255)));
    let mut mask = Layer::plain(4);
    mask.parts.push(rectangle(5, Rect::new(0.0, 0.0, 32.0, 32.0), Rgba8::new(0, 0, 0, 128)));
    layer.mask = Some(Box::new(mask));
    let (pixels, report) = render(&frame(vec![child(6, layer)]))?;
    // Clip first makes one pixel; invert makes cyan; blur41; mask21; opacity11.
    assert_eq!(pixel(&pixels, 16, 16), [0, 11, 11, 11]);
    assert!(pixel(&pixels, 17, 16)[3] > 0, "blur may extend beyond the actual clipped source");
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    Ok(())
}
fn backdrop_frame(nested: bool) -> Frame {
    let mut layer = Layer::plain(4);
    layer.backdrop = Some(Backdrop {
        rect: Rect::new(10.0, 10.0, 12.0, 12.0),
        radii: NO_RADII,
        blur: 2.0,
        saturation: 1.0,
    });
    let mut parts = vec![
        rectangle(2, Rect::new(0.0, 0.0, 16.0, 32.0), Rgba8::new(255, 0, 0, 128)),
        rectangle(3, Rect::new(16.0, 0.0, 16.0, 32.0), Rgba8::new(0, 0, 255, 128)),
    ];
    if nested {
        let mut parent = Layer::plain(6);
        parent.opacity = 0.5;
        parent.parts.push(child(5, layer));
        parts.push(child(7, parent));
    } else {
        parts.push(child(5, layer));
    }
    frame(parts)
}
#[test]
fn backdrop_gaussian_replaces_actual_half_alpha_background() -> Result<(), RenderError> {
    let (pixels, report) = render(&backdrop_frame(false))?;
    assert_eq!(pixel(&pixels, 16, 16), [38, 0, 90, 128]);
    assert_eq!(pixel(&pixels, 25, 16), [0, 0, 128, 128], "actual backdrop shape limits replacement");
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    Ok(())
}
#[test]
fn backdrop_reads_real_lower_ancestors_through_group_opacity() -> Result<(), RenderError> {
    let (pixels, report) = render(&backdrop_frame(true))?;
    assert_eq!(pixel(&pixels, 16, 16), [19, 0, 109, 128]);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    Ok(())
}
#[test]
fn layer_gaussian_keeps_real_off_viewport_contributors() -> Result<(), RenderError> {
    let mut layer = Layer::plain(2);
    layer.blur = 4.0;
    layer.parts.push(rectangle(3, Rect::new(-2.0, 8.0, 2.0, 16.0), Rgba8::new(255, 0, 0, 255)));
    let (pixels, report) = render(&frame(vec![child(4, layer)]))?;
    assert!(pixel(&pixels, 0, 16)[3] > 0, "real outside-frame paint contributes through the Gaussian");
    assert_eq!(pixel(&pixels, 0, 16)[0], pixel(&pixels, 0, 16)[3]);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    Ok(())
}
#[test]
fn projective_shadow_uses_actual_local_sampling_and_excludes_box_interior() -> Result<(), RenderError> {
    let mut layer = Layer::plain(2);
    layer.transform = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.01, 0.0, 1.0];
    let mut part = rectangle(3, Rect::new(10.0, 10.0, 8.0, 8.0), Rgba8::new(255, 0, 0, 255));
    if let PartKind::Rect(rect) = &mut part.kind {
        rect.shadows.push(Shadow {
            x: 0.0,
            y: 0.0,
            blur: 4.0,
            spread: 0.0,
            color: Rgba8::new(0, 0, 255, 255),
            inset: false,
        });
    }
    layer.parts.push(part);
    let (pixels, report) = render(&frame(vec![child(4, layer)]))?;
    assert!(
        pixel(&pixels, 17, 12)[2] > 0,
        "a real projective Gaussian shadow extends beyond its projected box"
    );
    assert_eq!(pixel(&pixels, 11, 11), [255, 0, 0, 255]);
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    Ok(())
}
#[test]
fn backdrop_and_layer_gaussian_damage_rebuild_the_true_sampling_halo() -> Result<(), RenderError> {
    let mut before = backdrop_frame(false);
    let mut layer = Layer::plain(8);
    layer.blur = 2.0;
    layer.parts.push(rectangle(9, Rect::new(18.0, 16.0, 1.0, 1.0), Rgba8::new(0, 255, 0, 255)));
    before.root.parts.push(child(10, layer));
    let mut renderer = Renderer::new();
    let mut pixels = vec![0; 32 * 32 * 4];
    renderer.render(&before, &mut pixels)?;
    assert!(pixel(&pixels, 19, 16)[1] > 0, "real Gaussian neighbour precedes damage comparison");
    let mut after = before.clone();
    after.root.parts[0] = rectangle(2, Rect::new(0.0, 0.0, 16.0, 32.0), Rgba8::new(0, 255, 0, 128));
    after.damage = vec![Rect::new(0.0, 0.0, 22.0, 32.0)];
    let report = renderer.render(&after, &mut pixels)?;
    let (expected, _) = render(&after)?;
    for y in 10..22 {
        for x in 10..22 {
            assert_eq!(pixel(&pixels, x, y), pixel(&expected, x, y), "{x},{y}");
        }
    }
    assert!(report.skipped.is_empty(), "{:?}", report.skipped);
    Ok(())
}
