//! Native acceptance executable, not a BASE behavioral regression.
#[cfg(target_vendor = "apple")]
fn main() -> Result<(), String> {
    use desen_frame::*;
    use desen_shell_apple::platform::metal::MetalRenderer;
    let mut root = Layer::plain(1);
    root.parts.push(Part {
        id: 2,
        kind: PartKind::Rect(RectPart {
            bounds: Rect::new(0.0, 0.0, 4.0, 4.0),
            radii: NO_RADII,
            fill: Some(Paint::Solid(Rgba8::new(255, 0, 0, 255))),
            borders: Borders::none(),
            shadows: vec![],
        }),
    });
    root.parts.push(Part {
        id: 3,
        kind: PartKind::Image(ImagePart {
            image: 4,
            source: Rect::new(0.0, 0.0, 1.0, 1.0),
            dest: Rect::new(1.0, 1.0, 2.0, 2.0),
            sampling: Sampling::Pixelated,
            addressing: desen_frame::ImageAddress::Clamp,
        }),
    });
    let mut frame = Frame {
        size: Size { width: 4, height: 4 },
        root,
        resources: Resources {
            add: vec![Resource::Image(ImageResource {
                id: 4,
                width: 1,
                height: 1,
                pixels: vec![0, 0, 128, 128],
            })],
            remove: vec![],
        },
        damage: vec![],
    };
    let mut gpu = MetalRenderer::new().map_err(|e| format!("real Metal initialization failed: {e:?}"))?;
    // The expected pixels are explicit premultiplied source-over values,
    // independent of the GPU implementation and without a mock Device.
    let pixels = gpu.render(&frame).map_err(|e| format!("real Metal submission failed: {e:?}"))?;
    for y in 0..4 {
        for x in 0..4 {
            let expected = if (1..3).contains(&x) && (1..3).contains(&y) {
                [127, 0, 128, 255]
            } else {
                [255, 0, 0, 255]
            };
            let at = (y * 4 + x) * 4;
            if pixels[at..at + 4] != expected {
                return Err(format!("GPU pixel {x},{y}: {:?} != {expected:?}", &pixels[at..at + 4]));
            }
        }
    }
    frame.resources = Resources {
        add: vec![Resource::Image(ImageResource {
            id: 5,
            width: 1,
            height: 1,
            pixels: vec![0, 255, 0, 255],
        })],
        remove: vec![4],
    };
    if let PartKind::Image(image) = &mut frame.root.parts[1].kind {
        image.image = 5;
    }
    frame.damage = vec![Rect::new(1.0, 1.0, 2.0, 2.0)];
    let pixels = gpu.render(&frame).map_err(|e| format!("partial GPU submission failed: {e:?}"))?;
    for y in 0..4 {
        for x in 0..4 {
            let expected =
                if (1..3).contains(&x) && (1..3).contains(&y) { [0, 255, 0, 255] } else { [255, 0, 0, 255] };
            let at = (y * 4 + x) * 4;
            if pixels[at..at + 4] != expected {
                return Err(format!("partial GPU pixel {x},{y}: {:?}", &pixels[at..at + 4]));
            }
        }
    }
    isolated_layer_oracle()?;
    filter_blend_oracle()?;
    gaussian_layer_oracle()?;
    backdrop_layer_oracle()?;
    backdrop_alpha_oracle()?;
    projective_gaussian_oracle()?;
    #[cfg(feature = "native-tests")]
    bounded_tiling_oracle()?;
    #[cfg(feature = "native-tests")]
    bounded_effect_texture_reuse_oracle()?;
    primitive_gradient_oracle()?;
    primitive_path_oracle()?;
    primitive_conic_oracle()?;
    authored_font_image_oracle()?;
    primitive_stroke_oracle()?;
    primitive_text_oracle()?;
    primitive_shadow_border_oracle()?;
    primitive_evenodd_oracle()?;
    primitive_resource_reuse_oracle()?;
    primitive_shadow_blur_inset_oracle()?;
    primitive_subpixel_dash_oracle()?;
    primitive_text_run_order_oracle()?;
    primitive_subnormal_period_oracle()?;
    primitive_large_offset_oracle()?;
    primitive_contour_custody_oracle()?;
    primitive_subnormal_em_stroke_oracle()?;
    ordered_sample_composition_oracle()?;
    Ok(())
}
#[cfg(not(target_vendor = "apple"))]
fn main() -> Result<(), String> {
    Err("native Metal acceptance requires an Apple host".into())
}

#[cfg(target_vendor = "apple")]
fn isolated_layer_oracle() -> Result<(), String> {
    use desen_frame::*;
    use desen_shell_apple::platform::metal::MetalRenderer;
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
    fn frame(root: Layer) -> Frame {
        Frame {
            size: Size { width: 4, height: 4 },
            root,
            resources: Resources::default(),
            damage: vec![Rect::new(0.0, 0.0, 4.0, 4.0)],
        }
    }
    fn check(frame: &Frame, expected: &[[u8; 4]]) -> Result<(), String> {
        let mut gpu = MetalRenderer::new().map_err(|e| format!("GPU layer oracle initialization: {e:?}"))?;
        let actual = gpu.render(frame).map_err(|e| format!("GPU layer oracle submission: {e:?}"))?;
        if actual.len() != expected.len() * 4
            || actual.chunks_exact(4).zip(expected).any(|(actual, expected)| actual != expected)
        {
            return Err(format!("GPU layer oracle pixels: {actual:?} != {expected:?}"));
        }
        Ok(())
    }
    // Overlap must receive opacity once, after the two ordered primitives.
    let mut group = Layer::plain(11);
    group.opacity = 0.5;
    group.parts.push(rect(12, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(255, 0, 0, 255)));
    group.parts.push(rect(13, Rect::new(2.0, 0.0, 2.0, 4.0), Rgba8::new(0, 0, 255, 255)));
    let mut root = Layer::plain(10);
    root.parts.push(Part { id: 14, kind: PartKind::Layer(Box::new(group)) });
    let expected: Vec<_> =
        (0..16).map(|i| if i % 4 < 2 { [128, 0, 0, 128] } else { [0, 0, 128, 128] }).collect();
    check(&frame(root), &expected)?;
    // Clip follows its accumulated transform and remains a whole-group pass.
    let mut clipped = Layer::plain(21);
    clipped.transform = [2.0, 0.0, 1.0, 0.0, 2.0, 1.0, 0.0, 0.0, 1.0];
    clipped.clip = Some(Clip { rect: Rect::new(0.0, 0.0, 1.0, 1.0), radii: NO_RADII });
    clipped.parts.push(rect(22, Rect::new(-1.0, -1.0, 4.0, 4.0), Rgba8::new(20, 40, 60, 255)));
    let mut root = Layer::plain(20);
    root.parts.push(Part { id: 23, kind: PartKind::Layer(Box::new(clipped)) });
    let expected: Vec<_> =
        (0..16)
            .map(|i| {
                if (1..3).contains(&(i % 4)) && (1..3).contains(&(i / 4)) {
                    [20, 40, 60, 255]
                } else {
                    [0; 4]
                }
            })
            .collect();
    check(&frame(root), &expected)?;
    // The detached mask must stay live beyond its own EndLayer. Its alpha
    // and own opacity multiply the group's pixels before parent composition.
    let mut masked = Layer::plain(31);
    masked.parts.push(rect(32, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(0, 255, 0, 255)));
    let mut mask = Layer::plain(33);
    mask.opacity = 0.5;
    mask.parts.push(rect(34, Rect::new(0.0, 0.0, 2.0, 4.0), Rgba8::new(255, 255, 255, 255)));
    masked.mask = Some(Box::new(mask));
    let mut root = Layer::plain(30);
    root.parts.push(Part { id: 35, kind: PartKind::Layer(Box::new(masked)) });
    let expected: Vec<_> = (0..16).map(|i| if i % 4 < 2 { [0, 128, 0, 128] } else { [0; 4] }).collect();
    check(&frame(root), &expected)?;
    // Rounded clip antialiasing is visible; interior pixels remain opaque.
    let mut rounded = Layer::plain(41);
    rounded.clip = Some(Clip { rect: Rect::new(0.0, 0.0, 4.0, 4.0), radii: [Point { x: 2.0, y: 2.0 }; 4] });
    rounded.parts.push(rect(42, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(255, 255, 255, 255)));
    let mut gpu = MetalRenderer::new().map_err(|e| format!("GPU rounded clip initialization: {e:?}"))?;
    let rounded_frame = frame(rounded);
    let first = gpu.render(&rounded_frame).map_err(|e| format!("GPU rounded clip: {e:?}"))?;
    if !(first[3] > 0 && first[3] < 255 && first[23] == 255) {
        return Err(format!("GPU rounded clip coverage: {first:?}"));
    }
    // Reusing the same actual layer graph must clear transient targets,
    // rather than accumulate old pixels or retain stale clip/mask contents.
    let second = gpu.render(&rounded_frame).map_err(|e| format!("GPU repeated isolated frame: {e:?}"))?;
    if first != second {
        return Err("GPU isolated target reuse changed pixels".into());
    }
    Ok(())
}

