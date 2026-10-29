use desen_frame::*;
use desen_render_cpu::{Renderer, Skipped};

fn image(id: u64, width: u32, pixels: &[u8]) -> Resource {
    Resource::Image(ImageResource { id, width, height: 1, pixels: pixels.to_vec() })
}

fn frame(width: u32, height: u32, source: Rect, dest: Rect, sampling: Sampling) -> Frame {
    let mut root = Layer::plain(1);
    root.parts.push(Part {
        id: 2,
        kind: PartKind::Image(ImagePart {
            image: 3,
            source,
            dest,
            sampling,
            addressing: desen_frame::ImageAddress::Clamp,
        }),
    });
    Frame {
        size: Size { width, height },
        root,
        resources: Resources::default(),
        damage: vec![Rect::new(0.0, 0.0, width as f32, height as f32)],
    }
}

#[test]
fn image_pixels_are_premultiplied_and_resources_survive_frames() {
    let mut f =
        frame(2, 1, Rect::new(0.0, 0.0, 2.0, 1.0), Rect::new(0.0, 0.0, 2.0, 1.0), Sampling::Pixelated);
    let expected = [128, 0, 0, 128, 0, 255, 0, 255];
    f.resources.add.push(image(3, 2, &expected));
    let mut r = Renderer::new();
    let mut pixels = [0; 8];
    let report = r.render(&f, &mut pixels).unwrap();
    assert_eq!(pixels, expected);
    assert!(!report.skipped.contains(Skipped::IMAGE));
    f.resources.add.clear();
    r.invalidate();
    r.render(&f, &mut pixels).unwrap();
    assert_eq!(pixels, expected);
    f.root.parts.clear();
    f.resources.remove.push(3);
    r.render(&f, &mut pixels).unwrap();
    assert_eq!(pixels, [0; 8]);
    f.resources.remove.clear();
    f.root.parts.push(Part {
        id: 4,
        kind: PartKind::Image(ImagePart {
            image: 3,
            source: Rect::new(0.0, 0.0, 2.0, 1.0),
            dest: Rect::new(0.0, 0.0, 2.0, 1.0),
            sampling: Sampling::Pixelated,
            addressing: desen_frame::ImageAddress::Clamp,
        }),
    });
    let report = r.render(&f, &mut pixels).unwrap();
    assert!(report.skipped.contains(Skipped::IMAGE));
    assert_eq!(pixels, [0; 8]);
}

#[test]
fn cropped_smooth_images_do_not_bleed_adjacent_texels() {
    let mut f = frame(4, 1, Rect::new(1.0, 0.0, 1.0, 1.0), Rect::new(0.0, 0.0, 4.0, 1.0), Sampling::Smooth);
    f.resources.add.push(image(3, 3, &[255, 0, 0, 255, 0, 255, 0, 255, 0, 0, 255, 255]));
    let mut pixels = [0; 16];
    Renderer::new().render(&f, &mut pixels).unwrap();
    assert_eq!(pixels, [0, 255, 0, 255].repeat(4).as_slice());
}

#[test]
fn smooth_sampling_interpolates_premultiplied_color_and_alpha() {
    let mut f = frame(1, 1, Rect::new(0.0, 0.0, 2.0, 1.0), Rect::new(0.0, 0.0, 1.0, 1.0), Sampling::Smooth);
    f.resources.add.push(image(3, 2, &[128, 0, 0, 128, 0, 0, 255, 255]));
    let mut pixels = [0; 4];
    Renderer::new().render(&f, &mut pixels).unwrap();
    assert_eq!(pixels, [64, 0, 128, 192]);
}

#[test]
fn images_follow_projective_layers_and_clips() {
    let mut f =
        frame(4, 2, Rect::new(0.0, 0.0, 1.0, 1.0), Rect::new(0.0, 0.0, 4.0, 2.0), Sampling::Pixelated);
    f.resources.add.push(image(3, 1, &[20, 40, 60, 255]));
    f.root.transform = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.1, 0.0, 1.0];
    f.root.clip = Some(Clip { rect: Rect::new(0.0, 0.0, 2.0, 2.0), radii: NO_RADII });
    let mut pixels = [0; 32];
    Renderer::new().render(&f, &mut pixels).unwrap();
    assert_eq!(&pixels[..4], &[20, 40, 60, 255]);
    assert_eq!(&pixels[12..16], &[0; 4]);
    assert!(pixels.chunks_exact(4).any(|p| p[3] > 0 && p[3] < 255), "projective clip edge is antialiased");
}

#[test]
fn images_composite_inside_group_opacity() {
    let mut f =
        frame(1, 1, Rect::new(0.0, 0.0, 1.0, 1.0), Rect::new(0.0, 0.0, 1.0, 1.0), Sampling::Pixelated);
    f.resources.add.push(image(3, 1, &[128, 64, 32, 128]));
    f.root.opacity = 0.5;
    let mut pixels = [0; 4];
    Renderer::new().render(&f, &mut pixels).unwrap();
    assert_eq!(pixels, [64, 32, 16, 64]);
}

#[test]
fn image_damage_matches_full_repaint_and_preserves_other_pixels() {
    let mut f = frame(6, 2, Rect::new(0.0, 0.0, 2.0, 1.0), Rect::new(0.25, 0.0, 5.5, 2.0), Sampling::Smooth);
    f.resources.add.push(image(3, 2, &[255, 0, 0, 255, 0, 0, 255, 255]));
    let mut r = Renderer::new();
    let mut partial = [0; 48];
    r.render(&f, &mut partial).unwrap();
    assert!(partial.iter().any(|v| *v != 0));
    let original = partial;
    f.resources.add.clear();
    f.damage = vec![Rect::new(1.0, 0.0, 1.0, 1.0), Rect::new(4.0, 1.0, 1.0, 1.0)];
    r.render(&f, &mut partial).unwrap();
    assert_eq!(partial, original);
    r.invalidate();
    let mut full = [0; 48];
    r.render(&f, &mut full).unwrap();
    assert_eq!(partial, full);
}

#[test]
fn malformed_image_replacement_cannot_expose_old_pixels_or_panic() {
    let mut f =
        frame(1, 1, Rect::new(0.0, 0.0, 1.0, 1.0), Rect::new(0.0, 0.0, 1.0, 1.0), Sampling::Pixelated);
    f.resources.add.push(image(3, 1, &[10, 20, 30, 255]));
    let mut r = Renderer::new();
    let mut pixels = [0; 4];
    r.render(&f, &mut pixels).unwrap();
    assert_eq!(pixels, [10, 20, 30, 255]);
    f.resources.add =
        vec![Resource::Image(ImageResource { id: 3, width: u32::MAX, height: u32::MAX, pixels: vec![] })];
    let report = r.render(&f, &mut pixels).unwrap();
    assert_eq!(pixels, [0; 4]);
    assert!(report.skipped.contains(Skipped::IMAGE));
}
