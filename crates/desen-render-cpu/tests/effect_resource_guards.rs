use desen_frame::*;
use desen_render_cpu::{MAX_SIDE, RenderError, Renderer};
fn frame() -> Frame {
    let mut root = Layer::plain(1);
    root.parts.push(Part {
        id: 2,
        kind: PartKind::Rect(RectPart {
            bounds: Rect::new(0.0, 0.0, 1.0, 1.0),
            radii: NO_RADII,
            fill: Some(Paint::Solid(Rgba8::new(255, 0, 0, 255))),
            borders: Borders::none(),
            shadows: vec![],
        }),
    });
    Frame { size: Size { width: 1, height: 1 }, root, resources: Resources::default(), damage: vec![] }
}
#[test]
fn finite_layer_kernel_beyond_cpu_resource_extent_refuses_before_materialization() -> Result<(), RenderError>
{
    let mut huge = frame();
    huge.root.blur = 100_000_000.0;
    let mut renderer = Renderer::new();
    let mut pixels = [0; 4];
    assert_eq!(renderer.render(&huge, &mut pixels), Err(RenderError::TooLarge));
    let valid = frame();
    let report = renderer.render(&valid, &mut pixels)?;
    assert_eq!(pixels, [255, 0, 0, 255]);
    assert!(report.skipped.is_empty());
    Ok(())
}
#[test]
fn projective_kernel_extent_refuses_before_any_projective_tap_discovery() {
    let mut huge = frame();
    huge.root.blur = 100_000_000.0;
    huge.root.transform = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.01, 0.0, 1.0];
    assert_eq!(Renderer::new().render(&huge, &mut [0; 4]), Err(RenderError::TooLarge));
}
#[test]
fn finite_backdrop_kernel_beyond_cpu_resource_extent_refuses_before_snapshot() {
    let mut huge = frame();
    huge.root.backdrop = Some(Backdrop {
        rect: Rect::new(0.0, 0.0, 1.0, 1.0),
        radii: NO_RADII,
        blur: 100_000_000.0,
        saturation: 1.0,
    });
    assert_eq!(Renderer::new().render(&huge, &mut [0; 4]), Err(RenderError::TooLarge));
}
#[test]
fn gaussian_sampling_surface_obeys_existing_cpu_max_side_before_allocation() {
    let mut wide = frame();
    wide.size.width = MAX_SIDE;
    wide.root.blur = 2.0;
    // Only128KiB caller storage. The required nonzero halo exceeds the actual
    // CPU sampling representation; no enormous test allocation is attempted.
    let mut pixels = vec![0; MAX_SIDE as usize * 4];
    assert_eq!(Renderer::new().render(&wide, &mut pixels), Err(RenderError::TooLarge));
}
