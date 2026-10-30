struct SourceStep {
    frame: Frame,
    color: [u8; 4],
    proof: Vec<PixelRect>,
    overrides: Vec<(usize, [u8; 4])>,
    opaque: bool,
    copied: usize,
}

struct ProofRaster {
    steps: Vec<SourceStep>,
    next: usize,
    proof: Vec<PixelRect>,
}

impl Raster for ProofRaster {
    fn render(&mut self, frame: &Frame, pixels: &mut [u8]) {
        let step = &self.steps[self.next];
        self.next += 1;
        assert_eq!(frame, &step.frame);
        for rect in &frame.damage {
            if let Some(area) = pixel_rect(*rect, frame.size) {
                for y in area.y..area.y + area.height {
                    for x in area.x..area.x + area.width {
                        let offset = ((y * frame.size.width + x) * 4) as usize;
                        pixels[offset..offset + 4].copy_from_slice(&step.color);
                    }
                }
            }
        }
        for (index, color) in &step.overrides {
            let x = *index as u32 % frame.size.width;
            let y = *index as u32 / frame.size.width;
            assert!(
                frame
                    .damage
                    .iter()
                    .filter_map(|r| pixel_rect(*r, frame.size))
                    .any(|r| { x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height })
            );
            pixels[index * 4..index * 4 + 4].copy_from_slice(color);
        }
        self.proof = step.proof.clone();
        for area in &self.proof {
            for y in area.y..area.y + area.height {
                for x in area.x..area.x + area.width {
                    assert_eq!(pixels[((y * frame.size.width + x) * 4 + 3) as usize], 255);
                }
            }
        }
    }

    fn pixels_opaque(&self, rect: PixelRect) -> bool {
        rect.width > 0
            && rect.height > 0
            && self.proof.iter().any(|area| {
                area.x <= rect.x
                    && area.y <= rect.y
                    && area.x + area.width >= rect.x + rect.width
                    && area.y + area.height >= rect.y + rect.height
            })
    }
}

fn source_step(
    width: u32,
    height: u32,
    damage: Vec<Rect>,
    alpha: u8,
    proof: bool,
    opaque: bool,
    copied: usize,
) -> SourceStep {
    let frame = frame(width, height, damage);
    let proof = if proof {
        frame.damage.iter().filter_map(|r| pixel_rect(*r, frame.size)).collect()
    } else {
        Vec::new()
    };
    SourceStep { frame, color: [73, 34, 9, alpha], proof, overrides: Vec::new(), opaque, copied }
}

fn exact_straight(raw: &[u8]) -> Vec<u8> {
    raw.chunks_exact(4)
        .flat_map(|pixel| {
            let a = u32::from(pixel[3]);
            if a == 0 {
                [0, 0, 0, 0]
            } else {
                let channel = |c: u8| ((u32::from(c) * 255 + a / 2) / a).min(255) as u8;
                [channel(pixel[0]), channel(pixel[1]), channel(pixel[2]), pixel[3]]
            }
        })
        .collect()
}

