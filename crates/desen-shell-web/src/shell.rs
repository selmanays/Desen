//! One engine instance behind the page.
//!
//! The shell owns the core and the renderer through two small traits so it
//! can be driven and tested without either: [`Core`] is the message-stream
//! API of spec 09 §4–§6, [`Raster`] turns a Frame into pixels.

#![forbid(unsafe_code)]

use desen_frame::{CursorImage, Frame, Load, LoadResult, Message, MessageBody, Size, TickOutput};

use crate::pixels::{buffer_len, pixel_rect, unpremultiply_rect};
use crate::wire::{
    Bitmap, CursorBitmap, FrameReport, Output, PixelRect, ShellRequest, TickReport, decode_message,
    encode_output_into,
};

/// The core's answer to one message.
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    /// Messages other than `load` and `tick` are answered by a later tick.
    None,
    Load(LoadResult),
    Tick(Box<TickOutput>),
}

/// The engine as a shell drives it (spec 09 §4–§6).
pub trait Core {
    fn send(&mut self, message: Message) -> Reply;
}

/// A renderer (spec 09 §3).
pub trait Raster {
    /// Paints `frame` into `pixels`: premultiplied RGBA8, row-major,
    /// `frame.size` large. The buffer holds the previous frame of the same
    /// size, so only the damage needs painting.
    fn render(&mut self, frame: &Frame, pixels: &mut [u8]);
}

/// Cursor images larger than this on either side are not rasterized.
pub const MAX_CURSOR_SIDE: u32 = 512;

/// More damage rectangles than this are merged into their bounding box.
const MAX_DAMAGE_RECTS: usize = 32;

/// A premultiplied render target and its size.
struct Target {
    size: Size,
    pixels: Vec<u8>,
}

impl Target {
    fn empty() -> Self {
        Target { size: Size::default(), pixels: Vec::new() }
    }

    /// Resizes to `size` (clearing the pixels) when it differs; returns
    /// whether it did, or `None` when the size is not allowed.
    fn fit(&mut self, size: Size) -> Option<bool> {
        let len = buffer_len(size)?;
        if size == self.size && self.pixels.len() == len {
            return Some(false);
        }
        self.size = size;
        self.pixels = vec![0; len];
        Some(true)
    }
}

pub struct Shell {
    core: Box<dyn Core>,
    raster: Box<dyn Raster>,
    cursor_raster: Box<dyn Raster>,
    last_t: f64,
    target: Target,
    /// The last frame as straight-alpha RGBA8, what the page copies.
    present: Vec<u8>,
    cursor_target: Target,
    output: Vec<u8>,
}

impl Shell {
    /// `cursor_raster` renders the small cursor Frames (spec 09 §5.8), a
    /// stream separate from the window's.
    pub fn new(core: Box<dyn Core>, raster: Box<dyn Raster>, cursor_raster: Box<dyn Raster>) -> Shell {
        Shell {
            core,
            raster,
            cursor_raster,
            last_t: 0.0,
            target: Target::empty(),
            present: Vec::new(),
            cursor_target: Target::empty(),
            output: Vec::new(),
        }
    }

    /// Sends one message and returns the encoded [`Output`].
    pub fn send(&mut self, mut message: Message) -> &[u8] {
        message.t = self.clamp_time(message.t);
        let reply = self.core.send(message);
        let output = self.answer(reply);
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

    /// The last encoded output.
    pub fn output(&self) -> &[u8] {
        &self.output
    }

    /// The last rendered frame as straight-alpha RGBA8, `size()` large.
    pub fn pixels(&self) -> &[u8] {
        &self.present
    }

    pub fn size(&self) -> Size {
        self.target.size
    }

    /// Spec 09 §4.1 item 2: `t` never decreases; a smaller or non-finite
    /// value is clamped to the previous one.
    fn clamp_time(&mut self, t: f64) -> f64 {
        if t.is_finite() && t > self.last_t {
            self.last_t = t;
        }
        self.last_t
    }

    fn encode(&mut self, output: &Output) -> &[u8] {
        self.output = encode_output_into(output, std::mem::take(&mut self.output));
        &self.output
    }

    fn answer(&mut self, reply: Reply) -> Output {
        match reply {
            Reply::None => Output::None,
            Reply::Load(result) => Output::Load(result),
            Reply::Tick(tick) => {
                let tick = *tick;
                let frame = tick.frame.and_then(|frame| self.render(&frame));
                let cursor_raster = &mut self.cursor_raster;
                let cursor_target = &mut self.cursor_target;
                let mut rasterize =
                    |image: &CursorImage| rasterize_cursor(cursor_raster.as_mut(), cursor_target, image);
                let requests = tick
                    .requests
                    .into_iter()
                    .map(|r| ShellRequest::from_request(r, &mut rasterize))
                    .collect();
                Output::Tick(TickReport {
                    frame,
                    requests,
                    inputs: tick.inputs,
                    schedule: tick.schedule,
                    diagnostics: tick.diagnostics,
                })
            }
        }
    }

    /// Renders `frame` and brings its damage into the presented buffer.
    /// A frame whose size cannot be allocated is dropped.
    fn render(&mut self, frame: &Frame) -> Option<FrameReport> {
        let size = frame.size;
        let resized = self.target.fit(size)?;
        if resized {
            self.present = vec![0; self.target.pixels.len()];
        }
        self.raster.render(frame, &mut self.target.pixels);
        let full = PixelRect { x: 0, y: 0, width: size.width, height: size.height };
        let mut damage: Vec<PixelRect> = if resized {
            vec![full]
        } else {
            frame.damage.iter().filter_map(|rect| pixel_rect(*rect, size)).collect()
        };
        if damage.len() > MAX_DAMAGE_RECTS {
            damage = vec![bounding_box(&damage)];
        }
        if size.width == 0 || size.height == 0 {
            damage.clear();
        }
        for rect in &damage {
            unpremultiply_rect(&self.target.pixels, &mut self.present, size.width, *rect);
        }
        Some(FrameReport { width: size.width, height: size.height, damage })
    }
}

fn bounding_box(rects: &[PixelRect]) -> PixelRect {
    let x0 = rects.iter().map(|r| r.x).min().unwrap_or(0);
    let y0 = rects.iter().map(|r| r.y).min().unwrap_or(0);
    let x1 = rects.iter().map(|r| r.x + r.width).max().unwrap_or(0);
    let y1 = rects.iter().map(|r| r.y + r.height).max().unwrap_or(0);
    PixelRect { x: x0, y: y0, width: x1 - x0, height: y1 - y0 }
}

fn rasterize_cursor(
    raster: &mut dyn Raster,
    target: &mut Target,
    image: &CursorImage,
) -> Option<CursorBitmap> {
    let size = image.frame.size;
    if size.width == 0 || size.height == 0 || size.width > MAX_CURSOR_SIDE || size.height > MAX_CURSOR_SIDE {
        return None;
    }
    target.fit(size)?;
    raster.render(&image.frame, &mut target.pixels);
    let mut pixels = vec![0; target.pixels.len()];
    let full = PixelRect { x: 0, y: 0, width: size.width, height: size.height };
    unpremultiply_rect(&target.pixels, &mut pixels, size.width, full);
    Some(CursorBitmap {
        bitmap: Bitmap { width: size.width, height: size.height, pixels },
        hotspot: image.hotspot,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use desen_frame::*;

    use super::*;
    use crate::wire::{decode_output, encode_message};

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
            inputs: vec![InputResult { id: 4, consumed: true }],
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
        assert_eq!(report.inputs, [InputResult { id: 4, consumed: true }]);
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
}