#[cfg(target_vendor = "apple")]
fn filter_blend_oracle() -> Result<(), String> {
    use desen_frame::*;
    use desen_shell_apple::platform::metal::MetalRenderer;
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
    fn frame(root: Layer) -> Frame {
        Frame {
            size: Size { width: 4, height: 4 },
            root,
            resources: Resources::default(),
            damage: vec![Rect::new(0.0, 0.0, 4.0, 4.0)],
        }
    }
    fn check(frame: &Frame, expected: &[[u8; 4]]) -> Result<(), String> {
        let mut gpu = MetalRenderer::new().map_err(|e| format!("GPU filter/blend initialization: {e:?}"))?;
        let actual = gpu.render(frame).map_err(|e| format!("GPU filter/blend submission: {e:?}"))?;
        if actual.len() != expected.len() * 4
            || actual.chunks_exact(4).zip(expected).any(|(actual, expected)| actual != expected)
        {
            return Err(format!("GPU filter/blend pixels: {actual:?} != {expected:?}"));
        }
        Ok(())
    }
    for (mode, expected) in [
        (Blend::Normal, [192, 128, 64, 255]),
        (Blend::Multiply, [48, 64, 48, 255]),
        (Blend::Screen, [208, 192, 208, 255]),
        (Blend::Overlay, [96, 128, 161, 255]),
        (Blend::Darken, [64, 128, 64, 255]),
        (Blend::Lighten, [192, 128, 192, 255]),
        (Blend::ColorDodge, [255, 255, 255, 255]),
        (Blend::ColorBurn, [1, 2, 4, 255]),
        (Blend::HardLight, [161, 128, 96, 255]),
        (Blend::SoftLight, [96, 128, 168, 255]),
        (Blend::Difference, [128, 0, 128, 255]),
        (Blend::Exclusion, [160, 127, 160, 255]),
        (Blend::Hue, [168, 104, 40, 255]),
        (Blend::Saturation, [64, 128, 192, 255]),
        (Blend::HueSaturation, [168, 104, 40, 255]),
        (Blend::Luminosity, [88, 152, 216, 255]),
    ] {
        let mut root = Layer::plain(50);
        root.parts.push(rect(51, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(64, 128, 192, 255)));
        let mut layer = Layer::plain(52);
        layer.blend = mode;
        layer.parts.push(rect(53, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(192, 128, 64, 255)));
        root.parts.push(Part { id: 54, kind: PartKind::Layer(Box::new(layer)) });
        check(&frame(root), &[expected; 16])?;
    }
    let mut root = Layer::plain(60);
    root.parts.push(rect(61, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(64, 128, 192, 128)));
    let mut layer = Layer::plain(62);
    layer.blend = Blend::Multiply;
    layer.parts.push(rect(63, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(192, 128, 64, 128)));
    root.parts.push(Part { id: 64, kind: PartKind::Layer(Box::new(layer)) });
    check(&frame(root), &[[76, 80, 76, 192]; 16])?;
    for (kind, amount, expected) in [
        (FilterKind::Brightness, 0.5, [128, 0, 0, 255]),
        (FilterKind::Contrast, 0.0, [128, 128, 128, 255]),
        (FilterKind::Grayscale, 1.0, [54, 54, 54, 255]),
        (FilterKind::HueRotate, 180.0, [0, 109, 109, 255]),
        (FilterKind::Invert, 1.0, [0, 255, 255, 255]),
        (FilterKind::Saturate, 0.0, [54, 54, 54, 255]),
        (FilterKind::Sepia, 1.0, [100, 89, 69, 255]),
    ] {
        let mut root = Layer::plain(70);
        root.filters.push(Filter { kind, amount });
        root.parts.push(rect(71, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(255, 0, 0, 255)));
        check(&frame(root), &[expected; 16])?;
    }
    let mut root = Layer::plain(80);
    root.filters = vec![
        Filter { kind: FilterKind::Invert, amount: 1.0 },
        Filter { kind: FilterKind::Brightness, amount: 0.5 },
    ];
    root.parts.push(rect(81, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(64, 128, 192, 128)));
    check(&frame(root), &[[48, 32, 16, 128]; 16])?;
    // This real chain's matrices exceed setBytes' 4 KiB inline limit.
    let mut root = Layer::plain(90);
    root.filters = vec![Filter { kind: FilterKind::Invert, amount: 1.0 }; 101];
    root.parts.push(rect(91, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(64, 128, 192, 128)));
    check(&frame(root), &[[96, 64, 32, 128]; 16])?;
    // A point filter needs only the actual damaged pixels; stale pixels in
    // reusable offscreen storage must not affect the untouched presentation.
    let mut root = Layer::plain(100);
    root.filters.push(Filter { kind: FilterKind::Invert, amount: 1.0 });
    root.parts.push(rect(101, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(255, 0, 0, 255)));
    let mut current = frame(root);
    let mut gpu = MetalRenderer::new().map_err(|e| format!("GPU partial filter initialization: {e:?}"))?;
    gpu.render(&current).map_err(|e| format!("GPU initial filter: {e:?}"))?;
    current.root.parts.push(rect(102, Rect::new(1.0, 1.0, 1.0, 1.0), Rgba8::new(0, 0, 255, 255)));
    current.damage = vec![Rect::new(1.0, 1.0, 1.0, 1.0)];
    let actual = gpu.render(&current).map_err(|e| format!("GPU partial filter: {e:?}"))?;
    for (i, pixel) in actual.chunks_exact(4).enumerate() {
        let expected = if i == 5 { [255, 255, 0, 255] } else { [0, 255, 255, 255] };
        if pixel != expected {
            return Err(format!("GPU partial filter pixel {i}: {pixel:?} != {expected:?}"));
        }
    }
    Ok(())
}

#[cfg(target_vendor = "apple")]
fn gaussian_layer_oracle() -> Result<(), String> {
    use desen_frame::*;
    use desen_shell_apple::platform::metal::MetalRenderer;
    fn rect(bounds: Rect) -> Part {
        Part {
            id: 1002,
            kind: PartKind::Rect(RectPart {
                bounds,
                radii: NO_RADII,
                fill: Some(Paint::Solid(Rgba8::new(255, 0, 0, 255))),
                borders: Borders::none(),
                shadows: Vec::new(),
            }),
        }
    }
    fn frame(root: Layer) -> Frame {
        Frame {
            size: Size { width: 5, height: 5 },
            root,
            resources: Resources::default(),
            damage: vec![Rect::new(0.0, 0.0, 5.0, 5.0)],
        }
    }
    fn compare(actual: &[u8], expected: &[u8]) -> Result<(), String> {
        if actual.len() != expected.len() * 4 {
            return Err(format!("Gaussian visible crop length {} != {}", actual.len(), expected.len() * 4));
        }
        for (index, (pixel, alpha)) in actual.chunks_exact(4).zip(expected).enumerate() {
            let expected = [*alpha, 0, 0, *alpha];
            if pixel.iter().zip(expected).any(|(a, b)| i16::from(*a).abs_diff(i16::from(b)) > 1) {
                return Err(format!("Gaussian pixel {index}: {pixel:?} != {expected:?}"));
            }
        }
        Ok(())
    }
    const OUTSIDE: [u8; 25] = [3, 1, 0, 0, 0, 15, 3, 0, 0, 0, 25, 5, 0, 0, 0, 15, 3, 0, 0, 0, 3, 1, 0, 0, 0];
    const MOVED: [u8; 25] = [1, 0, 0, 0, 0, 3, 0, 0, 0, 0, 5, 0, 0, 0, 0, 3, 0, 0, 0, 0, 1, 0, 0, 0, 0];
    const SCALED: [u8; 25] = [2, 2, 1, 0, 0, 11, 7, 4, 2, 1, 18, 12, 7, 3, 1, 11, 7, 4, 2, 1, 2, 2, 1, 0, 0];
    const NESTED: [u8; 5] = [3, 1, 0, 0, 0];
    // Source lies entirely outside the visible frame. Correct convolution
    // must paint its halo, then return only the original visible crop.
    let mut layer = Layer::plain(1000);
    layer.blur = 2.0;
    layer.parts.push(rect(Rect::new(-1.0, 2.0, 1.0, 1.0)));
    let mut current = frame(layer);
    let mut gpu = MetalRenderer::new().map_err(|e| format!("Gaussian Metal init: {e:?}"))?;
    let actual = gpu.render(&current).map_err(|e| format!("Gaussian outside-source submission: {e:?}"))?;
    compare(&actual, &OUTSIDE)?;
    current.root.parts = vec![rect(Rect::new(-2.0, 2.0, 1.0, 1.0))];
    // Moving the outside source changes its visible Gaussian halo. The
    // sigma-1 kernel has support 3: the changed source union x=-2..0 reaches
    // x=3, and y=2..3 reaches the whole 5-pixel frame height. Damage is already
    // in final device pixels, rather than the unblurred source's dirty box.
    current.damage = vec![Rect::new(0.0, 0.0, 3.0, 5.0)];
    let actual = gpu.render(&current).map_err(|e| format!("Gaussian partial scene: {e:?}"))?;
    compare(&actual, &MOVED)?;
    // Anisotropic scale changes the actual covariance, not the Frame size.
    let mut layer = Layer::plain(1010);
    layer.blur = 2.0;
    layer.transform = [2.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0];
    layer.parts.push(rect(Rect::new(-0.5, 2.0, 0.5, 1.0)));
    compare(&gpu.render(&frame(layer)).map_err(|e| format!("Gaussian scaled layer: {e:?}"))?, &SCALED)?;
    let mut layer = Layer::plain(1020);
    layer.blur = 2.0;
    layer.transform = [0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];
    layer.parts.push(rect(Rect::new(2.0, 0.0, 1.0, 1.0)));
    compare(&gpu.render(&frame(layer)).map_err(|e| format!("Gaussian rotated layer: {e:?}"))?, &OUTSIDE)?;
    // A parent reads its child's blurred halo, so two sequential effects
    // need the sum of their supports. Merely taking the largest loses this
    // actual off-viewport half-plane and makes the visible result zero.
    let mut child = Layer::plain(1031);
    child.blur = 4.0;
    child.parts.push(rect(Rect::new(-20.0, -20.0, 14.0, 45.0)));
    let mut layer = Layer::plain(1030);
    layer.blur = 4.0;
    layer.parts.push(Part { id: 1032, kind: PartKind::Layer(Box::new(child)) });
    let actual =
        gpu.render(&frame(layer)).map_err(|e| format!("Gaussian nested source dependency: {e:?}"))?;
    let expected: Vec<u8> = (0..5).flat_map(|_| NESTED).collect();
    compare(&actual, &expected)?;
    Ok(())
}

