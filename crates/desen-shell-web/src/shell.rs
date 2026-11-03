//! One engine instance behind the page.
//!
//! The shell is the shared [`Host`] plus the page's side of it: it decodes
//! wire messages, keeps the last frame as the straight-alpha pixels a
//! canvas `ImageData` takes, and encodes the outputs. The core and the
//! renderer are reached through [`Core`] and [`Raster`], so the shell can
//! be driven and tested without either.

#![forbid(unsafe_code)]

use desen_frame::{ImageResource, Load, Message, MessageBody, Size};
use desen_shell::host::{FrameReport, Host, HostOutput};

use crate::pixels::{PixelRect, present_rect, unpremultiply};
use crate::wire::{Output, ShellRequest, decode_message, encode_output_into};

pub use desen_shell::host::{Core, MAX_CURSOR_SIDE, Reply};
pub use desen_shell::raster::Raster;

#[cfg(test)]
thread_local! {
    static PRESENTED_BYTES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub struct Shell {
    host: Host,
    /// Straight-alpha fallback, updated while the frame is not proved opaque.
    present: Vec<u8>,
    opaque: bool,
    opaque_size: Size,
    output: Vec<u8>,
}

impl Shell {
    /// `cursor_raster` renders the small cursor Frames (spec 09 §5.8), a
    /// stream separate from the window's.
    pub fn new(core: Box<dyn Core>, raster: Box<dyn Raster>, cursor_raster: Box<dyn Raster>) -> Shell {
        Shell {
            host: Host::new(core, raster, cursor_raster),
            present: Vec::new(),
            opaque: false,
            opaque_size: Size::default(),
            output: Vec::new(),
        }
    }

    /// Sends one message and returns the encoded [`Output`].
    pub fn send(&mut self, message: Message) -> &[u8] {
        let output = match self.host.send(message) {
            HostOutput::None => Output::None,
            HostOutput::Load(result) => Output::Load(result),
            HostOutput::Tick(mut tick) => {
                if let Some(frame) = &tick.frame {
                    self.present(frame);
                }
                for request in &mut tick.requests {
                    straighten_cursor(request);
                }
                Output::Tick(tick)
            }
        };
        self.encode(&output)
    }

    /// Decodes and sends one wire message. A message that does not decode
    /// never reaches the core; the output says why.
    pub fn send_encoded(&mut self, bytes: &[u8]) -> &[u8] {
        match decode_message(bytes) {
            Ok(message) => self.send(message),
            Err(error) => self.encode(&Output::Rejected(error.to_string())),
        }
    }

    pub fn load(&mut self, t: f64, archive: Vec<u8>) -> &[u8] {
        self.send(Message { t, body: MessageBody::Load(Load { archive, hash: None, bindings: None }) })
    }

    pub fn tick(&mut self, t: f64) -> &[u8] {
        self.send(Message { t, body: MessageBody::Tick })
    }

    /// Decoder-owned pixels repaint the retained scene. This never sends a
    /// message to Core and therefore neither advances time nor consumes its
    /// schedule, requests, inputs or semantics diff.
    pub fn media(&mut self, image: ImageResource) -> &[u8] {
        let size = Size { width: image.width, height: image.height };
        let valid = image.width != 0
            && image.height != 0
            && desen_shell::pixels::buffer_len(size) == Some(image.pixels.len())
            && self.host.accepts_media(image.id);
        let frame = valid.then(|| self.host.media(image)).flatten();
        if let Some(frame) = &frame {
            self.present(frame);
        }
        self.encode(&Output::Media { frame })
    }

    /// The release check's answer to `request` about `bytes`, as JSON
    /// text ([`crate::update`]); it is the output until the next call.
    pub fn update(&mut self, request: &[u8], bytes: &[u8]) -> &[u8] {
        self.output = crate::update::call(request, bytes);
        &self.output
    }

    /// A shell-owned metadata admission. It never calls Host/Core.
    pub fn admit_media(&mut self, snapshot: &[u8]) -> &[u8] {
        self.output = crate::media_admission::inspect(snapshot);
        &self.output
    }

    /// The last encoded output.
    pub fn output(&self) -> &[u8] {
        &self.output
    }

    /// The last rendered frame as straight-alpha RGBA8, `size()` large.
    pub fn pixels(&self) -> &[u8] {
        if self.opaque { self.host.pixels() } else { &self.present }
    }

    pub fn size(&self) -> Size {
        self.host.size()
    }

    fn encode(&mut self, output: &Output) -> &[u8] {
        self.output = encode_output_into(output, std::mem::take(&mut self.output));
        &self.output
    }

    /// Brings the frame's damage into the presented buffer. A new size
    /// damages the whole frame, so a reallocated buffer is filled at once.
    fn present(&mut self, frame: &FrameReport) {
        let pixels = self.host.pixels();
        let size = self.host.size();
        let full = PixelRect { x: 0, y: 0, width: size.width, height: size.height };
        let was_opaque = self.opaque;
        // Damage contains every changed pixel; the untouched pixels retain
        // their previous proof. A full proof can establish it anew.
        self.opaque = self.host.pixels_opaque(full)
            || (was_opaque
                && self.opaque_size == size
                && frame.damage.iter().all(|rect| self.host.pixels_opaque(*rect)));
        self.opaque_size = size;
        if self.opaque {
            return;
        }
        if self.present.len() != pixels.len() {
            self.present = vec![0; pixels.len()];
        }
        if was_opaque {
            // The previous opaque frames bypassed this buffer, so its
            // untouched pixels also need bringing up to date once.
            present_rect(pixels, &mut self.present, frame.width, full, false);
            #[cfg(test)]
            PRESENTED_BYTES
                .with(|count| count.set(count.get() + full.width as usize * full.height as usize * 4));
            return;
        }
        for rect in &frame.damage {
            present_rect(pixels, &mut self.present, frame.width, *rect, self.host.pixels_opaque(*rect));
            #[cfg(test)]
            PRESENTED_BYTES
                .with(|count| count.set(count.get() + rect.width as usize * rect.height as usize * 4));
        }
    }
}

/// Cursor and native drag images cross the browser wire as straight alpha.
fn straighten_cursor(request: &mut ShellRequest) {
    let pixels = match request {
        ShellRequest::Cursor { image: Some(image), .. } => Some(&mut image.bitmap.pixels),
        ShellRequest::DragOffer { image: Some(image), .. }
        | ShellRequest::DragPrepare { image: Some(image), .. } => Some(&mut image.bitmap.pixels),
        _ => None,
    };
    if let Some(pixels) = pixels {
        for pixel in pixels.chunks_exact_mut(4) {
            let straight = unpremultiply([pixel[0], pixel[1], pixel[2], pixel[3]]);
            pixel.copy_from_slice(&straight);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use desen_frame::*;

    use super::*;
    use crate::pixels::{PixelRect, pixel_rect};
    use crate::wire::{Bitmap, CursorBitmap, TickReport, decode_output, encode_message};

    /// Records every message and answers from a script.
    struct ScriptedCore {
        seen: Rc<RefCell<Vec<Message>>>,
        replies: Vec<Reply>,
    }

    impl Core for ScriptedCore {
        fn send(&mut self, message: Message) -> Reply {
            self.seen.borrow_mut().push(message);
            if self.replies.is_empty() { Reply::None } else { self.replies.remove(0) }
        }
    }

    /// Paints each damage rect in one premultiplied colour.
    struct FillRaster {
        color: [u8; 4],
        calls: Rc<RefCell<u32>>,
    }

    impl Raster for FillRaster {
        fn render(&mut self, frame: &Frame, pixels: &mut [u8]) {
            *self.calls.borrow_mut() += 1;
            for rect in &frame.damage {
                if let Some(r) = pixel_rect(*rect, frame.size) {
                    for y in r.y..r.y + r.height {
                        for x in r.x..r.x + r.width {
                            let i = ((y * frame.size.width + x) * 4) as usize;
                            pixels[i..i + 4].copy_from_slice(&self.color);
                        }
                    }
                }
            }
        }
    }

    struct Harness {
        shell: Shell,
        seen: Rc<RefCell<Vec<Message>>>,
        renders: Rc<RefCell<u32>>,
    }

    fn harness(replies: Vec<Reply>) -> Harness {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let renders = Rc::new(RefCell::new(0));
        let core = ScriptedCore { seen: seen.clone(), replies };
        let raster = FillRaster { color: [64, 32, 0, 128], calls: renders.clone() };
        let cursor = FillRaster { color: [0, 0, 255, 255], calls: Rc::new(RefCell::new(0)) };
        Harness { shell: Shell::new(Box::new(core), Box::new(raster), Box::new(cursor)), seen, renders }
    }

    fn frame(width: u32, height: u32, damage: Vec<Rect>) -> Frame {
        Frame { size: Size { width, height }, root: Layer::plain(1), resources: Resources::default(), damage }
    }

    fn tick_with(frame: Option<Frame>, requests: Vec<Request>) -> Reply {
        Reply::Tick(Box::new(TickOutput {
            frame,
            requests,
            inputs: vec![InputResult { id: 4, consumed: true, text_input: false, native_drag_ready: false }],
            schedule: Schedule { due: Some(10.0), vsync: false },
            ..TickOutput::default()
        }))
    }

    fn tick_report(bytes: &[u8]) -> TickReport {
        match decode_output(bytes).unwrap() {
            Output::Tick(report) => report,
            other => panic!("expected a tick, got {other:?}"),
        }
    }

    #[test]
    fn time_never_decreases() {
        let mut h = harness(Vec::new());
        h.shell.tick(100.0);
        h.shell.tick(50.0);
        h.shell.tick(f64::NAN);
        h.shell.tick(f64::INFINITY);
        h.shell.tick(150.0);
        let ts: Vec<f64> = h.seen.borrow().iter().map(|m| m.t).collect();
        assert_eq!(ts, [100.0, 100.0, 100.0, 100.0, 150.0]);
    }

    #[test]
    fn undecodable_messages_never_reach_the_core() {
        let mut h = harness(Vec::new());
        let output = decode_output(h.shell.send_encoded(&[crate::wire::WIRE_VERSION, 0, 0])).unwrap();
        assert!(matches!(output, Output::Rejected(reason) if reason.contains("end")));
        assert!(h.seen.borrow().is_empty());
    }

    #[test]
    fn encoded_messages_reach_the_core() {
        let mut h = harness(Vec::new());
        let message = Message { t: 5.0, body: MessageBody::Input(Input { id: 1, kind: InputKind::Back }) };
        let output = decode_output(h.shell.send_encoded(&encode_message(&message))).unwrap();
        assert_eq!(output, Output::None);
        assert_eq!(h.seen.borrow().as_slice(), [message]);
    }

    #[test]
    fn load_results_are_forwarded() {
        let result = LoadResult { hash: [1; 32], ok: true, reason: None, diagnostics: Vec::new() };
        let mut h = harness(vec![Reply::Load(result.clone())]);
        let output = decode_output(h.shell.load(1.0, b"DSNPKG1\n".to_vec())).unwrap();
        assert_eq!(output, Output::Load(result));
        assert!(matches!(&h.seen.borrow()[0].body, MessageBody::Load(load) if load.archive == b"DSNPKG1\n"));
    }

    #[test]
    fn a_new_size_damages_everything_then_only_the_damage_is_presented() {
        let first = frame(4, 2, vec![Rect::new(0.0, 0.0, 4.0, 2.0)]);
        let second = frame(4, 2, vec![Rect::new(0.5, 0.0, 1.0, 1.0)]);
        let mut h = harness(vec![tick_with(Some(first), Vec::new()), tick_with(Some(second), Vec::new())]);

        let report = tick_report(h.shell.tick(1.0));
        let frame_report = report.frame.unwrap();
        assert_eq!(frame_report.damage, [PixelRect { x: 0, y: 0, width: 4, height: 2 }]);
        assert_eq!(&h.shell.pixels()[0..4], [128, 64, 0, 128]);
        assert_eq!(
            report.inputs,
            [InputResult { id: 4, consumed: true, text_input: false, native_drag_ready: false }]
        );
        assert_eq!(report.schedule, Schedule { due: Some(10.0), vsync: false });

        let report = tick_report(h.shell.tick(2.0));
        assert_eq!(report.frame.unwrap().damage, [PixelRect { x: 0, y: 0, width: 2, height: 1 }]);
        assert_eq!(*h.renders.borrow(), 2);
        assert_eq!(h.shell.size(), Size { width: 4, height: 2 });
    }

    #[test]
    fn ticks_without_a_frame_render_nothing() {
        let mut h = harness(vec![tick_with(None, Vec::new())]);
        let report = tick_report(h.shell.tick(1.0));
        assert_eq!(report.frame, None);
        assert_eq!(*h.renders.borrow(), 0);
    }

    #[test]
    fn frames_too_large_to_allocate_are_dropped() {
        let huge = frame(100_000, 100_000, Vec::new());
        let mut h = harness(vec![tick_with(Some(huge), Vec::new())]);
        assert_eq!(tick_report(h.shell.tick(1.0)).frame, None);
        assert_eq!(*h.renders.borrow(), 0);
    }

    #[test]
    fn many_damage_rects_merge_into_their_bounds() {
        let first = frame(100, 10, Vec::new());
        let rects = (0..40).map(|i| Rect::new(i as f32 * 2.0, 1.0, 1.0, 1.0)).collect();
        let second = frame(100, 10, rects);
        let mut h = harness(vec![tick_with(Some(first), Vec::new()), tick_with(Some(second), Vec::new())]);
        h.shell.tick(1.0);
        let report = tick_report(h.shell.tick(2.0));
        assert_eq!(report.frame.unwrap().damage, [PixelRect { x: 0, y: 1, width: 79, height: 1 }]);
    }

    #[test]
    fn cursor_images_are_rasterized_and_other_requests_pass_through() {
        let image = CursorImage {
            frame: frame(2, 1, vec![Rect::new(0.0, 0.0, 2.0, 1.0)]),
            hotspot: Point { x: 1.0, y: 0.0 },
        };
        let requests = vec![
            Request::Cursor { kind: Cursor::Custom, image: Some(Box::new(image)) },
            Request::Cursor {
                kind: Cursor::Rotate,
                image: Some(Box::new(CursorImage {
                    frame: frame(1000, 1, Vec::new()),
                    hotspot: Point::default(),
                })),
            },
            Request::ClipboardWrite { text: "x".into() },
        ];
        let mut h = harness(vec![tick_with(None, requests)]);
        let report = tick_report(h.shell.tick(1.0));
        assert_eq!(
            report.requests,
            [
                ShellRequest::Cursor {
                    kind: Cursor::Custom,
                    image: Some(CursorBitmap {
                        bitmap: Bitmap { width: 2, height: 1, pixels: vec![0, 0, 255, 255, 0, 0, 255, 255] },
                        hotspot: Point { x: 1.0, y: 0.0 },
                    }),
                },
                ShellRequest::Cursor { kind: Cursor::Rotate, image: None },
                ShellRequest::ClipboardWrite { text: "x".into() },
            ]
        );
    }

    include!("opaque_source_tests.rs");

    #[test]
    fn overlapping_opaque_damage_keeps_presented_pixels_in_the_raw_buffer() {
        use desen_render_cpu::{RenderReport, Renderer};

        struct RecordedRenderer {
            renderer: Renderer,
            reports: Rc<RefCell<Vec<RenderReport>>>,
        }

        impl Raster for RecordedRenderer {
            fn render(&mut self, frame: &Frame, pixels: &mut [u8]) {
                self.reports.borrow_mut().push(self.renderer.render(frame, pixels).unwrap());
            }

            fn pixels_opaque(&self, rect: PixelRect) -> bool {
                Raster::pixels_opaque(&self.renderer, rect)
            }
        }

        let rect = |id, bounds, color| Part {
            id,
            kind: PartKind::Rect(RectPart {
                bounds,
                radii: NO_RADII,
                fill: Some(Paint::Solid(color)),
                borders: Borders::none(),
                shadows: Vec::new(),
            }),
        };
        let mut first = frame(16, 12, vec![Rect::new(0.0, 0.0, 16.0, 12.0)]);
        first.root.parts = vec![
            rect(2, Rect::new(0.0, 0.0, 16.0, 12.0), Rgba8::new(30, 80, 170, 255)),
            rect(3, Rect::new(6.0, 6.0, 3.0, 2.0), Rgba8::new(220, 20, 70, 129)),
        ];
        let mut second = first.clone();
        second.root.parts[1] = rect(3, Rect::new(6.0, 6.0, 3.0, 2.0), Rgba8::new(10, 210, 40, 127));
        // The host reports these original rectangles; the real renderer
        // paints their union as three disjoint proved opaque regions.
        second.damage = vec![Rect::new(0.0, 0.0, 10.0, 10.0), Rect::new(5.0, 5.0, 10.0, 7.0)];
        let frames = [first, second];
        let core = ScriptedCore {
            seen: Rc::new(RefCell::new(Vec::new())),
            replies: frames.iter().cloned().map(|frame| tick_with(Some(frame), Vec::new())).collect(),
        };
        let reports = Rc::new(RefCell::new(Vec::new()));
        let raster = RecordedRenderer { renderer: Renderer::new(), reports: reports.clone() };
        let mut shell = Shell::new(Box::new(core), Box::new(raster), Box::new(Renderer::new()));
        let mut oracle = Renderer::new();
        let mut expected = vec![0; 16 * 12 * 4];
        let mut copies = Vec::new();
        let mut pointers = Vec::new();
        let mut snapshots = Vec::new();
        for (index, frame) in frames.iter().enumerate() {
            PRESENTED_BYTES.with(|count| count.set(0));
            let output = tick_report(shell.tick(index as f64 + 1.0));
            copies.push(PRESENTED_BYTES.with(std::cell::Cell::get));
            pointers.push((shell.pixels().as_ptr(), shell.host.pixels().as_ptr()));
            oracle.invalidate();
            let expected_report = oracle.render(frame, &mut expected).unwrap();
            let painted = if index == 0 {
                desen_render_cpu::PixelRect::new(0, 0, 16, 12)
            } else {
                desen_render_cpu::PixelRect::new(0, 0, 15, 12)
            };
            assert_eq!(
                reports.borrow()[index],
                RenderReport { painted, skipped: expected_report.skipped },
                "raster report, frame {index}"
            );
            let damage = frame.damage.iter().filter_map(|rect| pixel_rect(*rect, frame.size)).collect();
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
            assert!(expected.chunks_exact(4).all(|pixel| pixel[3] == 255));
            assert_eq!(shell.host.pixels(), expected, "fragmented and full repaint, frame {index}");
            assert_eq!(shell.pixels(), exact_straight(&expected), "straight RGBA, frame {index}");
            snapshots.push(expected.clone());
        }
        assert_ne!(snapshots[0], snapshots[1], "the overlapping damage updates real pixels");
        // Check the work and ownership bounds only after the complete RGBA
        // and frame-report oracles have passed for both frames.
        assert_eq!(copies, [0, 0], "proved opaque damage needs no straight-alpha reconstruction");
        for (presented, raw) in &pointers {
            assert_eq!(presented, raw, "presentation borrows the real renderer buffer");
            assert_eq!(*raw, pointers[0].1, "the same size retains the raw allocation");
        }
        assert!(shell.present.is_empty(), "opaque frames never allocate the fallback buffer");
    }

    #[test]
    fn a_semantics_only_tick_reaches_the_actual_shell_output_without_a_frame() {
        use desen_frame::{SemanticsDiff, SemanticsNode};
        let marker = "real-semantic-payload-custody-71";
        let node = SemanticsNode {
            id: "real-owner/+actual-child".to_string(),
            parent: None,
            index: 0,
            role: "button".to_string(),
            name: marker.to_string(),
            description: String::new(),
            value: None,
            states: Vec::new(),
            relations: Vec::new(),
            actions: vec!["activate".to_string()],
            bounds: Rect { x: 10.0, y: 20.0, width: 30.0, height: 40.0 },
            live: None,
            protected: false,
            custom_actions: Vec::new(),
            name_from_relation: false,
            description_from_relation: false,
        };
        let mut h = harness(vec![Reply::Tick(Box::new(TickOutput {
            semantics: Some(SemanticsDiff { add: vec![node], ..SemanticsDiff::default() }),
            ..TickOutput::default()
        }))]);
        let encoded = h.shell.tick(3.0).to_vec();
        // The normal decoder must still accept the whole real product output.
        assert!(matches!(crate::wire::decode_output(&encoded), Ok(crate::wire::Output::Tick(_))));
        assert!(
            encoded.windows(marker.len()).any(|bytes| bytes == marker.as_bytes()),
            "the actual Core semantics payload was dropped before leaving sharedHost/wire"
        );
        assert_eq!(*h.renders.borrow(), 0, "semantics output must not require or invent a Frame");
    }
}
