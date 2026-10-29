use desen_frame::*;
use desen_render_cpu::Renderer;

#[test]
fn smooth_minification_averages_every_covered_texel() {
    let mut root = Layer::plain(1);
    root.parts.push(Part {
        id: 2,
        kind: PartKind::Image(ImagePart {
            image: 3,
            source: Rect::new(0.0, 0.0, 4.0, 1.0),
            dest: Rect::new(0.0, 0.0, 1.0, 1.0),
            sampling: Sampling::Smooth,
            addressing: desen_frame::ImageAddress::Clamp,
        }),
    });
    let frame = Frame {
        size: Size { width: 1, height: 1 },
        root,
        resources: Resources {
            add: vec![Resource::Image(ImageResource {
                id: 3,
                width: 4,
                height: 1,
                pixels: vec![128, 0, 0, 128, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 255, 255],
            })],
            remove: vec![],
        },
        damage: vec![],
    };
    let mut pixels = [0; 4];
    Renderer::new().render(&frame, &mut pixels).unwrap();
    assert_eq!(pixels, [32, 0, 64, 96], "all four texels contribute when shrinking");
}