#[cfg(target_vendor = "apple")]
fn backdrop_layer_oracle() -> Result<(), String> {
    use desen_frame::*;
    use desen_shell_apple::platform::metal::MetalRenderer;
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
    fn draw(root: Layer) -> Result<Vec<u8>, String> {
        let frame = Frame {
            size: Size { width: 4, height: 4 },
            root,
            resources: Resources::default(),
            damage: vec![Rect::new(0.0, 0.0, 4.0, 4.0)],
        };
        let mut gpu =
            MetalRenderer::new().map_err(|error| format!("native backdrop initialization: {error:?}"))?;
        gpu.render(&frame).map_err(|error| format!("native backdrop execution: {error:?}"))
    }
    fn check(label: &str, actual: &[u8], expected: &[[u8; 4]], tolerance: u8) -> Result<(), String> {
        if actual.len() != expected.len() * 4
            || actual
                .chunks_exact(4)
                .zip(expected)
                .any(|(a, b)| a.iter().zip(b).any(|(x, y)| x.abs_diff(*y) > tolerance))
        {
            return Err(format!("{label}: {actual:?} != {expected:?}"));
        }
        Ok(())
    }
    fn effect(radius: f32, saturation: f32, rect: Rect) -> Layer {
        let mut layer = Layer::plain(202);
        layer.backdrop = Some(Backdrop { rect, radii: NO_RADII, blur: radius, saturation });
        layer
    }
    // Shape-restricted parent saturation precedes later authored foreground.
    let mut root = Layer::plain(200);
    root.parts.push(rect(201, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(255, 0, 0, 255)));
    let mut layer = effect(0.0, 0.0, Rect::new(1.0, 1.0, 2.0, 2.0));
    layer.parts.push(rect(203, Rect::new(1.0, 1.0, 1.0, 1.0), Rgba8::new(0, 0, 255, 255)));
    root.parts.push(Part { id: 204, kind: PartKind::Layer(Box::new(layer)) });
    let expected: Vec<_> = (0..16)
        .map(|i| {
            if i == 5 {
                [0, 0, 255, 255]
            } else if (1..3).contains(&(i % 4)) && (1..3).contains(&(i / 4)) {
                [54, 54, 54, 255]
            } else {
                [255, 0, 0, 255]
            }
        })
        .collect();
    check("backdrop shape and later foreground", &draw(root)?, &expected, 0)?;

    // Independent sigma1 finite Gaussian values. Real finite geometry
    // extends beyond the viewport to cover every convolution contributor.
    let mut root = Layer::plain(210);
    root.parts.push(rect(211, Rect::new(-100.0, -100.0, 102.0, 204.0), Rgba8::new(255, 0, 0, 255)));
    root.parts.push(rect(212, Rect::new(2.0, -100.0, 102.0, 204.0), Rgba8::new(0, 0, 255, 255)));
    root.parts.push(Part {
        id: 213,
        kind: PartKind::Layer(Box::new(effect(2.0, 1.0, Rect::new(0.0, 0.0, 4.0, 4.0)))),
    });
    let row = [[240, 0, 15, 255], [178, 0, 77, 255], [77, 0, 178, 255], [15, 0, 240, 255]];
    check("real parent Gaussian", &draw(root)?, &row.repeat(4), 1)?;

    let mut root = Layer::plain(220);
    root.parts.push(rect(221, Rect::new(-1.0, -100.0, 1.0, 204.0), Rgba8::new(255, 0, 0, 255)));
    root.parts.push(Part {
        id: 222,
        kind: PartKind::Layer(Box::new(effect(2.0, 1.0, Rect::new(0.0, 0.0, 4.0, 4.0)))),
    });
    let row = [[62, 0, 0, 62], [14, 0, 0, 14], [1, 0, 0, 1], [0, 0, 0, 0]];
    check("real off-viewport backdrop contributor", &draw(root)?, &row.repeat(4), 1)?;

    // Zero blur keeps the original homography, not a fabricated scale.
    let mut root = Layer::plain(230);
    root.parts.push(rect(231, Rect::new(0.0, 0.0, 4.0, 4.0), Rgba8::new(255, 0, 0, 255)));
    let mut layer = effect(0.0, 0.0, Rect::new(0.0, 0.0, 4.0, 4.0));
    layer.transform = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.125, 0.0, 1.0];
    root.parts.push(Part { id: 232, kind: PartKind::Layer(Box::new(layer)) });
    let expected: Vec<[u8; 4]> = (0..16)
        .map(|i| {
            let mut hits = 0;
            for y in 0..4 {
                for x in 0..4 {
                    let px = (i % 4) as f64 + (f64::from(x) + 0.5) / 4.0;
                    let py = (i / 4) as f64 + (f64::from(y) + 0.5) / 4.0;
                    let w = 1.0 - px / 8.0;
                    if w > 0.0 && px / w < 4.0 && py / w < 4.0 {
                        hits += 1;
                    }
                }
            }
            let coverage = f64::from(hits) / 16.0;
            let gray = 255.0 * 0.2126;
            [
                (gray * coverage + 255.0 * (1.0 - coverage)).round() as u8,
                (gray * coverage).round() as u8,
                (gray * coverage).round() as u8,
                255,
            ]
        })
        .collect();
    check("native projective backdrop shape", &draw(root)?, &expected, 1)?;
    Ok(())
}

#[cfg(target_vendor = "apple")]
fn backdrop_alpha_oracle() -> Result<(), String> {
    use desen_frame::*;
    use desen_shell_apple::platform::metal::MetalRenderer;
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
    fn nested(id: u64, layer: Layer) -> Part {
        Part { id, kind: PartKind::Layer(Box::new(layer)) }
    }
    fn effect(id: u64) -> Layer {
        let mut layer = Layer::plain(id);
        layer.backdrop = Some(Backdrop {
            rect: Rect::new(0.0, 0.0, 4.0, 4.0),
            radii: NO_RADII,
            blur: 0.0,
            saturation: 1.0,
        });
        layer
    }
    fn draw(root: Layer) -> Result<Vec<u8>, String> {
        let frame = Frame {
            size: Size { width: 4, height: 4 },
            root,
            resources: Resources::default(),
            damage: vec![Rect::new(0.0, 0.0, 4.0, 4.0)],
        };
        let mut gpu = MetalRenderer::new()
            .map_err(|error| format!("native backdrop alpha initialization: {error:?}"))?;
        gpu.render(&frame).map_err(|error| format!("native backdrop alpha execution: {error:?}"))
    }
    fn check(label: &str, root: Layer, expected: &[[u8; 4]], tolerance: u8) -> Result<(), String> {
        let actual = draw(root)?;
        if actual.len() != expected.len() * 4
            || actual
                .chunks_exact(4)
                .zip(expected)
                .any(|(a, b)| a.iter().zip(b).any(|(x, y)| x.abs_diff(*y) > tolerance))
        {
            return Err(format!("{label}: {actual:?} != {expected:?}"));
        }
        Ok(())
    }
    let bounds = Rect::new(0.0, 0.0, 4.0, 4.0);
    // A transparent backdrop replaces no actual color or alpha.
    let mut root = Layer::plain(300);
    root.parts.push(nested(301, effect(302)));
    check("transparent identity backdrop", root, &[[0, 0, 0, 0]; 16], 0)?;

    // Source-over would produce alpha192 here. Backdrop is replacement
    // of the already-painted pixels, including their actual alpha128.
    let mut root = Layer::plain(310);
    root.parts.push(rect(311, bounds, Rgba8::new(255, 0, 0, 128)));
    root.parts.push(nested(312, effect(313)));
    check("half-alpha identity backdrop", root, &[[128, 0, 0, 128]; 16], 0)?;

    let mut root = Layer::plain(320);
    root.parts.push(rect(321, bounds, Rgba8::new(0, 0, 255, 64)));
    let mut layer = effect(322);
    layer.backdrop.as_mut().ok_or("authored backdrop")?.saturation = 0.0;
    root.parts.push(nested(323, layer));
    check("translucent saturation backdrop", root, &[[5, 5, 5, 64]; 16], 0)?;

    let mut root = Layer::plain(330);
    root.parts.push(rect(331, bounds, Rgba8::new(255, 0, 0, 128)));
    let mut layer = effect(332);
    layer.parts.push(rect(333, Rect::new(1.0, 1.0, 2.0, 2.0), Rgba8::new(0, 255, 0, 128)));
    root.parts.push(nested(334, layer));
    let expected: Vec<_> = (0..16)
        .map(|i| {
            if (1..3).contains(&(i % 4)) && (1..3).contains(&(i / 4)) {
                [64, 128, 0, 192]
            } else {
                [128, 0, 0, 128]
            }
        })
        .collect();
    check("translucent backdrop then real foreground", root, &expected, 0)?;

    let mut root = Layer::plain(340);
    root.parts.push(rect(341, bounds, Rgba8::new(255, 0, 0, 128)));
    let mut layer = effect(342);
    layer.opacity = 0.5;
    root.parts.push(nested(343, layer));
    check("identity backdrop group opacity", root, &[[128, 0, 0, 128]; 16], 0)?;

    let mut root = Layer::plain(350);
    root.parts.push(rect(351, bounds, Rgba8::new(255, 0, 0, 128)));
    let mut layer = effect(352);
    let mut mask = Layer::plain(353);
    mask.parts.push(rect(354, bounds, Rgba8::new(255, 255, 255, 128)));
    layer.mask = Some(Box::new(mask));
    root.parts.push(nested(355, layer));
    check("identity backdrop alpha mask", root, &[[128, 0, 0, 128]; 16], 0)?;

    // The same Gaussian weights must convolve replacement coverage and
    // real color. Finite authored geometry covers every support sample.
    let mut root = Layer::plain(360);
    root.parts.push(rect(361, Rect::new(-100.0, -100.0, 204.0, 204.0), Rgba8::new(255, 0, 0, 128)));
    let mut layer = effect(362);
    layer.backdrop.as_mut().ok_or("authored backdrop")?.rect = Rect::new(-100.0, -100.0, 204.0, 204.0);
    layer.blur = 2.0;
    root.parts.push(nested(363, layer));
    check("Gaussian identity backdrop coverage", root, &[[128, 0, 0, 128]; 16], 1)?;

    // Snapshot the actual lower ancestors, not just the transparent
    // isolated parent's texture; subsequent group opacity remains whole.
    let mut root = Layer::plain(370);
    root.parts.push(rect(371, bounds, Rgba8::new(0, 0, 255, 255)));
    let mut parent = Layer::plain(372);
    parent.opacity = 0.5;
    parent.parts.push(rect(373, bounds, Rgba8::new(255, 0, 0, 128)));
    parent.parts.push(nested(374, effect(375)));
    root.parts.push(nested(376, parent));
    check("nested isolated backdrop identity", root, &[[64, 0, 191, 255]; 16], 1)?;
    Ok(())
}

