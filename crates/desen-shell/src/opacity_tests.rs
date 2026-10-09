use super::*;
use crate::raster::Raster;
use desen_frame::*;
use desen_render_cpu::Renderer;

fn rect(id: u64, bounds: Rect, alpha: u8) -> Part {
    Part {
        id,
        kind: PartKind::Rect(RectPart {
            bounds,
            radii: NO_RADII,
            fill: Some(Paint::Solid(Rgba8::new(91, 37, 19, alpha))),
            borders: Borders::none(),
            shadows: Vec::new(),
        }),
    }
}

fn frame(blend: Blend, mask: u8, alpha: u8) -> Frame {
    let mut root = Layer::plain(1);
    root.parts.push(rect(2, Rect::new(-2.0, -2.0, 40.0, 32.0), alpha));
    let mut child = Layer::plain(3);
    child.opacity = 0.625;
    child.blend = blend;
    child.parts.push(rect(4, Rect::new(6.25, 4.5, 18.5, 13.75), 128));
    if mask != 0 {
        let mut layer = Layer::plain(5);
        layer.parts.push(rect(6, Rect::new(7.5, 3.25, 14.0, 16.5), if mask == 1 { 128 } else { 0 }));
        child.mask = Some(Box::new(layer));
    }
    root.parts.push(Part { id: 7, kind: PartKind::Layer(Box::new(child)) });
    Frame {
        size: Size { width: 32, height: 24 },
        root,
        resources: Resources::default(),
        damage: vec![Rect::new(0.0, 0.0, 32.0, 24.0)],
    }
}

fn present(
    renderer: &mut Renderer,
    frame: &Frame,
    premultiplied: &mut Vec<u8>,
    actual: &mut Vec<u8>,
    expected: &mut Vec<u8>,
    known: bool,
) {
    let len = frame.size.width as usize * frame.size.height as usize * 4;
    let resized = premultiplied.len() != len;
    premultiplied.resize(len, 0);
    actual.resize(len, 0);
    expected.resize(len, 0);
    Raster::render(renderer, frame, premultiplied);
    let damage = if resized {
        vec![PixelRect { x: 0, y: 0, width: frame.size.width, height: frame.size.height }]
    } else {
        frame.damage.iter().filter_map(|r| pixel_rect(*r, frame.size)).collect()
    };
    for area in damage {
        ALPHA_INSPECTIONS.with(|n| n.set(0));
        present_rect(premultiplied, actual, frame.size.width, area, Raster::pixels_opaque(renderer, area));
        let inspected = ALPHA_INSPECTIONS.with(std::cell::Cell::get);
        unpremultiply_rect(premultiplied, expected, frame.size.width, area);
        assert_eq!(actual, expected, "full output differs for {area:?}");
        if known {
            assert_eq!(inspected, 0, "proved region still scanned alpha bytes");
        } else {
            assert!(!Raster::pixels_opaque(renderer, area), "unproved region was certified");
        }
    }
}

#[test]
fn opaque_damage_keeps_pixels_without_alpha_scan() {
    let blends = [
        Blend::Normal,
        Blend::Multiply,
        Blend::Screen,
        Blend::Overlay,
        Blend::Darken,
        Blend::Lighten,
        Blend::ColorDodge,
        Blend::ColorBurn,
        Blend::HardLight,
        Blend::SoftLight,
        Blend::Difference,
        Blend::Exclusion,
        Blend::Hue,
        Blend::Saturation,
        Blend::HueSaturation,
        Blend::Luminosity,
    ];
    for blend in blends {
        for mask in 0..3 {
            for alpha in [255, 128, 0] {
                let mut renderer = Renderer::new();
                let (mut premultiplied, mut actual, mut expected) = (Vec::new(), Vec::new(), Vec::new());
                let mut f = frame(blend, mask, alpha);
                present(&mut renderer, &f, &mut premultiplied, &mut actual, &mut expected, alpha == 255);
                f.damage = vec![Rect::new(8.25, 6.5, 10.5, 7.25)];
                present(&mut renderer, &f, &mut premultiplied, &mut actual, &mut expected, alpha == 255);
                f.damage = vec![Rect::new(1.0, 1.0, 3.0, 3.0), Rect::new(25.0, 16.0, 3.0, 3.0)];
                present(&mut renderer, &f, &mut premultiplied, &mut actual, &mut expected, alpha == 255);
                assert!(
                    !Raster::pixels_opaque(&renderer, PixelRect { x: 1, y: 1, width: 27, height: 18 }),
                    "the gap between proved regions is unproved"
                );
                f.damage.clear();
                present(&mut renderer, &f, &mut premultiplied, &mut actual, &mut expected, false);
                assert!(!Raster::pixels_opaque(&renderer, PixelRect { x: 1, y: 1, width: 1, height: 1 }));
                renderer.invalidate();
                assert!(!Raster::pixels_opaque(&renderer, PixelRect { x: 1, y: 1, width: 1, height: 1 }));
                f.damage = vec![Rect::new(0.0, 0.0, 32.0, 24.0)];
                present(&mut renderer, &f, &mut premultiplied, &mut actual, &mut expected, alpha == 255);
                f.size = Size { width: 40, height: 20 };
                present(&mut renderer, &f, &mut premultiplied, &mut actual, &mut expected, false);
                assert!(renderer.render(&f, &mut [0; 4]).is_err());
                assert!(!Raster::pixels_opaque(&renderer, PixelRect { x: 0, y: 0, width: 1, height: 1 }));
            }
        }
    }
    for root_effect in 0..7 {
        let mut renderer = Renderer::new();
        let (mut premultiplied, mut actual, mut expected) = (Vec::new(), Vec::new(), Vec::new());
        let mut f = frame(Blend::Normal, 0, 255);
        match root_effect {
            0 => f.root.opacity = 0.5,
            1 => f.root.blend = Blend::Screen,
            2 => {
                let mut mask = Layer::plain(8);
                mask.parts.push(rect(9, Rect::new(0.5, 0.5, 30.0, 22.0), 128));
                f.root.mask = Some(Box::new(mask));
            }
            3 | 4 => {
                f.root.clip = Some(Clip {
                    rect: Rect::new(0.25, 0.25, 31.5, 23.5),
                    radii: if root_effect == 3 { NO_RADII } else { [Point { x: 4.0, y: 4.0 }; 4] },
                })
            }
            5 => f.root.transform[0] = f32::NAN,
            _ => f.root.parts.clear(),
        }
        present(&mut renderer, &f, &mut premultiplied, &mut actual, &mut expected, false);
    }
    let mut renderer = Renderer::new();
    let (mut premultiplied, mut actual, mut expected) = (Vec::new(), Vec::new(), Vec::new());
    let mut f = frame(Blend::Normal, 0, 255);
    f.root.parts[0] = rect(2, Rect::new(0.25, 0.25, 31.5, 23.5), 255);
    present(&mut renderer, &f, &mut premultiplied, &mut actual, &mut expected, false);
    f.damage = vec![Rect::new(3.25, 3.25, 8.5, 6.5)];
    present(&mut renderer, &f, &mut premultiplied, &mut actual, &mut expected, true);
}