#[test]
fn whole_frame_opaque_source_preserves_straight_pixels_without_copy() {
    let full = Rect::new(0.0, 0.0, 4.0, 3.0);
    let partial = Rect::new(1.2, 0.0, 1.3, 2.0);
    let mut mixed = source_step(4, 3, vec![partial], 128, false, false, 16);
    mixed.overrides = vec![(1, [200, 30, 10, 0]), (6, [200, 1, 1, 100])];
    let steps = vec![
        source_step(4, 3, vec![full], 255, true, true, 0),
        source_step(4, 3, vec![partial], 255, true, true, 0),
        // Alpha remains opaque, but an unproved partial paint loses the proof.
        source_step(4, 3, vec![partial], 255, false, false, 48),
        mixed,
        source_step(4, 3, vec![partial], 255, true, false, 16),
        source_step(4, 3, vec![full], 255, true, true, 0),
        // Same byte count, different shape; a partial proof cannot retain it.
        source_step(3, 4, vec![Rect::new(0.0, 0.0, 1.0, 4.0)], 128, false, false, 48),
        source_step(3, 4, vec![Rect::new(0.0, 0.0, 3.0, 4.0)], 255, true, true, 0),
        source_step(5, 2, vec![Rect::new(0.0, 0.0, 5.0, 2.0)], 128, false, false, 40),
        source_step(5, 2, vec![Rect::new(0.0, 0.0, 5.0, 2.0)], 255, true, true, 0),
        source_step(0, 3, Vec::new(), 128, false, false, 0),
        source_step(4, 3, vec![full], 255, true, true, 0),
        source_step(4, 3, Vec::new(), 255, false, true, 0),
    ];
    let frames: Vec<_> = steps.iter().map(|step| step.frame.clone()).collect();
    let expected: Vec<_> = steps.iter().map(|step| (step.opaque, step.copied)).collect();
    let load_result = LoadResult { hash: [3; 32], ok: true, reason: None, diagnostics: Vec::new() };
    let cursor_requests = vec![Request::Cursor {
        kind: Cursor::Custom,
        image: Some(Box::new(CursorImage {
            frame: frame(2, 1, vec![Rect::new(0.0, 0.0, 2.0, 1.0)]),
            hotspot: Point { x: 1.0, y: 0.0 },
        })),
    }];
    let mut replies: Vec<_> = frames.iter().cloned().map(|f| tick_with(Some(f), Vec::new())).collect();
    replies.insert(2, tick_with(None, cursor_requests));
    replies.insert(3, Reply::Load(load_result.clone()));
    replies.insert(4, tick_with(Some(frame(100_000, 100_000, Vec::new())), Vec::new()));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let core = ScriptedCore { seen, replies };
    let raster = ProofRaster { steps, next: 0, proof: Vec::new() };
    let cursor = FillRaster { color: [64, 32, 0, 128], calls: Rc::new(RefCell::new(0)) };
    let mut shell = Shell::new(Box::new(core), Box::new(raster), Box::new(cursor));
    let mut sizes = Size::default();
    let mut counts = Vec::new();
    for (index, frame) in frames.iter().enumerate() {
        if index == 2 {
            let before = shell.pixels().to_vec();
            let size = shell.size();
            assert!(matches!(
                decode_output(shell.send_encoded(&[crate::wire::WIRE_VERSION, 0, 0])).unwrap(),
                Output::Rejected(_)
            ));
            assert_eq!(shell.pixels(), before);
            let cursor = tick_report(shell.tick(2.5));
            assert_eq!(cursor.frame, None);
            assert_eq!(
                cursor.requests,
                [ShellRequest::Cursor {
                    kind: Cursor::Custom,
                    image: Some(CursorBitmap {
                        bitmap: Bitmap { width: 2, height: 1, pixels: [128, 64, 0, 128].repeat(2) },
                        hotspot: Point { x: 1.0, y: 0.0 }
                    }),
                }]
            );
            assert_eq!(
                decode_output(shell.load(2.6, Vec::new())).unwrap(),
                Output::Load(load_result.clone())
            );
            assert_eq!(tick_report(shell.tick(2.7)).frame, None, "rejected size does not replace the target");
            assert_eq!(shell.pixels(), before);
            assert_eq!(shell.size(), size);
        }
        PRESENTED_BYTES.with(|count| count.set(0));
        let output = tick_report(shell.tick(index as f64 + 3.0));
        counts.push(PRESENTED_BYTES.with(std::cell::Cell::get));
        let damage = if frame.size.width == 0 || frame.size.height == 0 {
            Vec::new()
        } else if sizes != frame.size {
            vec![PixelRect { x: 0, y: 0, width: frame.size.width, height: frame.size.height }]
        } else {
            frame.damage.iter().filter_map(|r| pixel_rect(*r, frame.size)).collect()
        };
        assert_eq!(
            output.frame,
            Some(FrameReport { width: frame.size.width, height: frame.size.height, damage })
        );
        assert_eq!(
            output.inputs,
            [InputResult { id: 4, consumed: true, text_input: false, native_drag_ready: false }]
        );
        assert_eq!(output.schedule, Schedule { due: Some(10.0), vsync: false });
        assert!(output.requests.is_empty() && output.diagnostics.is_empty());
        assert_eq!(shell.size(), frame.size);
        assert_eq!(shell.pixels(), exact_straight(shell.host.pixels()), "whole buffer, step {index}");
        sizes = frame.size;
    }
    // Run every output/buffer/cursor/resize/loss oracle before the work bound.
    let wanted: Vec<_> = expected.iter().map(|(_, copied)| *copied).collect();
    assert_eq!(
        counts, wanted,
        "proved opaque frames borrow raw pixels; only one full reconstruction on loss"
    );
}