#[cfg(all(target_vendor = "apple", feature = "native-tests"))]
fn bounded_tiling_oracle() -> Result<(), String> {
    use desen_frame::*;
    use desen_shell_apple::platform::metal::MetalRenderer;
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
    fn frame(size: Size, root: Layer) -> Frame {
        Frame {
            size,
            root,
            resources: Resources::default(),
            damage: vec![Rect::new(0.0, 0.0, size.width as f32, size.height as f32)],
        }
    }
    for side in [64, 513, 2049] {
        let bounds = Rect::new(0.0, 0.0, side as f32, side as f32);
        let mut root = Layer::plain(400);
        root.parts.push(rect(401, bounds, Rgba8::new(0, 0, 255, 255)));
        let mut layer = Layer::plain(402);
        layer.opacity = 0.5;
        layer.parts.push(rect(403, bounds, Rgba8::new(255, 0, 0, 128)));
        root.parts.push(Part { id: 404, kind: PartKind::Layer(Box::new(layer)) });
        let mut gpu = MetalRenderer::new().map_err(|error| format!("tile initialization: {error:?}"))?;
        let pixels = gpu
            .render(&frame(Size { width: side, height: side }, root))
            .map_err(|error| format!("tile render: {error:?}"))?;
        if pixels.len() != side as usize * side as usize * 4
            || pixels.chunks_exact(4).any(|pixel| pixel != [64, 0, 191, 255])
        {
            return Err(format!("tile whole-group pixels at scale{side}"));
        }
        // This reads actual width/height from successful MTLTexture objects.
        // Neither the public Frame extent nor the retained image is reduced.
        if gpu.largest_texture_area() > 256 * 256 || gpu.texture_allocations() > 4 {
            return Err(format!(
                "unbounded native target at scale{side}: area{} allocations{}",
                gpu.largest_texture_area(),
                gpu.texture_allocations()
            ));
        }
    }
    // Both directions of a real Gaussian cross an execution-chunk boundary.
    let mut root = Layer::plain(410);
    let mut layer = Layer::plain(411);
    layer.blur = 2.0;
    layer.parts.push(rect(412, Rect::new(-100.0, -100.0, 356.0, 205.0), Rgba8::new(255, 0, 0, 255)));
    layer.parts.push(rect(413, Rect::new(256.0, -100.0, 357.0, 205.0), Rgba8::new(0, 0, 255, 255)));
    root.parts.push(Part { id: 414, kind: PartKind::Layer(Box::new(layer)) });
    let mut gpu = MetalRenderer::new().map_err(|error| format!("Gaussian tile initialization: {error:?}"))?;
    let pixels = gpu
        .render(&frame(Size { width: 513, height: 5 }, root))
        .map_err(|error| format!("Gaussian tile render: {error:?}"))?;
    for y in 0..5 {
        for x in 0..513 {
            let expected = match x {
                0..=252 => [255, 0, 0, 255],
                253 => [254, 0, 1, 255],
                254 => [240, 0, 15, 255],
                255 => [178, 0, 77, 255],
                256 => [77, 0, 178, 255],
                257 => [15, 0, 240, 255],
                258 => [1, 0, 254, 255],
                _ => [0, 0, 255, 255],
            };
            let at = (y * 513 + x) * 4;
            if pixels[at..at + 4].iter().zip(expected).any(|(a, b)| a.abs_diff(b) > 1) {
                return Err(format!("Gaussian execution seam{x},{y}: {:?}", &pixels[at..at + 4]));
            }
        }
    }
    if gpu.largest_texture_area() > 262 * 262 || gpu.texture_allocations() > 6 {
        return Err(format!(
            "Gaussian native tile extent/allocations: {},{}",
            gpu.largest_texture_area(),
            gpu.texture_allocations()
        ));
    }
    // Copy only real damage even when the rest of a replayed chunk changed.
    let mut root = Layer::plain(420);
    root.parts.push(rect(421, Rect::new(0.0, 0.0, 513.0, 4.0), Rgba8::new(255, 0, 0, 255)));
    let mut source = frame(Size { width: 513, height: 4 }, root);
    let mut gpu = MetalRenderer::new().map_err(|error| format!("damage tile initialization: {error:?}"))?;
    gpu.render(&source).map_err(|error| format!("damage tile initial render: {error:?}"))?;
    source.root.parts[0] = rect(421, Rect::new(0.0, 0.0, 513.0, 4.0), Rgba8::new(0, 0, 255, 255));
    source.damage = vec![Rect::new(255.0, 1.0, 3.0, 2.0)];
    let pixels = gpu.render(&source).map_err(|error| format!("damage tile render: {error:?}"))?;
    for y in 0..4 {
        for x in 0..513 {
            let expected = if (255..258).contains(&x) && (1..3).contains(&y) {
                [0, 0, 255, 255]
            } else {
                [255, 0, 0, 255]
            };
            let at = (y * 513 + x) * 4;
            if pixels[at..at + 4] != expected {
                return Err(format!("tile damage changed undamaged pixel{x},{y}"));
            }
        }
    }
    Ok(())
}

#[cfg(all(target_vendor = "apple", feature = "native-tests"))]
fn bounded_effect_texture_reuse_oracle() -> Result<(), String> {
    use desen_frame::*;
    use desen_shell_apple::platform::metal::MetalRenderer;
    for backdrop in [false, true] {
        for count in [1, 16, 64] {
            let mut root = Layer::plain(500);
            if backdrop {
                root.parts.push(Part {
                    id: 501,
                    kind: PartKind::Rect(RectPart {
                        bounds: Rect::new(-100.0, -100.0, 204.0, 204.0),
                        radii: NO_RADII,
                        fill: Some(Paint::Solid(Rgba8::new(255, 0, 0, 128))),
                        borders: Borders::none(),
                        shadows: vec![],
                    }),
                });
            }
            for index in 0..count {
                let mut layer = Layer::plain(600 + index * 3);
                if backdrop {
                    layer.backdrop = Some(Backdrop {
                        rect: Rect::new(0.0, 0.0, 4.0, 4.0),
                        radii: NO_RADII,
                        blur: 0.0,
                        saturation: 1.0,
                    });
                } else {
                    layer.blur = 2.0;
                    layer.parts.push(Part {
                        id: 601 + index * 3,
                        kind: PartKind::Rect(RectPart {
                            bounds: Rect::new(-100.0, -100.0, 204.0, 204.0),
                            radii: NO_RADII,
                            fill: Some(Paint::Solid(Rgba8::new(255, 0, 0, 255))),
                            borders: Borders::none(),
                            shadows: vec![],
                        }),
                    });
                }
                root.parts.push(Part { id: 602 + index * 3, kind: PartKind::Layer(Box::new(layer)) });
            }
            let frame = Frame {
                size: Size { width: 4, height: 4 },
                root,
                resources: Resources::default(),
                damage: vec![Rect::new(0.0, 0.0, 4.0, 4.0)],
            };
            let mut gpu =
                MetalRenderer::new().map_err(|error| format!("effect reuse initialization: {error:?}"))?;
            let pixels = gpu.render(&frame).map_err(|error| format!("effect reuse render: {error:?}"))?;
            let expected = if backdrop { [128, 0, 0, 128] } else { [255, 0, 0, 255] };
            if pixels.len() != 64 || pixels.chunks_exact(4).any(|pixel| pixel != expected) {
                return Err(format!("effect reuse actual pixels mode{backdrop} count{count}: {pixels:?}"));
            }
            // Each real successful native allocation is counted once. The
            // same serial GPU scratch owner survives all sibling effects.
            if gpu.texture_allocations() > 6 {
                return Err(format!(
                    "native effect allocation growth mode{backdrop} count{count}: {}",
                    gpu.texture_allocations()
                ));
            }
        }
    }
    Ok(())
}

