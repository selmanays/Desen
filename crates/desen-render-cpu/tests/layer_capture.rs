#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

// Root-only exact current controls. The separate API-neutral BASE prefix
// delegates the genuine existing normal render/report and returns None.
// Missing capture is the first assertion boundary; deeper pixels are GREEN-only.
use desen_frame::{
    Backdrop, Borders, Clip, Frame, IDENTITY, ImageAddress, ImagePart, ImageResource, Layer, MediaResource,
    NO_RADII, Paint, Part, PartKind, Rect, RectPart, Resource, Resources, Rgba8, Sampling, Size,
};
use desen_render_cpu::{MediaError, PixelRect, Renderer, Skipped};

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

fn frame(root: Layer, resources: Vec<Resource>, size: Size) -> Frame {
    Frame {
        size,
        root,
        resources: Resources { add: resources, remove: Vec::new() },
        damage: vec![Rect::new(0.0, 0.0, size.width as f32, size.height as f32)],
    }
}

fn at(pixels: &[u8], width: usize, x: usize, y: usize) -> &[u8] {
    &pixels[(y * width + x) * 4..(y * width + x + 1) * 4]
}

#[test]
pub fn current_decoder_pixels_are_captured_without_mutating_window_or_resource_custody() {
    let mut root = Layer::plain(1);
    root.parts.push(rect(2, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(0, 0, 255, 255)));
    let mut preview = Layer::plain(20);
    preview.opacity = 0.6;
    preview.parts.push(Part {
        id: 21,
        kind: PartKind::Image(ImagePart {
            image: 50,
            source: Rect::new(0.0, 0.0, 1.0, 1.0),
            dest: Rect::new(1.0, 1.0, 2.0, 2.0),
            sampling: Sampling::Pixelated,
            addressing: ImageAddress::Clamp,
        }),
    });
    root.parts.push(Part { id: 19, kind: PartKind::Layer(Box::new(preview)) });
    let original = frame(
        root,
        vec![Resource::Media(MediaResource { id: 50, width: 1, height: 1 })],
        Size { width: 4, height: 4 },
    );
    let mut renderer = Renderer::new();
    let mut pixels = vec![0; 64];
    renderer.render(&original, &mut pixels).unwrap();
    renderer
        .render_media(
            &original,
            ImageResource { id: 50, width: 1, height: 1, pixels: vec![255, 0, 0, 255] },
            &mut pixels,
        )
        .unwrap();
    let before = pixels.clone();
    let mut current = original.clone();
    current.resources = Resources::default();
    current.damage.clear();
    let (report, snapshot) =
        renderer.render_capture(&current, &mut pixels, 20, PixelRect::new(1, 1, 3, 3)).unwrap();
    assert_eq!(report.skipped, Skipped::NONE);
    assert_eq!(pixels, before, "capture must not change normal window composition");
    let snapshot = snapshot.expect("the actual painted preview layer");
    assert_eq!(snapshot.layer, 20);
    assert_eq!(snapshot.bounds, PixelRect::new(1, 1, 3, 3));
    assert_eq!(snapshot.pixels, [153, 0, 0, 153].repeat(4));
    assert_eq!(at(&pixels, 4, 1, 1), &[153, 0, 102, 255]);
    renderer
        .render_media(
            &current,
            ImageResource { id: 50, width: 1, height: 1, pixels: vec![0, 255, 0, 255] },
            &mut pixels,
        )
        .unwrap();
    assert_eq!(at(&pixels, 4, 1, 1), &[0, 153, 102, 255]);
    assert_eq!(snapshot.pixels, [153, 0, 0, 153].repeat(4), "bitmap has its own immutable lease");
    let release = Frame {
        root: Layer::plain(60),
        damage: vec![Rect::new(0.0, 0.0, 4.0, 4.0)],
        resources: Resources { add: Vec::new(), remove: vec![50] },
        ..current
    };
    renderer.render(&release, &mut pixels).unwrap();
    assert_eq!(
        renderer.render_media(
            &release,
            ImageResource { id: 50, width: 1, height: 1, pixels: vec![255, 0, 0, 255] },
            &mut pixels,
        ),
        Err(MediaError::UnknownResource(50)),
    );
    assert_eq!(snapshot.pixels, [153, 0, 0, 153].repeat(4));
}

#[test]
pub fn captured_backdrop_uses_real_preceding_pixels_and_excludes_later_foreground() {
    let mut root = Layer::plain(1);
    root.parts.push(rect(2, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(255, 0, 0, 255)));
    let mut preview = Layer::plain(20);
    preview.opacity = 0.6;
    preview.backdrop =
        Some(Backdrop { rect: Rect::new(1.0, 1.0, 2.0, 2.0), radii: NO_RADII, blur: 0.0, saturation: 0.0 });
    root.parts.push(Part { id: 19, kind: PartKind::Layer(Box::new(preview)) });
    root.parts.push(rect(30, Rect::new(1.0, 1.0, 2.0, 2.0), Rgba8::new(0, 255, 0, 255)));
    let source = frame(root, Vec::new(), Size { width: 4, height: 4 });
    let mut actual = vec![0; 64];
    let mut ordinary = vec![0; 64];
    Renderer::new().render(&source, &mut ordinary).unwrap();
    let (report, snapshot) =
        Renderer::new().render_capture(&source, &mut actual, 20, PixelRect::new(1, 1, 3, 3)).unwrap();
    assert_eq!(report.skipped, Skipped::NONE);
    assert_eq!(actual, ordinary, "normal bytes stay unchanged before capture admission");
    let snapshot = snapshot.expect("real backdrop result at layer close");
    assert_eq!(snapshot.bounds, PixelRect::new(1, 1, 3, 3));
    assert_eq!(snapshot.pixels, [32, 32, 32, 153].repeat(4));
    assert_eq!(actual, ordinary);
    assert_eq!(at(&actual, 4, 1, 1), &[0, 255, 0, 255], "a window crop is a different image");
}

