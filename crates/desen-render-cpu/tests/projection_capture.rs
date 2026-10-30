#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

//! The neutral BASE API returns None after the real ordinary render.
//! Missing capture is the first boundary; deeper pixels are current-positive.
use desen_frame::{
    Backdrop, Borders, Clip, Frame, ImageAddress, ImagePart, ImageResource, Layer, MediaResource, NO_RADII,
    Paint, Part, PartKind, Rect, RectPart, Resource, Resources, Rgba8, Sampling, Size,
};
use desen_render_cpu::{MediaError, PixelRect, Renderer};

fn rect(id: u64, bounds: Rect, color: Rgba8) -> Part {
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
fn scene() -> Frame {
    let mut root = Layer::plain(1);
    root.parts.push(rect(2, Rect::new(0.0, 0.0, 4.0, 2.0), Rgba8::new(0, 0, 255, 255)));
    Frame {
        size: Size { width: 4, height: 2 },
        root,
        resources: Resources::default(),
        damage: vec![Rect::new(0.0, 0.0, 4.0, 2.0)],
    }
}
fn image_projection() -> Layer {
    let mut layer = Layer::plain(20);
    layer.opacity = 0.6;
    layer.parts.push(Part {
        id: 21,
        kind: PartKind::Image(ImagePart {
            image: 50,
            source: Rect::new(0.0, 0.0, 1.0, 1.0),
            dest: Rect::new(1.0, 0.0, 2.0, 2.0),
            sampling: Sampling::Pixelated,
            addressing: ImageAddress::Clamp,
        }),
    });
    layer
}
#[test]
fn detached_projection_uses_the_current_decoder_owner_without_replaying_resources_or_changing_window() {
    let mut frame = scene();
    frame.resources.add.push(Resource::Media(MediaResource { id: 50, width: 1, height: 1 }));
    let mut renderer = Renderer::new();
    let mut pixels = vec![0; 32];
    renderer.render(&frame, &mut pixels).unwrap();
    renderer
        .render_media(
            &frame,
            ImageResource { id: 50, width: 1, height: 1, pixels: vec![255, 0, 0, 255] },
            &mut pixels,
        )
        .unwrap();
    let before = pixels.clone();
    let projection = image_projection();
    let frozen = renderer
        .capture_projection(&frame, &mut pixels, &projection, PixelRect::new(1, 0, 3, 2))
        .unwrap()
        .expect("the actual detached decoder-backed projection");
    assert_eq!(pixels, before, "a reservation must never paint its preview into the window");
    assert_eq!(frozen.layer, 20);
    assert_eq!(frozen.bounds, PixelRect::new(1, 0, 3, 2));
    assert_eq!(frozen.pixels, [153, 0, 0, 153].repeat(4));
    renderer
        .render_media(
            &frame,
            ImageResource { id: 50, width: 1, height: 1, pixels: vec![0, 255, 0, 255] },
            &mut pixels,
        )
        .unwrap();
    let green = renderer
        .capture_projection(&frame, &mut pixels, &projection, PixelRect::new(1, 0, 3, 2))
        .unwrap()
        .expect("same actual media owner after decoder delivery");
    assert_eq!(green.pixels, [0, 153, 0, 153].repeat(4));
    assert_eq!(frozen.pixels, [153, 0, 0, 153].repeat(4), "press bitmap is immutable");
    let mut release = frame.clone();
    release.resources = Resources { add: vec![], remove: vec![50] };
    renderer.render(&release, &mut pixels).unwrap();
    assert_eq!(
        renderer.render_media(
            &release,
            ImageResource { id: 50, width: 1, height: 1, pixels: vec![255, 0, 0, 255] },
            &mut pixels
        ),
        Err(MediaError::UnknownResource(50))
    );
    assert!(
        renderer
            .capture_projection(&release, &mut pixels, &projection, PixelRect::new(1, 0, 3, 2))
            .unwrap()
            .is_none(),
        "same-frame removed resources cannot reappear by replaying adds"
    );
    assert_eq!(pixels, before);
}
#[test]
fn detached_backdrop_matches_the_existing_last_m2_layer_over_the_actual_completed_window() {
    let mut frame = scene();
    frame.root.parts.push(rect(3, Rect::new(1.0, 0.0, 2.0, 2.0), Rgba8::new(0, 255, 0, 255)));
    let mut projection = Layer::plain(20);
    projection.opacity = 0.6;
    projection.backdrop =
        Some(Backdrop { rect: Rect::new(1.0, 0.0, 2.0, 2.0), radii: NO_RADII, blur: 0.0, saturation: 0.0 });
    let mut reference = frame.clone();
    reference.root.parts.push(Part { id: 19, kind: PartKind::Layer(Box::new(projection.clone())) });
    // Test oracle only: the already-shipping ordinary end-of-window M2 path.
    let (_, expected) =
        Renderer::new().render_capture(&reference, &mut [0; 32], 20, PixelRect::new(1, 0, 3, 2)).unwrap();
    let mut renderer = Renderer::new();
    let mut pixels = vec![0; 32];
    renderer.render(&frame, &mut pixels).unwrap();
    let before = pixels.clone();
    let actual = renderer
        .capture_projection(&frame, &mut pixels, &projection, PixelRect::new(1, 0, 3, 2))
        .unwrap()
        .expect("actual completed-window backdrop projection");
    assert_eq!(Some(actual), expected);
    assert_eq!(pixels, before);
}
#[test]
fn detached_mask_keeps_complete_signed_bounds_and_preserves_normal_damage_and_opaque_state() {
    let frame = scene();
    let mut projection = Layer::plain(20);
    projection.opacity = 0.6;
    projection.transform = [1.0, 0.0, -2.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    projection.parts.push(rect(21, Rect::new(0.0, 0.0, 6.0, 2.0), Rgba8::new(255, 0, 0, 255)));
    projection.clip = Some(Clip { rect: Rect::new(0.0, 0.0, 6.0, 2.0), radii: NO_RADII });
    let mut mask = Layer::plain(30);
    mask.parts.push(rect(31, Rect::new(0.0, 0.0, 4.0, 2.0), Rgba8::new(255, 255, 255, 255)));
    projection.mask = Some(Box::new(mask));
    let mut renderer = Renderer::new();
    let mut pixels = vec![0; 32];
    renderer.render(&frame, &mut pixels).unwrap();
    let before = pixels.clone();
    let bounds = PixelRect::new(-2, 0, 4, 2);
    let actual = renderer
        .capture_projection(&frame, &mut pixels, &projection, bounds)
        .unwrap()
        .expect("complete actual projected mask beyond the window edge");
    assert_eq!(actual.bounds, PixelRect::new(-2, 0, 2, 2));
    assert_eq!(actual.pixels, [153, 0, 0, 153].repeat(8));
    assert_eq!(pixels, before);
    assert!(renderer.pixels_opaque(PixelRect::new(0, 0, 4, 2)));
    assert!(
        renderer.capture_projection(&frame, &mut pixels, &Layer::plain(90), bounds).unwrap().is_none(),
        "a plain projection must not paint directly into the real window"
    );
    assert_eq!(pixels, before);
    let mut unchanged = frame.clone();
    unchanged.resources = Resources::default();
    unchanged.damage.clear();
    let report = renderer.render(&unchanged, &mut pixels).unwrap();
    assert!(report.painted.is_empty(), "capture must not invalidate ordinary damage retention");
    assert_eq!(pixels, before);
}