#[cfg(target_vendor = "apple")]
fn projective_gaussian_oracle() -> Result<(), String> {
    use desen_frame::*;
    use desen_shell_apple::platform::metal::MetalRenderer;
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
    fn projective(id: u64, g: f32) -> Layer {
        let mut layer = Layer::plain(id);
        layer.transform = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, g, 0.0, 1.0];
        layer.blur = 2.0;
        layer
    }
    fn check(
        label: &str,
        root: Layer,
        resources: Resources,
        expected: &[[u8; 4]],
        tolerance: u8,
    ) -> Result<(), String> {
        let frame = Frame {
            size: Size { width: 4, height: 4 },
            root,
            resources,
            damage: vec![Rect::new(0.0, 0.0, 4.0, 4.0)],
        };
        let mut gpu =
            MetalRenderer::new().map_err(|error| format!("projective initialization: {error:?}"))?;
        let pixels = gpu.render(&frame).map_err(|error| format!("{label} execution: {error:?}"))?;
        if pixels.len() != expected.len() * 4
            || pixels
                .chunks_exact(4)
                .zip(expected)
                .any(|(a, b)| a.iter().zip(b).any(|(x, y)| x.abs_diff(*y) > tolerance))
        {
            return Err(format!("{label}: {pixels:?} != {expected:?}"));
        }
        Ok(())
    }
    // Independently derived by authored four-sample-per-axis coverage,
    // exact inverse/forward homography and scalar local sigma1 convolution.
    // Constant affine axes give a different row-dependent transition.
    let mild = [
        [231, 0, 24, 255],
        [224, 0, 31, 255],
        [216, 0, 39, 255],
        [209, 0, 46, 255],
        [166, 0, 89, 255],
        [143, 0, 112, 255],
        [112, 0, 143, 255],
        [74, 0, 181, 255],
        [70, 0, 185, 255],
        [48, 0, 207, 255],
        [28, 0, 227, 255],
        [11, 0, 244, 255],
        [16, 0, 239, 255],
        [8, 0, 247, 255],
        [3, 0, 252, 255],
        [1, 0, 254, 255],
    ];
    let horizon = [
        [204, 0, 50, 254],
        [104, 0, 146, 250],
        [0, 0, 0, 0],
        [0, 0, 0, 0],
        [112, 0, 141, 254],
        [15, 0, 235, 250],
        [0, 0, 0, 0],
        [0, 0, 0, 0],
        [35, 0, 219, 254],
        [1, 0, 249, 250],
        [0, 0, 0, 0],
        [0, 0, 0, 0],
        [6, 0, 247, 254],
        [0, 0, 250, 250],
        [0, 0, 0, 0],
        [0, 0, 0, 0],
    ];
    for (g, expected) in [(0.125, mild), (0.5, horizon)] {
        let mut layer = projective(901, g);
        layer.parts.push(rect(902, Rect::new(-100.0, -100.0, 200.0, 102.0), Rgba8::new(255, 0, 0, 255)));
        layer.parts.push(rect(903, Rect::new(-100.0, 2.0, 200.0, 98.0), Rgba8::new(0, 0, 255, 255)));
        let mut root = Layer::plain(900);
        root.parts.push(Part { id: 904, kind: PartKind::Layer(Box::new(layer)) });
        check("actual local Gaussian and clipped horizon", root, Resources::default(), &expected, 1)?;
    }
    // An actual premultiplied uploaded image stays an ordinary source;
    // projective blur precedes the receiving mask and whole-group opacity.
    let mut layer = projective(911, 0.125);
    layer.parts.push(Part {
        id: 912,
        kind: PartKind::Image(ImagePart {
            image: 913,
            source: Rect::new(0.0, 0.0, 1.0, 1.0),
            dest: Rect::new(-100.0, -100.0, 200.0, 200.0),
            sampling: Sampling::Smooth,
            addressing: desen_frame::ImageAddress::Clamp,
        }),
    });
    let mut mask = Layer::plain(914);
    mask.parts.push(rect(915, Rect::new(-100.0, -100.0, 200.0, 200.0), Rgba8::new(255, 255, 255, 128)));
    layer.mask = Some(Box::new(mask));
    layer.opacity = 0.5;
    let mut root = Layer::plain(910);
    root.parts.push(Part { id: 916, kind: PartKind::Layer(Box::new(layer)) });
    check(
        "projective image Gaussian mask opacity",
        root,
        Resources {
            add: vec![Resource::Image(ImageResource {
                id: 913,
                width: 1,
                height: 1,
                pixels: vec![128, 0, 0, 128],
            })],
            remove: vec![],
        },
        &[[32, 0, 0, 32]; 16],
        0,
    )?;

    let mut root = Layer::plain(920);
    root.parts.push(rect(921, Rect::new(-100.0, -100.0, 200.0, 200.0), Rgba8::new(255, 0, 0, 128)));
    let mut layer = projective(922, 0.125);
    layer.blur = 0.0;
    layer.backdrop =
        Some(Backdrop { rect: Rect::new(0.0, 0.0, 8.0, 8.0), radii: NO_RADII, blur: 2.0, saturation: 1.0 });
    layer.opacity = 0.5;
    root.parts.push(Part { id: 923, kind: PartKind::Layer(Box::new(layer)) });
    check(
        "projective translucent backdrop identity",
        root,
        Resources::default(),
        &[[128, 0, 0, 128]; 16],
        1,
    )?;
    Ok(())
}

