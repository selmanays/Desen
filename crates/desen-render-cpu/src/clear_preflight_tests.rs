use crate::composite::take_cleared_bytes;
use crate::{PixelRect, Renderer};
use desen_frame::*;

fn rect(bounds: Rect, color: Rgba8) -> Part {
    Part {
        id: 1,
        kind: PartKind::Rect(RectPart {
            bounds,
            radii: NO_RADII,
            fill: Some(Paint::Solid(color)),
            borders: Borders::none(),
            shadows: Vec::new(),
        }),
    }
}

fn frame() -> Frame {
    let mut root = Layer::plain(1);
    root.parts = vec![
        rect(Rect::new(-0.25, -0.5, 16.75, 12.75), Rgba8::new(30, 80, 170, 255)),
        rect(Rect::new(2.5, 3.25, 6.75, 4.5), Rgba8::new(220, 20, 70, 129)),
    ];
    Frame { size: Size { width: 16, height: 12 }, root, resources: Resources::default(), damage: Vec::new() }
}

fn first_rect(frame: &mut Frame) -> &mut RectPart {
    let PartKind::Rect(rect) = &mut frame.root.parts[0].kind else { panic!("rect fixture") };
    rect
}

// An alpha-zero first part leaves pixels and diagnostics unchanged, but
// forces the ordinary clear path. This oracle uses the complete painter.
fn force_clear(frame: &Frame) -> Frame {
    let mut frame = frame.clone();
    frame.root.parts.insert(0, rect(Rect::new(0.0, 0.0, 16.0, 12.0), Rgba8::TRANSPARENT));
    frame
}

fn check_sequence(frames: &[Frame]) -> u64 {
    let mut subject = Renderer::new();
    let mut oracle = Renderer::new();
    let mut pixels = vec![211; 16 * 12 * 4];
    let mut expected = pixels.clone();
    let mut cleared = 0;
    for (index, frame) in frames.iter().enumerate() {
        if index == 2 {
            subject.invalidate();
            oracle.invalidate();
            pixels.fill(173);
            expected.fill(173);
        }
        take_cleared_bytes();
        let report = subject.render(frame, &mut pixels).unwrap();
        cleared += take_cleared_bytes();
        let expected_report = oracle.render(&force_clear(frame), &mut expected).unwrap();
        assert_eq!(pixels, expected, "pixels, sequence frame {index}");
        assert_eq!(report, expected_report, "report, sequence frame {index}");
        for area in [PixelRect::new(0, 0, 16, 12), PixelRect::new(2, 3, 8, 9)] {
            assert_eq!(subject.pixels_opaque(area), oracle.pixels_opaque(area), "opaque, frame {index}");
        }
    }
    cleared
}

#[test]
fn opaque_first_paint_avoids_clear_after_exact_pixel_oracles() {
    let first = frame();
    let mut changed = first.clone();
    changed.root.parts[1] = rect(Rect::new(3.0, 3.0, 4.0, 3.0), Rgba8::new(10, 210, 40, 127));
    changed.damage = vec![Rect::new(1.2, 1.4, 9.2, 7.1), Rect::new(13.0, 9.0, 2.0, 2.0)];
    let mut quiet = changed.clone();
    quiet.damage.clear();
    let mut eligible_clear = check_sequence(&[first.clone(), changed.clone(), quiet.clone(), quiet]);

    let mut nested = first.clone();
    let mut inner = Layer::plain(2);
    inner.transform = [-2.0, 0.0, 16.0, 0.0, 2.0, 0.0, 0.0, 0.0, 1.0];
    inner.parts = vec![rect(Rect::new(-0.5, -0.5, 9.0, 7.0), Rgba8::new(70, 110, 140, 255))];
    nested.root.parts.insert(0, Part { id: 2, kind: PartKind::Layer(Box::new(inner)) });
    nested.root.transform = [2.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 2.0];
    eligible_clear += check_sequence(&[nested]);

    // The later layer still emits its diagnostic after the opaque paint.
    let mut diagnosed = first.clone();
    let mut later = Layer::plain(3);
    later.transform[0] = f32::NAN;
    diagnosed.root.parts.push(Part { id: 3, kind: PartKind::Layer(Box::new(later)) });
    eligible_clear += check_sequence(&[diagnosed]);

    let mut fallbacks = Vec::new();
    let mut translucent = first.clone();
    first_rect(&mut translucent).fill = Some(Paint::Solid(Rgba8::new(70, 110, 140, 254)));
    fallbacks.push(translucent);
    let mut partial = first.clone();
    first_rect(&mut partial).bounds = Rect::new(0.25, 0.0, 15.75, 12.0);
    fallbacks.push(partial);
    let mut rounded = first.clone();
    first_rect(&mut rounded).radii = [Point { x: 2.0, y: 2.0 }; 4];
    fallbacks.push(rounded);
    let mut gradient = first.clone();
    first_rect(&mut gradient).fill = Some(Paint::Gradient(Gradient {
        stops: vec![GradientStop { at: 0.0, color: Rgba8::new(70, 110, 140, 255) }],
        kind: GradientKind::Linear { from: Point::default(), to: Point { x: 16.0, y: 0.0 } },
    }));
    fallbacks.push(gradient);
    let mut shadow = first.clone();
    first_rect(&mut shadow).shadows.push(Shadow {
        x: 1.0,
        y: 1.0,
        blur: 0.0,
        spread: 0.0,
        color: Rgba8::new(0, 0, 0, 128),
        inset: false,
    });
    fallbacks.push(shadow);
    let mut clipped = first.clone();
    clipped.root.clip = Some(Clip { rect: Rect::new(0.0, 0.0, 15.5, 12.0), radii: NO_RADII });
    fallbacks.push(clipped);
    let mut opacity = first.clone();
    opacity.root.opacity = 0.8;
    fallbacks.push(opacity);
    let mut blend = first.clone();
    blend.root.blend = Blend::Multiply;
    fallbacks.push(blend);
    let mut mask = first.clone();
    let mut mask_layer = Layer::plain(4);
    mask_layer.parts = vec![rect(Rect::new(0.0, 0.0, 8.0, 12.0), Rgba8::new(255, 255, 255, 255))];
    mask.root.mask = Some(Box::new(mask_layer));
    fallbacks.push(mask);
    let mut nonfinite = first.clone();
    first_rect(&mut nonfinite).bounds.x = f32::NAN;
    fallbacks.push(nonfinite);
    let mut skew = first.clone();
    skew.root.transform[1] = 0.01;
    fallbacks.push(skew);
    let mut empty_first = first.clone();
    empty_first.root.parts.insert(0, Part { id: 5, kind: PartKind::Layer(Box::new(Layer::plain(5))) });
    fallbacks.push(empty_first);
    let mut effect = first.clone();
    effect.root.filters.push(Filter { kind: FilterKind::Brightness, amount: 1.0 });
    fallbacks.push(effect);
    for fallback in fallbacks {
        assert!(check_sequence(&[fallback]) > 0, "uncertain first paint must clear");
    }
    // All pixel, report, opacity and fallback checks run before this bound.
    assert_eq!(eligible_clear, 0, "a fully overwritten damage region needs no zero writes");
}