#[test]
pub fn actual_mask_clip_and_opacity_define_capture_bounds_without_a_cursor_size_cap() {
    let mut root = Layer::plain(1);
    let mut preview = Layer::plain(20);
    preview.opacity = 0.6;
    preview.clip = Some(Clip { rect: Rect::new(1.0, 1.0, 2.0, 2.0), radii: NO_RADII });
    preview.parts.push(rect(21, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(255, 0, 0, 255)));
    let mut mask = Layer::plain(30);
    mask.parts.push(rect(31, Rect::new(1.0, 1.0, 1.0, 2.0), Rgba8::new(255, 255, 255, 255)));
    preview.mask = Some(Box::new(mask));
    root.parts.push(Part { id: 19, kind: PartKind::Layer(Box::new(preview)) });
    let source = frame(root, Vec::new(), Size { width: 4, height: 4 });
    let mut renderer = Renderer::new();
    let mut pixels = vec![0; 64];
    let mut ordinary = vec![0; 64];
    let normal_report = Renderer::new().render(&source, &mut ordinary).unwrap();
    let (report, snapshot) =
        renderer.render_capture(&source, &mut pixels, 20, PixelRect::new(1, 1, 3, 3)).unwrap();
    assert_eq!(report, normal_report, "the real ordinary report precedes capture admission");
    assert_eq!(pixels, ordinary);
    let snapshot = snapshot.expect("actual clip and mask capture");
    assert_eq!(snapshot.bounds, PixelRect::new(1, 1, 2, 3));
    assert_eq!(snapshot.pixels, [153, 0, 0, 153].repeat(2));
    let before = pixels.clone();
    let (_, missing) =
        renderer.render_capture(&source, &mut pixels, 999, PixelRect::new(1, 1, 3, 3)).unwrap();
    assert!(missing.is_none());
    assert_eq!(pixels, before);
    let (_, plain) = renderer.render_capture(&source, &mut pixels, 1, PixelRect::new(0, 0, 4, 4)).unwrap();
    assert!(plain.is_none(), "no mixed parent pixels or forced isolation");
    assert_eq!(pixels, before);

    let mut root = Layer::plain(100);
    let mut preview = Layer::plain(120);
    preview.opacity = 0.6;
    preview.transform = IDENTITY;
    preview.parts.push(rect(121, Rect::new(0.0, 0.0, 600.0, 1.0), Rgba8::new(255, 0, 0, 255)));
    root.parts.push(Part { id: 119, kind: PartKind::Layer(Box::new(preview)) });
    let large = frame(root, Vec::new(), Size { width: 600, height: 1 });
    let (_, snapshot) =
        renderer.render_capture(&large, &mut vec![0; 2400], 120, PixelRect::new(0, 0, 600, 1)).unwrap();
    let snapshot = snapshot.unwrap();
    assert_eq!(snapshot.bounds, PixelRect::new(0, 0, 600, 1));
    assert_eq!(snapshot.pixels, [153, 0, 0, 153].repeat(600));

    // Actual pre-window bounds survive handoff at either window edge and
    // after the whole real layer has moved past it. No visible-window crop.
    for x in [-3, 3, 5] {
        let mut root = Layer::plain(200);
        root.parts.push(rect(201, Rect::new(0.0, 0.0, 4.0, 2.0), Rgba8::new(0, 0, 255, 255)));
        let mut preview = Layer::plain(220);
        preview.opacity = 0.6;
        preview.transform = [1.0, 0.0, x as f32, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
        preview.parts.push(rect(221, Rect::new(0.0, 0.0, 4.0, 2.0), Rgba8::new(255, 0, 0, 255)));
        root.parts.push(Part { id: 219, kind: PartKind::Layer(Box::new(preview)) });
        let source = frame(root, Vec::new(), Size { width: 4, height: 2 });
        let mut actual = vec![0; 32];
        let mut ordinary = vec![0; 32];
        Renderer::new().render(&source, &mut ordinary).unwrap();
        let (report, snapshot) = Renderer::new()
            .render_capture(&source, &mut actual, 220, PixelRect::new(x, 0, x + 4, 2))
            .unwrap();
        assert_eq!(report.skipped, Skipped::NONE);
        let snapshot = snapshot.expect("complete actual preview across the window edge");
        assert_eq!(snapshot.bounds, PixelRect::new(x, 0, x + 4, 2));
        assert_eq!(snapshot.pixels, [153, 0, 0, 153].repeat(8));
        assert_eq!(actual, ordinary, "capture must retain the normal parent/window clip");
    }
}