#[cfg(target_vendor = "apple")]
fn primitive_frame(part: desen_frame::Part, resources: desen_frame::Resources) -> desen_frame::Frame {
    use desen_frame::*;
    let mut root = Layer::plain(1);
    root.parts.push(part);
    Frame { size: Size { width: 12, height: 12 }, root, resources, damage: Vec::new() }
}
#[cfg(target_vendor = "apple")]
fn primitive_pixels(frame: &desen_frame::Frame) -> Result<Vec<u8>, String> {
    let mut gpu = desen_shell_apple::platform::metal::MetalRenderer::new()
        .map_err(|e| format!("actual Metal device: {e:?}"))?;
    gpu.render(frame).map(|p| p.to_vec()).map_err(|e| format!("actual primitive submission: {e:?}"))
}
#[cfg(target_vendor = "apple")]
fn primitive_pixel(p: &[u8], x: usize, y: usize, expected: [u8; 4]) -> Result<(), String> {
    let at = (y * 12 + x) * 4;
    if p[at..at + 4] != expected {
        return Err(format!("actual primitive pixel{x},{y}: {:?} != {expected:?}", &p[at..at + 4]));
    }
    Ok(())
}
#[cfg(target_vendor = "apple")]
fn primitive_gradient_oracle() -> Result<(), String> {
    use desen_frame::*;
    for kind in [
        GradientKind::Linear { from: Point { x: 0.0, y: 0.0 }, to: Point { x: 8.0, y: 0.0 } },
        GradientKind::Radial { center: Point { x: 4.5, y: 4.5 }, radius: 4.0 },
        GradientKind::Angular { center: Point { x: 4.5, y: 4.5 }, start: 0.0 },
    ] {
        let paint = Paint::Gradient(Gradient {
            kind,
            stops: vec![
                GradientStop { at: 0.0, color: Rgba8::new(255, 0, 0, 255) },
                GradientStop { at: 1.0, color: Rgba8::new(0, 0, 255, 255) },
            ],
        });
        let frame = primitive_frame(
            Part {
                id: 2,
                kind: PartKind::Rect(RectPart {
                    bounds: Rect::new(0.0, 0.0, 8.0, 8.0),
                    radii: NO_RADII,
                    fill: Some(paint),
                    borders: Borders::none(),
                    shadows: Vec::new(),
                }),
            },
            Resources::default(),
        );
        let p = primitive_pixels(&frame)?;
        match kind {
            GradientKind::Linear { .. } => {
                primitive_pixel(&p, 3, 4, [143, 0, 112, 255])?;
            }
            GradientKind::Radial { .. } => {
                primitive_pixel(&p, 4, 4, [255, 0, 0, 255])?;
            }
            GradientKind::Angular { .. } => {
                primitive_pixel(&p, 4, 2, [255, 0, 0, 255])?;
            }
        }
        primitive_pixel(&p, 10, 10, [0, 0, 0, 0])?;
    }
    Ok(())
}
#[cfg(target_vendor = "apple")]
fn primitive_path_oracle() -> Result<(), String> {
    use desen_frame::*;
    let commands = vec![
        Command::Move(Point { x: 1.0, y: 1.0 }),
        Command::Line(Point { x: 10.0, y: 1.0 }),
        Command::Line(Point { x: 1.0, y: 10.0 }),
        Command::Close,
    ];
    let frame = primitive_frame(
        Part {
            id: 2,
            kind: PartKind::Path(PathPart {
                commands,
                fill_rule: FillRule::NonZero,
                fill: Some(Paint::Solid(Rgba8::new(0, 255, 0, 255))),
                stroke: None,
            }),
        },
        Resources::default(),
    );
    let p = primitive_pixels(&frame)?;
    primitive_pixel(&p, 2, 2, [0, 255, 0, 255])?;
    primitive_pixel(&p, 9, 9, [0, 0, 0, 0])?;
    Ok(())
}
#[cfg(target_vendor = "apple")]
fn primitive_stroke_oracle() -> Result<(), String> {
    use desen_frame::*;
    for (cap, dash, x, expected) in [
        (LineCap::Square, Vec::new(), 1, [0, 255, 0, 255]),
        (LineCap::Butt, vec![2.0, 2.0], 4, [0, 0, 0, 0]),
        (LineCap::Butt, vec![0.0, 0.0], 5, [0, 255, 0, 255]),
    ] {
        let frame = primitive_frame(
            Part {
                id: 2,
                kind: PartKind::Path(PathPart {
                    commands: vec![
                        Command::Move(Point { x: 2.0, y: 4.0 }),
                        Command::Line(Point { x: 10.0, y: 4.0 }),
                    ],
                    fill_rule: FillRule::NonZero,
                    fill: None,
                    stroke: Some(Stroke {
                        paint: Paint::Solid(Rgba8::new(0, 255, 0, 255)),
                        width: 2.0,
                        cap,
                        join: LineJoin::Miter,
                        miter: 4.0,
                        dash,
                        offset: 0.0,
                    }),
                }),
            },
            Resources::default(),
        );
        let p = primitive_pixels(&frame)?;
        primitive_pixel(&p, 2, 4, [0, 255, 0, 255])?;
        primitive_pixel(&p, x, 4, expected)?;
    }
    Ok(())
}
#[cfg(target_vendor = "apple")]
fn primitive_text_oracle() -> Result<(), String> {
    use desen_frame::*;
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
    let frame = primitive_frame(
        Part {
            id: 2,
            kind: PartKind::Text(TextPart {
                glyphs: vec![PositionedGlyph { glyph: 7, x: 3.0, y: 2.0 }],
                size: 4.0,
                paint: Paint::Solid(Rgba8::new(0, 0, 255, 255)),
                stroke: Some(TextStroke { paint: Paint::Solid(Rgba8::new(255, 0, 0, 255)), width: 2.0 }),
            }),
        },
        Resources { add: vec![Resource::Glyph(glyph)], remove: Vec::new() },
    );
    let p = primitive_pixels(&frame)?;
    primitive_pixel(&p, 2, 4, [255, 0, 0, 255])?;
    primitive_pixel(&p, 4, 3, [0, 0, 255, 255])?;
    primitive_pixel(&p, 1, 4, [0, 0, 0, 0])?;
    Ok(())
}
#[cfg(target_vendor = "apple")]
fn primitive_shadow_border_oracle() -> Result<(), String> {
    use desen_frame::*;
    let border =
        Border { width: 2.0, paint: Paint::Solid(Rgba8::new(0, 0, 255, 255)), style: BorderStyle::Solid };
    let rect = RectPart {
        bounds: Rect::new(2.0, 2.0, 4.0, 4.0),
        radii: NO_RADII,
        fill: Some(Paint::Solid(Rgba8::new(255, 0, 0, 255))),
        borders: Borders { top: border.clone(), right: border.clone(), bottom: border.clone(), left: border },
        shadows: vec![Shadow {
            x: 2.0,
            y: 2.0,
            blur: 0.0,
            spread: 1.0,
            color: Rgba8::new(0, 255, 0, 255),
            inset: false,
        }],
    };
    let frame = primitive_frame(Part { id: 2, kind: PartKind::Rect(rect) }, Resources::default());
    let p = primitive_pixels(&frame)?;
    primitive_pixel(&p, 7, 7, [0, 255, 0, 255])?;
    primitive_pixel(&p, 2, 4, [0, 0, 255, 255])?;
    primitive_pixel(&p, 2, 2, [0, 0, 255, 255])?;
    primitive_pixel(&p, 0, 0, [0, 0, 0, 0])?;
    Ok(())
}
#[cfg(target_vendor = "apple")]
fn primitive_evenodd_oracle() -> Result<(), String> {
    use desen_frame::*;
    let mut commands = Vec::new();
    for r in [Rect::new(1.0, 1.0, 10.0, 10.0), Rect::new(4.0, 4.0, 4.0, 4.0)] {
        commands.extend([
            Command::Move(Point { x: r.x, y: r.y }),
            Command::Line(Point { x: r.x + r.width, y: r.y }),
            Command::Line(Point { x: r.x + r.width, y: r.y + r.height }),
            Command::Line(Point { x: r.x, y: r.y + r.height }),
            Command::Close,
        ]);
    }
    let frame = primitive_frame(
        Part {
            id: 2,
            kind: PartKind::Path(PathPart {
                commands,
                fill_rule: FillRule::EvenOdd,
                fill: Some(Paint::Solid(Rgba8::new(0, 255, 0, 255))),
                stroke: None,
            }),
        },
        Resources::default(),
    );
    let p = primitive_pixels(&frame)?;
    primitive_pixel(&p, 2, 2, [0, 255, 0, 255])?;
    primitive_pixel(&p, 5, 5, [0, 0, 0, 0])?;
    Ok(())
}
#[cfg(target_vendor = "apple")]
fn primitive_resource_reuse_oracle() -> Result<(), String> {
    use desen_frame::*;
    use desen_shell_apple::platform::metal::MetalRenderer;
    let commands = vec![
        Command::Move(Point { x: 0.0, y: 0.0 }),
        Command::Line(Point { x: 1.0, y: 0.0 }),
        Command::Line(Point { x: 1.0, y: 1.0 }),
        Command::Line(Point { x: 0.0, y: 1.0 }),
        Command::Close,
    ];
    let mut frame = primitive_frame(
        Part {
            id: 2,
            kind: PartKind::Text(TextPart {
                glyphs: vec![PositionedGlyph { glyph: 7, x: 2.0, y: 2.0 }],
                size: 4.0,
                paint: Paint::Solid(Rgba8::new(255, 0, 0, 255)),
                stroke: None,
            }),
        },
        Resources {
            add: vec![Resource::Glyph(GlyphResource {
                id: 7,
                commands: commands.clone(),
                color_layers: None,
            })],
            remove: Vec::new(),
        },
    );
    let mut gpu = MetalRenderer::new().map_err(|e| format!("actual Metal: {e:?}"))?;
    let p = gpu.render(&frame).map_err(|e| format!("actual first glyph: {e:?}"))?;
    primitive_pixel(&p, 3, 3, [255, 0, 0, 255])?;
    frame.resources = Resources {
        add: vec![Resource::Glyph(GlyphResource {
            id: 8,
            commands: Vec::new(),
            color_layers: Some(vec![ColorLayer {
                commands,
                color: LayerColor::Rgba(Rgba8::new(0, 255, 0, 255)),
            }]),
        })],
        remove: vec![7],
    };
    if let PartKind::Text(text) = &mut frame.root.parts[0].kind {
        text.glyphs[0].glyph = 8;
    }
    frame.damage = vec![Rect::new(0.0, 0.0, 12.0, 12.0)];
    let p = gpu.render(&frame).map_err(|e| format!("actual color glyph replacement: {e:?}"))?;
    primitive_pixel(&p, 3, 3, [0, 255, 0, 255])?;
    frame.resources = Resources::default();
    let p = gpu.render(&frame).map_err(|e| format!("actual retained glyph: {e:?}"))?;
    primitive_pixel(&p, 3, 3, [0, 255, 0, 255])?;
    Ok(())
}

#[cfg(target_vendor = "apple")]
fn primitive_shadow_blur_inset_oracle() -> Result<(), String> {
    use desen_frame::*;
    let r = RectPart {
        bounds: Rect::new(2.0, 2.0, 6.0, 6.0),
        radii: NO_RADII,
        fill: Some(Paint::Solid(Rgba8::new(255, 0, 0, 255))),
        borders: Borders::none(),
        shadows: vec![Shadow {
            x: 1.0,
            y: 0.0,
            blur: 0.0,
            spread: 0.0,
            color: Rgba8::new(0, 255, 0, 255),
            inset: true,
        }],
    };
    let p =
        primitive_pixels(&primitive_frame(Part { id: 2, kind: PartKind::Rect(r) }, Resources::default()))?;
    primitive_pixel(&p, 2, 4, [0, 255, 0, 255])?;
    primitive_pixel(&p, 5, 4, [255, 0, 0, 255])?;
    primitive_pixel(&p, 1, 4, [0, 0, 0, 0])?;
    let r = RectPart {
        bounds: Rect::new(3.0, 3.0, 4.0, 4.0),
        radii: NO_RADII,
        fill: Some(Paint::Solid(Rgba8::new(255, 0, 0, 255))),
        borders: Borders::none(),
        shadows: vec![Shadow {
            x: 0.0,
            y: 0.0,
            blur: 2.0,
            spread: 0.0,
            color: Rgba8::new(0, 255, 0, 255),
            inset: false,
        }],
    };
    let p =
        primitive_pixels(&primitive_frame(Part { id: 2, kind: PartKind::Rect(r) }, Resources::default()))?;
    primitive_pixel(&p, 4, 4, [255, 0, 0, 255])?;
    let at = (4 * 12 + 2) * 4;
    if p[at + 1] == 0 || p[at + 1] != p[at + 3] || p[at] != 0 || p[at + 2] != 0 {
        return Err(format!("real colored Gaussian shadow outside box: {:?}", &p[at..at + 4]));
    }
    Ok(())
}
#[cfg(target_vendor = "apple")]
fn primitive_subpixel_dash_oracle() -> Result<(), String> {
    use desen_frame::*;
    let frame = primitive_frame(
        Part {
            id: 2,
            kind: PartKind::Path(PathPart {
                commands: vec![
                    Command::Move(Point { x: 2.0, y: 4.0 }),
                    Command::Line(Point { x: 10.0, y: 4.0 }),
                ],
                fill_rule: FillRule::NonZero,
                fill: None,
                stroke: Some(Stroke {
                    paint: Paint::Solid(Rgba8::new(0, 255, 0, 255)),
                    width: 2.0,
                    cap: LineCap::Butt,
                    join: LineJoin::Miter,
                    miter: 4.0,
                    dash: vec![0.00001, 0.00001],
                    offset: 0.0,
                }),
            }),
        },
        Resources::default(),
    );
    let p = primitive_pixels(&frame)?;
    let at = (4 * 12 + 5) * 4;
    let v = &p[at..at + 4];
    if v[0] != 0 || v[2] != 0 || !(127..=128).contains(&v[1]) || v[1] != v[3] {
        return Err(format!("actual bounded subpixel dash coverage {v:?}"));
    }
    Ok(())
}

#[cfg(target_vendor = "apple")]
fn primitive_text_run_order_oracle() -> Result<(), String> {
    use desen_frame::*;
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
            glyphs: vec![
                PositionedGlyph { glyph: 7, x: 3.0, y: 2.0 },
                PositionedGlyph { glyph: 7, x: 6.0, y: 2.0 },
            ],
            size: 4.0,
            paint: Paint::Solid(Rgba8::new(0, 0, 255, 255)),
            stroke: Some(TextStroke { paint: Paint::Solid(Rgba8::new(255, 0, 0, 255)), width: 2.0 }),
        }),
    };
    let p = primitive_pixels(&primitive_frame(
        part,
        Resources { add: vec![Resource::Glyph(glyph)], remove: Vec::new() },
    ))?;
    primitive_pixel(&p, 7, 4, [255, 0, 0, 255])?;
    Ok(())
}

#[cfg(target_vendor = "apple")]
fn primitive_subnormal_period_oracle() -> Result<(), String> {
    use desen_frame::*;
    let part = Part {
        id: 2,
        kind: PartKind::Path(PathPart {
            commands: vec![Command::Move(Point { x: 2.0, y: 4.0 }), Command::Line(Point { x: 10.0, y: 4.0 })],
            fill_rule: FillRule::NonZero,
            fill: None,
            stroke: Some(Stroke {
                paint: Paint::Solid(Rgba8::new(0, 255, 0, 255)),
                width: 2.0,
                cap: LineCap::Butt,
                join: LineJoin::Miter,
                miter: 4.0,
                dash: vec![1e-38, 1e-38],
                offset: 0.0,
            }),
        }),
    };
    let p = primitive_pixels(&primitive_frame(part, Resources::default()))?;
    let at = (4 * 12 + 9) * 4;
    let v = &p[at..at + 4];
    if v[0] != 0 || v[2] != 0 || !(127..=128).contains(&v[1]) || v[1] != v[3] {
        return Err(format!("actual subnormal-period coverage after seven pixels {v:?}"));
    }
    Ok(())
}
#[cfg(target_vendor = "apple")]
fn primitive_large_offset_oracle() -> Result<(), String> {
    use desen_frame::*;
    let part = Part {
        id: 2,
        kind: PartKind::Path(PathPart {
            commands: vec![Command::Move(Point { x: 2.0, y: 4.0 }), Command::Line(Point { x: 10.0, y: 4.0 })],
            fill_rule: FillRule::NonZero,
            fill: None,
            stroke: Some(Stroke {
                paint: Paint::Solid(Rgba8::new(0, 255, 0, 255)),
                width: 2.0,
                cap: LineCap::Butt,
                join: LineJoin::Miter,
                miter: 4.0,
                dash: vec![1.0, 1.0],
                offset: 1e20,
            }),
        }),
    };
    let p = primitive_pixels(&primitive_frame(part, Resources::default()))?;
    primitive_pixel(&p, 3, 4, [0, 0, 0, 0])?;
    primitive_pixel(&p, 2, 4, [0, 255, 0, 255])?;
    Ok(())
}
#[cfg(target_vendor = "apple")]
fn primitive_contour_custody_oracle() -> Result<(), String> {
    use desen_frame::*;
    let path = |commands: Vec<Command>| Part {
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
                dash: vec![2.0, 2.0],
                offset: 0.0,
            }),
        }),
    };
    let commands = vec![
        Command::Move(Point { x: 2.0, y: 4.0 }),
        Command::Line(Point { x: 10.0, y: 4.0 }),
        Command::Move(Point { x: 4.0, y: 8.0 }),
        Command::Line(Point { x: 12.0, y: 8.0 }),
    ];
    let p = primitive_pixels(&primitive_frame(path(commands), Resources::default()))?;
    primitive_pixel(&p, 5, 4, [0, 0, 0, 0])?;
    primitive_pixel(&p, 2, 4, [0, 255, 0, 255])?;
    let p = primitive_pixels(&primitive_frame(
        path(vec![Command::Move(Point { x: 2.0, y: 4.5 }), Command::Line(Point { x: 10.0, y: 4.5 })]),
        Resources::default(),
    ))?;
    primitive_pixel(&p, 2, 3, [0, 128, 0, 128])?;
    Ok(())
}
#[cfg(target_vendor = "apple")]
fn primitive_subnormal_em_stroke_oracle() -> Result<(), String> {
    use desen_frame::*;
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
    let p = primitive_pixels(&primitive_frame(
        part,
        Resources { add: vec![Resource::Glyph(glyph)], remove: Vec::new() },
    ))?;
    primitive_pixel(&p, 2, 2, [255, 0, 0, 255])?;
    Ok(())
}

#[cfg(target_vendor = "apple")]
fn ordered_sample_composition_case(kind: u8) -> Result<(), String> {
    use desen_frame::*;
    use desen_shell_apple::platform::metal::MetalRenderer;
    let red = Rgba8::new(255, 0, 0, 255);
    let blue = Rgba8::new(0, 0, 255, 255);
    let box_part = |id, bounds, color| Part {
        id,
        kind: PartKind::Rect(RectPart {
            bounds,
            radii: NO_RADII,
            fill: Some(Paint::Solid(color)),
            borders: Borders::none(),
            shadows: Vec::new(),
        }),
    };
    let commands = vec![
        Command::Move(Point { x: -100.0, y: 2.0 }),
        Command::Line(Point { x: 100.0, y: 2.0 }),
        Command::Line(Point { x: 100.0, y: 100.0 }),
        Command::Line(Point { x: -100.0, y: 100.0 }),
        Command::Close,
    ];
    let mut resources = Resources::default();
    let bottom = match kind {
        0 => box_part(9002, Rect::new(-100.0, 2.0, 200.0, 98.0), blue),
        1 => Part {
            id: 9002,
            kind: PartKind::Path(PathPart {
                commands,
                fill_rule: FillRule::NonZero,
                fill: Some(Paint::Solid(blue)),
                stroke: None,
            }),
        },
        2 => {
            resources.add.push(Resource::Image(ImageResource {
                id: 9010,
                width: 1,
                height: 1,
                pixels: vec![0, 0, 255, 255],
            }));
            Part {
                id: 9002,
                kind: PartKind::Image(ImagePart {
                    image: 9010,
                    source: Rect::new(0.0, 0.0, 1.0, 1.0),
                    dest: Rect::new(-100.0, 2.0, 200.0, 98.0),
                    sampling: Sampling::Smooth,
                    addressing: desen_frame::ImageAddress::Clamp,
                }),
            }
        }
        3 => {
            resources.add.push(Resource::Glyph(GlyphResource { id: 9011, commands, color_layers: None }));
            Part {
                id: 9002,
                kind: PartKind::Text(TextPart {
                    glyphs: vec![PositionedGlyph { glyph: 9011, x: 0.0, y: 0.0 }],
                    size: 1.0,
                    paint: Paint::Solid(blue),
                    stroke: None,
                }),
            }
        }
        _ => return Err("unknown sample composition case".into()),
    };
    let mut layer = Layer::plain(9000);
    layer.transform = [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.125, 0.0, 1.0];
    layer.parts.push(box_part(9001, Rect::new(-100.0, -100.0, 200.0, 102.0), red));
    layer.parts.push(bottom);
    let frame = Frame {
        size: Size { width: 4, height: 4 },
        root: layer,
        resources,
        damage: vec![Rect::new(0.0, 0.0, 4.0, 4.0)],
    };
    let mut gpu = MetalRenderer::new().map_err(|error| format!("ordered sample init: {error:?}"))?;
    let pixels = gpu.render(&frame).map_err(|error| format!("ordered sample draw: {error:?}"))?;
    // At device pixel(0,1), y+x/4<2 owns exactly 14 of the 16
    // authored samples. The complementary lower region owns the other2.
    // Premultiplied source-over therefore keeps the real opaque alpha255.
    let at = 4 * 4;
    let expected = [223, 0, 32, 255];
    if pixels[at..at + 4] != expected {
        return Err(format!("ordered sample case{kind}: {:?} != {expected:?}", &pixels[at..at + 4]));
    }
    if pixels.chunks_exact(4).any(|pixel| pixel[3] != 255) {
        return Err(format!("ordered sample opaque coverage case{kind}: {pixels:?}"));
    }
    Ok(())
}
#[cfg(target_vendor = "apple")]
fn ordered_sample_composition_oracle() -> Result<(), String> {
    for kind in 0..4 {
        ordered_sample_composition_case(kind)?;
    }
    Ok(())
}

#[cfg(target_vendor = "apple")]
fn primitive_conic_oracle() -> Result<(), String> {
    use desen_core::base::archive::{Archive, Entry};
    use desen_core::engine::{Engine, Reply, default_environment};
    use desen_frame::*;
    let manifest = "desen 1\n\npackage test/app\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: app\n";
    let source = "thing app\n  geometry.size: 12\n  content.vector.path: \"M10 6 A4 4 0 1 1 2 6 A4 4 0 1 1 10 6 Z\"\n  content.vector.fill: #FF0000\n";
    let archive = Archive::from_entries(vec![
        Entry { path: "package.dsn".into(), bytes: manifest.as_bytes().to_vec() },
        Entry { path: "screens/app.dsn".into(), bytes: source.as_bytes().to_vec() },
    ])
    .map_err(|e| format!("native Arc archive: {e:?}"))?
    .to_bytes();
    let mut engine = Engine::new();
    let Reply::Load(load) = engine
        .send(Message { t: 1.0, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    else {
        return Err("native Arc load reply absent".into());
    };
    if !load.ok || !load.diagnostics.is_empty() {
        return Err(format!("native Arc load: {:?}", load.diagnostics));
    }
    let mut environment = default_environment();
    environment.viewport.width = 12.0;
    environment.viewport.height = 12.0;
    environment.density = 1.0;
    engine.send(Message {
        t: 2.0,
        body: MessageBody::Launch(Launch {
            seed: 7,
            environment,
            storage: vec![],
            deep_link: None,
            cursors: vec![],
        }),
    });
    let Reply::Tick(out) = engine.send(Message { t: 3.0, body: MessageBody::Tick }) else {
        return Err("native Arc tick absent".into());
    };
    if !out.diagnostics.is_empty() {
        return Err(format!("native authored Arc: {:?}", out.diagnostics));
    }
    let initial = out.frame.ok_or("native authored Arc Frame absent")?;
    fn path(layer: &Layer) -> bool {
        layer.parts.iter().any(|part| match &part.kind {
            PartKind::Path(_) => true,
            PartKind::Layer(child) => path(child),
            _ => false,
        })
    }
    if !path(&initial.root) {
        return Err("native authored Arc PathPart absent".into());
    }
    for transform in [
        IDENTITY,
        [1.3, 0.0, 0.0, 0.0, 0.8, 0.2, 0.0, 0.0, 1.0],
        [1.1, 0.1, -0.2, -0.05, 0.9, 1.0, 0.015, -0.01, 1.0],
    ] {
        let mut frame = initial.clone();
        frame.root.transform = transform;
        let actual = primitive_pixels(&frame)?;
        primitive_pixel(&actual, 5, 5, [255, 0, 0, 255])?;
        primitive_pixel(&actual, 0, 0, [0; 4])?;
        primitive_pixel(&actual, 11, 11, [0; 4])?;
    }
    Ok(())
}

#[cfg(target_vendor = "apple")]
#[path = "../../desen-shell/tests/fixtures/a7_render.rs"]
mod authored_a7;

#[cfg(target_vendor = "apple")]
fn authored_font_image_oracle() -> Result<(), String> {
    use desen_frame::*;
    use desen_shell_apple::platform::metal::MetalRenderer;
    use std::collections::{BTreeMap, BTreeSet};
    fn same(label: &str, a: &[u8], b: &[u8]) -> Result<(), String> {
        if a.len() != b.len() {
            return Err(format!("{label}: byte counts {} != {}", a.len(), b.len()));
        }
        if let Some(at) = a.iter().zip(b).position(|(x, y)| x != y) {
            return Err(format!("{label}: byte{at} actual{} expected{}", a[at], b[at]));
        }
        Ok(())
    }
    fn no_color_stroke(layer: &mut Layer, colors: &BTreeSet<u64>, empty: &BTreeSet<u64>) -> BTreeSet<u64> {
        let mut covered = BTreeSet::new();
        for part in &mut layer.parts {
            match &mut part.kind {
                PartKind::Text(text)
                    if text.stroke.is_some()
                        && text.glyphs.iter().any(|g| colors.contains(&g.glyph))
                        && text
                            .glyphs
                            .iter()
                            .all(|g| colors.contains(&g.glyph) || empty.contains(&g.glyph)) =>
                {
                    covered.extend(
                        text.glyphs.iter().filter_map(|g| colors.contains(&g.glyph).then_some(g.glyph)),
                    );
                    text.stroke = None;
                }
                PartKind::Layer(child) => covered.extend(no_color_stroke(child, colors, empty)),
                _ => {}
            }
        }
        covered
    }
    let frames = authored_a7::frames()?;
    let mut pool = BTreeMap::<u64, Resource>::new();
    let mut cpu = desen_render_cpu::Renderer::new();
    let mut gpu = MetalRenderer::new().map_err(|e| format!("authored Metal init: {e:?}"))?;
    let mut retained = vec![0; authored_a7::WIDTH as usize * authored_a7::HEIGHT as usize * 4];
    let mut previous = None;
    for (index, frame) in frames.iter().enumerate() {
        for resource in &frame.resources.add {
            pool.insert(resource.id(), resource.clone());
        }
        let report =
            cpu.render(frame, &mut retained).map_err(|e| format!("authored CPU frame{index}: {e:?}"))?;
        if !report.skipped.is_empty() {
            return Err(format!("authored CPU skipped: {report:?}"));
        }
        let actual = gpu.render(frame).map_err(|e| format!("authored Metal frame{index}: {e:?}"))?;
        let mut full = frame.clone();
        full.resources.add = pool.values().cloned().collect();
        full.damage = vec![Rect::new(0.0, 0.0, authored_a7::WIDTH as f32, authored_a7::HEIGHT as f32)];
        let mut expected = vec![0; retained.len()];
        let report = desen_render_cpu::Renderer::new()
            .render(&full, &mut expected)
            .map_err(|e| format!("authored full CPU: {e:?}"))?;
        if !report.skipped.is_empty() {
            return Err(format!("authored full CPU skipped: {report:?}"));
        }
        let fresh = MetalRenderer::new()
            .map_err(|e| format!("authored fresh Metal init: {e:?}"))?
            .render(&full)
            .map_err(|e| format!("authored fresh Metal frame: {e:?}"))?;
        same(&format!("CPU retained/full frame{index}"), &retained, &expected)?;
        same(&format!("Metal retained/full frame{index}"), &actual, &fresh)?;
        // 09 §3.6 permits different antialiasing between renderer implementations.
        // Both implementations still have an exact independent retained/full oracle.
        if index == 0 {
            for (name, pixels) in [("CPU", &expected), ("Metal", &actual)] {
                for (label, x0, y0, x1, y1) in [
                    ("primary", 8, 8, 248, 44),
                    ("coverage", 8, 48, 248, 88),
                    ("mono", 8, 94, 248, 134),
                    ("package Canvas", 8, 150, 248, 202),
                    ("Unicode16 COLR", 262, 8, 352, 94),
                ] {
                    let ink = (y0..y1).any(|y| {
                        (x0..x1).any(|x| {
                            let at = (y * authored_a7::WIDTH as usize + x) * 4;
                            pixels[at..at + 4] != [255, 255, 255, 255]
                        })
                    });
                    if !ink {
                        return Err(format!("{name} actual authored {label} painted no pixels"));
                    }
                }
                for y in 116..188 {
                    for x in 264..348 {
                        let at = (y * authored_a7::WIDTH as usize + x) * 4;
                        let color = [[255, 0, 0, 255], [0, 255, 0, 255], [0, 0, 255, 255]][(x - 264) % 3];
                        if pixels[at..at + 4] != color {
                            return Err(format!("{name} actual authored PNG tile pixel{x},{y} differs"));
                        }
                    }
                }
            }
        }
        if previous.as_ref() == Some(&actual) {
            return Err(format!("authored key did not change pixels frame{index}"));
        }
        previous = Some(actual.clone());
        if index == 0 {
            let colors = pool
                .iter()
                .filter_map(|(&id, r)| match r {
                    Resource::Glyph(g)
                        if g.color_layers
                            .as_ref()
                            .is_some_and(|layers| layers.iter().any(|layer| !layer.commands.is_empty())) =>
                    {
                        Some(id)
                    }
                    _ => None,
                })
                .collect();
            let empty = pool
                .iter()
                .filter_map(|(&id, r)| match r {
                    Resource::Glyph(g) if g.color_layers.is_none() && g.commands.is_empty() => Some(id),
                    _ => None,
                })
                .collect();
            let mut plain = full.clone();
            let covered = no_color_stroke(&mut plain.root, &colors, &empty);
            if covered != colors {
                return Err(format!(
                    "actual COLR stroke owners {covered:?} differ from real color glyphs {colors:?}"
                ));
            }
            let mut plain_cpu = vec![0; expected.len()];
            let report = desen_render_cpu::Renderer::new()
                .render(&plain, &mut plain_cpu)
                .map_err(|e| format!("COLR stroke CPU: {e:?}"))?;
            if !report.skipped.is_empty() {
                return Err(format!("COLR stroke CPU skipped: {report:?}"));
            }
            let plain_gpu = MetalRenderer::new()
                .map_err(|e| format!("COLR stroke Metal init: {e:?}"))?
                .render(&plain)
                .map_err(|e| format!("COLR stroke Metal: {e:?}"))?;
            same("actual COLR ignores authored stroke on CPU", &plain_cpu, &expected)?;
            same("actual COLR ignores authored stroke on Metal", &plain_gpu, &actual)?;
        }
        for id in &frame.resources.remove {
            pool.remove(id);
        }
    }
    Ok(())
}
