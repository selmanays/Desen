//! One engine instance behind a window.
//!
//! The host owns the core and the renderers through two small traits so it
//! can be driven and tested without either: [`Core`] is the message-stream
//! API of spec 09 §4–§6, [`Raster`] turns a Frame into pixels. It renders
//! every Frame into a premultiplied RGBA8 buffer and answers each message
//! with a [`HostOutput`] a platform acts on.

#![forbid(unsafe_code)]

use std::collections::BTreeSet;

use desen_frame::{
    CredentialValue, CursorImage, EditCommand, EditMenuKind, Frame, HttpRequest, InputResult, LoadResult,
    Message, NavigationOperation, Point, Rect, Request, RuntimeDiagnostic, Schedule, Size, StoreFile,
    StoreOperation, TextInputSession,
};

use crate::pixels::{PixelRect, buffer_len, pixel_rect};
use crate::raster::Raster;

/// The core's answer to one message.
pub use desen_core::engine::Reply;

/// The engine as a shell drives it (spec 09 §4–§6).
pub trait Core {
    fn send(&mut self, message: Message) -> Reply;
}

impl Core for desen_core::engine::Engine {
    fn send(&mut self, message: Message) -> Reply {
        desen_core::engine::Engine::send(self, message)
    }
}

/// Cursor images larger than this on either side are not rasterized.
pub const MAX_CURSOR_SIDE: u32 = 512;

/// More damage rectangles than this are merged into their bounding box.
const MAX_DAMAGE_RECTS: usize = 32;

/// A rendered frame: the host's buffer now holds it and `damage` lists the
/// rectangles that changed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameReport {
    pub width: u32,
    pub height: u32,
    pub damage: Vec<PixelRect>,
}

/// RGBA8 pixels, row-major. A host makes them premultiplied, as the
/// renderer paints them; the web shell turns them to straight alpha before
/// they cross its wire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Bitmap {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CursorBitmap {
    pub bitmap: Bitmap,
    /// Device px inside the bitmap.
    pub hotspot: Point,
}

/// Frozen M2 pixels keep a distinct platform purpose from cursor images.
#[derive(Debug, Clone, PartialEq)]
pub struct DragBitmap {
    pub bitmap: Bitmap,
    pub hotspot: Point,
}

/// A request as a platform receives it: `desen_frame::Request` with the
/// cursor and drag images rasterized. Its wire tags are assigned explicitly.
#[derive(Debug, Clone, PartialEq)]
pub enum ShellRequest {
    MediaOpen(Box<desen_frame::MediaOpen>),
    MediaUpdate {
        id: u64,
        settings: desen_frame::MediaSettings,
    },
    MediaClose {
        id: u64,
    },
    StorageWrite {
        key: [u8; 32],
        value: Vec<u8>,
    },
    StorageDelete {
        key: [u8; 32],
    },
    ClipboardWrite {
        text: String,
    },
    ClipboardRead {
        id: u64,
    },
    OpenUrl {
        url: String,
    },
    Cursor {
        kind: desen_frame::Cursor,
        image: Option<CursorBitmap>,
    },
    EditMenu {
        kind: EditMenuKind,
        position: Point,
        anchor: Rect,
        commands: Vec<EditCommand>,
        token: u64,
    },
    EditMenuClose,
    TextInput(TextInputSession),
    Window {
        id: u64,
        title: Option<String>,
        fullscreen: Option<bool>,
    },
    RequestCancel {
        id: u64,
    },
    FileOpen {
        id: u64,
        multiple: bool,
        accept: Vec<String>,
    },
    FileSave {
        id: u64,
        name: String,
        content: Option<Vec<u8>>,
        url: Option<String>,
    },
    HttpCancel {
        id: u64,
    },
    ImageFetch {
        id: u64,
        url: String,
    },
    Http(HttpRequest),
    DirectoryOpen {
        id: u64,
    },
    Store {
        id: u64,
        operation: StoreOperation,
        store: Option<String>,
        prefix: Option<String>,
        revision: Option<String>,
        label: Option<String>,
        files: Vec<StoreFile>,
    },
    Navigation {
        operation: NavigationOperation,
        url: Option<String>,
        input: Option<u64>,
    },
    CredentialStore {
        slot: String,
        value: CredentialValue,
        persist: bool,
    },
    CredentialClear {
        slots: Vec<String>,
    },
    DragPrepare {
        mode: desen_frame::DragPreparationMode,
        id: u64,
        input: u64,
        pointer: u64,
        effect: desen_frame::DragEffect,
        text: Option<String>,
        files: Vec<desen_frame::DragFile>,
        image_required: bool,
        image: Option<DragBitmap>,
        source_epoch: u64,
        press: Point,
        slop: f32,
        to_local: desen_frame::Transform,
    },
    DragOffer {
        id: u64,
        input: u64,
        pointer: u64,
        effect: desen_frame::DragEffect,
        text: Option<String>,
        files: Vec<desen_frame::DragFile>,
        image_required: bool,
        image: Option<DragBitmap>,
    },
    DragAdmission {
        id: u64,
        started: bool,
    },
}

impl ShellRequest {
    /// Converts a core request; `rasterize` renders a cursor image and may
    /// fail, in which case the cursor request carries no image.
    pub fn from_request(
        request: Request,
        rasterize: &mut dyn FnMut(&CursorImage) -> Option<CursorBitmap>,
    ) -> ShellRequest {
        match request {
            Request::DragAdmission { id, started } => ShellRequest::DragAdmission { id, started },
            Request::MediaOpen(request) => ShellRequest::MediaOpen(request),
            Request::MediaUpdate { id, settings } => ShellRequest::MediaUpdate { id, settings },
            Request::MediaClose { id } => ShellRequest::MediaClose { id },
            Request::StorageWrite { key, value } => ShellRequest::StorageWrite { key, value },
            Request::StorageDelete { key } => ShellRequest::StorageDelete { key },
            Request::ClipboardWrite { text } => ShellRequest::ClipboardWrite { text },
            Request::ClipboardRead { id } => ShellRequest::ClipboardRead { id },
            Request::OpenUrl { url } => ShellRequest::OpenUrl { url },
            Request::Cursor { kind, image } => {
                ShellRequest::Cursor { kind, image: image.and_then(|image| rasterize(&image)) }
            }
            Request::EditMenu { kind, position, anchor, commands, token } => {
                ShellRequest::EditMenu { kind, position, anchor, commands, token }
            }
            Request::EditMenuClose => ShellRequest::EditMenuClose,
            Request::TextInput(session) => ShellRequest::TextInput(session),
            Request::Window { id, title, fullscreen } => ShellRequest::Window { id, title, fullscreen },
            Request::RequestCancel { id } => ShellRequest::RequestCancel { id },
            Request::FileOpen { id, multiple, accept } => ShellRequest::FileOpen { id, multiple, accept },
            Request::FileSave { id, name, content, url } => ShellRequest::FileSave { id, name, content, url },
            Request::HttpCancel { id } => ShellRequest::HttpCancel { id },
            Request::ImageFetch { id, url } => ShellRequest::ImageFetch { id, url },
            Request::Http(http) => ShellRequest::Http(http),
            Request::DirectoryOpen { id } => ShellRequest::DirectoryOpen { id },
            Request::Store { id, operation, store, prefix, revision, label, files } => {
                ShellRequest::Store { id, operation, store, prefix, revision, label, files }
            }
            Request::CredentialStore { slot, value, persist } => {
                ShellRequest::CredentialStore { slot, value, persist }
            }
            Request::CredentialClear { slots } => ShellRequest::CredentialClear { slots },
            Request::DragPrepare(preparation) => ShellRequest::DragPrepare {
                mode: preparation.mode,
                id: preparation.offer.id,
                input: preparation.offer.input,
                pointer: preparation.offer.pointer,
                effect: preparation.offer.effect,
                text: preparation.offer.text,
                files: preparation.offer.files,
                image_required: preparation.image_required,
                image: None,
                source_epoch: preparation.source_epoch,
                press: preparation.press,
                slop: preparation.slop,
                to_local: preparation.to_local,
            },
            Request::DragOffer(offer) => ShellRequest::DragOffer {
                id: offer.id,
                input: offer.input,
                pointer: offer.pointer,
                effect: offer.effect,
                text: offer.text,
                files: offer.files,
                image_required: offer.image.is_some(),
                image: None,
            },
            Request::Navigation { operation, url, input } => {
                ShellRequest::Navigation { operation, url, input }
            }
        }
    }
}

/// A tick's outputs (spec 09 §5.1) with the Frame already rendered.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TickReport {
    pub frame: Option<FrameReport>,
    pub semantics: Option<desen_frame::SemanticsDiff>,
    pub requests: Vec<ShellRequest>,
    pub inputs: Vec<InputResult>,
    pub schedule: Schedule,
    pub diagnostics: Vec<RuntimeDiagnostic>,
}

/// The host's answer to one message.
#[derive(Debug, Clone, PartialEq)]
pub enum HostOutput {
    /// The message needs no answer.
    None,
    Load(LoadResult),
    Tick(TickReport),
}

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

pub struct Host {
    core: Box<dyn Core>,
    raster: Box<dyn Raster>,
    cursor_raster: Box<dyn Raster>,
    last_t: f64,
    media_resources: BTreeSet<u64>,
    pending_drag_images: BTreeSet<u64>,
    // One actual scene owner shared by decoder repaints and pending M2 images.
    media_frame: Option<Frame>,
    target: Target,
    cursor_target: Target,
}

impl Host {
    /// `cursor_raster` renders the small cursor Frames (spec 09 §5.8), a
    /// stream separate from the window's.
    pub fn new(core: Box<dyn Core>, raster: Box<dyn Raster>, cursor_raster: Box<dyn Raster>) -> Host {
        Host {
            core,
            raster,
            cursor_raster,
            last_t: 0.0,
            media_resources: BTreeSet::new(),
            pending_drag_images: BTreeSet::new(),
            media_frame: None,
            target: Target::empty(),
            cursor_target: Target::empty(),
        }
    }

    /// Sends one message and renders what the core answers.
    pub fn send(&mut self, mut message: Message) -> HostOutput {
        message.t = self.clamp_time(message.t);
        match &message.body {
            desen_frame::MessageBody::Load(_) => self.pending_drag_images.clear(),
            desen_frame::MessageBody::Data(reply)
                if matches!(
                    reply.part,
                    desen_frame::DataPart::Update { value: desen_frame::ReplyValue::Bool(true) }
                        | desen_frame::DataPart::End { .. }
                        | desen_frame::DataPart::Error { .. }
                        | desen_frame::DataPart::Cancelled
                ) =>
            {
                self.pending_drag_images.remove(&reply.request);
            }
            _ => {}
        }
        self.release_repaint_frame();
        let reply = self.core.send(message);
        self.answer(reply)
    }

    /// The last rendered frame as premultiplied RGBA8, `size()` large.
    pub fn pixels(&self) -> &[u8] {
        &self.target.pixels
    }

    /// Whether the current pixel region is known fully opaque.
    pub fn pixels_opaque(&self, rect: PixelRect) -> bool {
        self.raster.pixels_opaque(rect)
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

    fn release_repaint_frame(&mut self) {
        if self.media_resources.is_empty() && self.pending_drag_images.is_empty() {
            self.media_frame = None;
        }
    }

    fn answer(&mut self, reply: Reply) -> HostOutput {
        match reply {
            Reply::None => HostOutput::None,
            Reply::Load(result) => {
                if result.ok {
                    self.media_resources.clear();
                    self.pending_drag_images.clear();
                    self.media_frame = None;
                }
                HostOutput::Load(result)
            }
            Reply::Tick(tick) => {
                let tick = *tick;
                for request in &tick.requests {
                    match request {
                        Request::DragOffer(offer) if offer.image.is_some() => {
                            self.pending_drag_images.insert(offer.id);
                        }
                        Request::DragOffer(offer) => {
                            self.pending_drag_images.remove(&offer.id);
                        }
                        Request::RequestCancel { id } => {
                            self.pending_drag_images.remove(id);
                        }
                        _ => {}
                    }
                }
                self.release_repaint_frame();
                let requested = tick.requests.iter().find_map(|request| match request {
                    Request::DragOffer(offer) if self.pending_drag_images.contains(&offer.id) => {
                        offer.image.as_deref().cloned()
                    }
                    _ => None,
                });
                let mut captured = None;
                let mut prepared_images = Vec::new();
                // A refresh may have no new Core Frame: consume the last actual
                // rendered scene, with its already-consumed resource stream.
                let source = tick.frame.or_else(|| requested.as_ref().and_then(|_| self.media_frame.take()));
                let frame = source.and_then(|frame| {
                    if tick.requests.iter().any(|request| matches!(request, Request::DragPrepare(_))) {
                        self.render_preparing(frame, requested.as_ref(), &tick.requests, &mut prepared_images)
                            .map(|(report, snapshot)| {
                                captured = snapshot;
                                report
                            })
                    } else if let Some(layer) = requested {
                        self.render_capturing(frame, Some(&layer)).map(|(report, snapshot)| {
                            captured = snapshot;
                            report
                        })
                    } else {
                        self.render(frame)
                    }
                });
                let cursor_raster = &mut self.cursor_raster;
                let cursor_target = &mut self.cursor_target;
                let mut rasterize =
                    |image: &CursorImage| rasterize_cursor(cursor_raster.as_mut(), cursor_target, image);
                let requests = tick
                    .requests
                    .into_iter()
                    .map(|r| match r {
                        Request::DragPrepare(preparation) => {
                            let image = preparation.offer.image.as_ref().and_then(|source| {
                                let index =
                                    prepared_images.iter().position(|(id, _)| *id == preparation.offer.id)?;
                                let (_, snapshot) = prepared_images.swap_remove(index);
                                drag_bitmap(source, snapshot)
                            });
                            ShellRequest::DragPrepare {
                                mode: preparation.mode,
                                id: preparation.offer.id,
                                input: preparation.offer.input,
                                pointer: preparation.offer.pointer,
                                effect: preparation.offer.effect,
                                text: preparation.offer.text,
                                files: preparation.offer.files,
                                image_required: preparation.image_required,
                                image,
                                source_epoch: preparation.source_epoch,
                                press: preparation.press,
                                slop: preparation.slop,
                                to_local: preparation.to_local,
                            }
                        }
                        Request::DragOffer(offer) => {
                            let image_required = offer.image.is_some();
                            let image = offer.image.as_ref().and_then(|source| {
                                let snapshot =
                                    captured.take().filter(|snapshot| snapshot.layer == source.layer)?;
                                drag_bitmap(source, snapshot)
                            });
                            ShellRequest::DragOffer {
                                id: offer.id,
                                input: offer.input,
                                pointer: offer.pointer,
                                effect: offer.effect,
                                text: offer.text,
                                files: offer.files,
                                image_required,
                                image,
                            }
                        }
                        other => ShellRequest::from_request(other, &mut rasterize),
                    })
                    .collect();
                HostOutput::Tick(TickReport {
                    frame,
                    semantics: tick.semantics,
                    requests,
                    inputs: tick.inputs,
                    schedule: tick.schedule,
                    diagnostics: tick.diagnostics,
                })
            }
        }
    }

    /// Renders `frame` and reports its damage. A frame whose size cannot be
    /// allocated is dropped.
    fn render(&mut self, frame: Frame) -> Option<FrameReport> {
        self.render_capturing(frame, None).map(|(report, _)| report)
    }

    fn render_capturing(
        &mut self,
        frame: Frame,
        image: Option<&desen_frame::DragImage>,
    ) -> Option<(FrameReport, Option<crate::raster::LayerSnapshot>)> {
        self.render_preparing(frame, image, &[], &mut Vec::new())
    }

    fn render_preparing(
        &mut self,
        mut frame: Frame,
        image: Option<&desen_frame::DragImage>,
        requests: &[Request],
        prepared_images: &mut Vec<(u64, crate::raster::LayerSnapshot)>,
    ) -> Option<(FrameReport, Option<crate::raster::LayerSnapshot>)> {
        let size = frame.size;
        let resized = self.target.fit(size)?;
        let snapshot = if let Some(image) = image {
            self.raster.render_capture(&frame, &mut self.target.pixels, image)
        } else {
            self.raster.render(&frame, &mut self.target.pixels);
            None
        };
        for request in requests {
            if let Request::DragPrepare(preparation) = request
                && preparation.image_required
                && let (Some(layer), Some(image)) = (&preparation.preview, &preparation.offer.image)
                && let Some(snapshot) =
                    self.raster.capture_projection(&frame, &mut self.target.pixels, layer, image)
            {
                prepared_images.push((preparation.offer.id, snapshot));
            }
        }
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
        for resource in &frame.resources.add {
            if let desen_frame::Resource::Media(media) = resource {
                self.media_resources.insert(media.id);
            }
        }
        for id in &frame.resources.remove {
            self.media_resources.remove(id);
        }
        // Move the actual complete scene into the decoder repaint owner.
        // Resource uploads were consumed already; retaining them would copy
        // or prolong encoded image/glyph buffers for no rendering purpose.
        frame.resources = Default::default();
        self.media_frame =
            (!self.media_resources.is_empty() || !self.pending_drag_images.is_empty()).then_some(frame);
        Some((FrameReport { width: size.width, height: size.height, damage }, snapshot))
    }

    pub fn accepts_media(&self, id: u64) -> bool {
        self.media_resources.contains(&id) && self.media_frame.is_some()
    }

    /// Platform pixels only: this path never calls Core::send.
    pub fn media(&mut self, image: desen_frame::ImageResource) -> Option<FrameReport> {
        if !self.media_resources.contains(&image.id) {
            return None;
        }
        let frame = self.media_frame.as_ref()?;
        let painted = self.raster.media(frame, image, &mut self.target.pixels)?;
        let damage = if painted.width == 0 || painted.height == 0 { Vec::new() } else { vec![painted] };
        Some(FrameReport { width: self.target.size.width, height: self.target.size.height, damage })
    }
}

fn drag_bitmap(
    source: &desen_frame::DragImage,
    snapshot: crate::raster::LayerSnapshot,
) -> Option<DragBitmap> {
    if snapshot.layer != source.layer {
        return None;
    }
    let bitmap = Bitmap { width: snapshot.width, height: snapshot.height, pixels: snapshot.pixels };
    let size = Size { width: bitmap.width, height: bitmap.height };
    if buffer_len(size) != Some(bitmap.pixels.len()) {
        return None;
    }
    let hotspot =
        Point { x: source.position.x - snapshot.x as f32, y: source.position.y - snapshot.y as f32 };
    if !hotspot.x.is_finite() || !hotspot.y.is_finite() {
        return None;
    }
    Some(DragBitmap { bitmap, hotspot })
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
    Some(CursorBitmap {
        bitmap: Bitmap { width: size.width, height: size.height, pixels: target.pixels.clone() },
        hotspot: image.hotspot,
    })
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use desen_frame::*;

    use super::*;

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
        host: Host,
        seen: Rc<RefCell<Vec<Message>>>,
        renders: Rc<RefCell<u32>>,
    }

    fn harness(replies: Vec<Reply>) -> Harness {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let renders = Rc::new(RefCell::new(0));
        let core = ScriptedCore { seen: seen.clone(), replies };
        let raster = FillRaster { color: [64, 32, 0, 128], calls: renders.clone() };
        let cursor = FillRaster { color: [0, 0, 128, 128], calls: Rc::new(RefCell::new(0)) };
        Harness { host: Host::new(Box::new(core), Box::new(raster), Box::new(cursor)), seen, renders }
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

    fn tick(host: &mut Host, t: f64) -> TickReport {
        match host.send(Message { t, body: MessageBody::Tick }) {
            HostOutput::Tick(report) => report,
            other => panic!("expected a tick, got {other:?}"),
        }
    }

    #[test]
    fn time_never_decreases() {
        let mut h = harness(Vec::new());
        for t in [100.0, 50.0, f64::NAN, f64::INFINITY, 150.0] {
            h.host.send(Message { t, body: MessageBody::Tick });
        }
        let ts: Vec<f64> = h.seen.borrow().iter().map(|m| m.t).collect();
        assert_eq!(ts, [100.0, 100.0, 100.0, 100.0, 150.0]);
    }

    #[test]
    fn messages_reach_the_core_and_load_results_come_back() {
        let result = LoadResult { hash: [1; 32], ok: true, reason: None, diagnostics: Vec::new() };
        let mut h = harness(vec![Reply::Load(result.clone())]);
        let load = Load { archive: b"DSNPKG1\n".to_vec(), hash: None, bindings: None };
        let output = h.host.send(Message { t: 1.0, body: MessageBody::Load(load.clone()) });
        assert_eq!(output, HostOutput::Load(result));
        let back = Message { t: 2.0, body: MessageBody::Input(Input { id: 1, kind: InputKind::Back }) };
        assert_eq!(h.host.send(back.clone()), HostOutput::None);
        assert_eq!(h.seen.borrow().as_slice(), [Message { t: 1.0, body: MessageBody::Load(load) }, back]);
    }

    #[test]
    fn a_new_size_damages_everything_then_only_the_damage_is_reported() {
        let first = frame(4, 2, vec![Rect::new(0.0, 0.0, 4.0, 2.0)]);
        let second = frame(4, 2, vec![Rect::new(0.5, 0.0, 1.0, 1.0)]);
        let mut h = harness(vec![tick_with(Some(first), Vec::new()), tick_with(Some(second), Vec::new())]);

        let report = tick(&mut h.host, 1.0);
        let frame_report = report.frame.unwrap();
        assert_eq!(frame_report.damage, [PixelRect { x: 0, y: 0, width: 4, height: 2 }]);
        // The host keeps the renderer's premultiplied pixels.
        assert_eq!(&h.host.pixels()[0..4], [64, 32, 0, 128]);
        assert_eq!(h.host.pixels().len(), 4 * 2 * 4);
        assert_eq!(
            report.inputs,
            [InputResult { id: 4, consumed: true, text_input: false, native_drag_ready: false }]
        );
        assert_eq!(report.schedule, Schedule { due: Some(10.0), vsync: false });

        let report = tick(&mut h.host, 2.0);
        assert_eq!(report.frame.unwrap().damage, [PixelRect { x: 0, y: 0, width: 2, height: 1 }]);
        assert_eq!(*h.renders.borrow(), 2);
        assert_eq!(h.host.size(), Size { width: 4, height: 2 });
    }

    #[test]
    fn ticks_without_a_frame_render_nothing() {
        let mut h = harness(vec![tick_with(None, Vec::new())]);
        assert_eq!(tick(&mut h.host, 1.0).frame, None);
        assert_eq!(*h.renders.borrow(), 0);
    }

    #[test]
    fn frames_too_large_to_allocate_are_dropped() {
        let huge = frame(100_000, 100_000, Vec::new());
        let mut h = harness(vec![tick_with(Some(huge), Vec::new())]);
        assert_eq!(tick(&mut h.host, 1.0).frame, None);
        assert_eq!(*h.renders.borrow(), 0);
        assert_eq!(h.host.size(), Size::default());
    }

    #[test]
    fn empty_frames_report_no_damage() {
        let empty = frame(0, 5, vec![Rect::new(0.0, 0.0, 1.0, 1.0)]);
        let mut h = harness(vec![tick_with(Some(empty), Vec::new())]);
        let report = tick(&mut h.host, 1.0).frame.unwrap();
        assert_eq!((report.width, report.height), (0, 5));
        assert!(report.damage.is_empty());
    }

    #[test]
    fn many_damage_rects_merge_into_their_bounds() {
        let first = frame(100, 10, Vec::new());
        let rects = (0..40).map(|i| Rect::new(i as f32 * 2.0, 1.0, 1.0, 1.0)).collect();
        let second = frame(100, 10, rects);
        let mut h = harness(vec![tick_with(Some(first), Vec::new()), tick_with(Some(second), Vec::new())]);
        tick(&mut h.host, 1.0);
        let report = tick(&mut h.host, 2.0);
        assert_eq!(report.frame.unwrap().damage, [PixelRect { x: 0, y: 1, width: 79, height: 1 }]);
    }

    #[test]
    fn cursor_images_are_rasterized_premultiplied_and_other_requests_pass_through() {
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
        let report = tick(&mut h.host, 1.0);
        assert_eq!(
            report.requests,
            [
                ShellRequest::Cursor {
                    kind: Cursor::Custom,
                    image: Some(CursorBitmap {
                        bitmap: Bitmap { width: 2, height: 1, pixels: vec![0, 0, 128, 128, 0, 0, 128, 128] },
                        hotspot: Point { x: 1.0, y: 0.0 },
                    }),
                },
                ShellRequest::Cursor { kind: Cursor::Rotate, image: None },
                ShellRequest::ClipboardWrite { text: "x".into() },
            ]
        );
    }

    #[test]
    fn http_requests_pass_through_in_order() {
        let http = HttpRequest {
            id: 7,
            method: HttpMethod::Post,
            url: "http://127.0.0.1:8787/api/tasks".into(),
            headers: vec![Header { name: "Content-Type".into(), value: "application/json".into() }],
            body: Some(HttpBody::Bytes(b"{\"title\":\"a\"}".to_vec())),
            credentials: vec![CredentialHeader {
                slot: "token".into(),
                header: "Authorization".into(),
                format: "Bearer {value}".into(),
            }],
            cookies: false,
            stream: None,
            timeout: 30_000,
        };
        let requests = vec![
            Request::HttpCancel { id: 6 },
            Request::Http(http.clone()),
            Request::ClipboardWrite { text: "x".into() },
        ];
        let mut h = harness(vec![tick_with(None, requests)]);
        assert_eq!(
            tick(&mut h.host, 1.0).requests,
            [
                ShellRequest::HttpCancel { id: 6 },
                ShellRequest::Http(http),
                ShellRequest::ClipboardWrite { text: "x".into() },
            ]
        );
    }

    #[test]
    fn native_drag_refresh_without_a_new_frame_captures_the_latest_actual_scene() {
        let painted = |color| {
            let mut preview = Layer::plain(20);
            preview.opacity = 0.6;
            preview.parts.push(Part {
                id: 21,
                kind: PartKind::Rect(RectPart {
                    bounds: Rect::new(0.0, 0.0, 2.0, 2.0),
                    radii: NO_RADII,
                    fill: Some(Paint::Solid(color)),
                    borders: Borders::none(),
                    shadows: Vec::new(),
                }),
            });
            let mut root = Layer::plain(1);
            root.parts.push(Part { id: 19, kind: PartKind::Layer(Box::new(preview)) });
            Frame {
                size: Size { width: 2, height: 2 },
                root,
                resources: Resources::default(),
                damage: vec![Rect::new(0.0, 0.0, 2.0, 2.0)],
            }
        };
        let offer = || {
            Request::DragOffer(Box::new(DragOffer {
                id: 41,
                input: 5,
                pointer: 3,
                effect: DragEffect::Copy,
                text: Some("same captured payload".into()),
                files: Vec::new(),
                image: Some(Box::new(DragImage {
                    layer: 20,
                    bounds: [0.0, 0.0, 2.0, 2.0],
                    position: Point { x: 1.0, y: 1.0 },
                })),
            }))
        };
        let seen = Rc::new(RefCell::new(Vec::new()));
        let core = ScriptedCore {
            seen: seen.clone(),
            replies: vec![
                tick_with(Some(painted(Rgba8::new(255, 0, 0, 255))), vec![offer()]),
                tick_with(Some(painted(Rgba8::new(0, 0, 255, 255))), Vec::new()),
                Reply::None,
                tick_with(None, vec![offer()]),
            ],
        };
        let mut host = Host::new(
            Box::new(core),
            Box::new(desen_render_cpu::Renderer::new()),
            Box::new(desen_render_cpu::Renderer::new()),
        );
        let pixels = |report: TickReport| {
            report.requests.into_iter().find_map(|request| match request {
                ShellRequest::DragOffer { id: 41, image: Some(image), .. } => Some(image.bitmap.pixels),
                _ => None,
            })
        };
        assert_eq!(pixels(tick(&mut host, 1.0)), Some([153, 0, 0, 153].repeat(4)));
        tick(&mut host, 2.0);
        assert_eq!(host.pixels(), [0, 0, 153, 153].repeat(4));
        host.send(Message {
            t: 3.0,
            body: MessageBody::Data(DataReply {
                request: 41,
                part: DataPart::Update { value: ReplyValue::Bool(false) },
            }),
        });
        assert_eq!(
            pixels(tick(&mut host, 4.0)),
            Some([0, 0, 153, 153].repeat(4)),
            "same-id frame=None refresh uses the latest actual blue scene, never the first red bitmap"
        );
        assert_eq!(seen.borrow().len(), 4, "capture never invents another Core task/message");
    }

    #[test]
    fn press_reservation_captures_only_real_sidecar_pixels_without_painting_or_resending_the_window() {
        let mut root = Layer::plain(1);
        root.parts.push(Part {
            id: 2,
            kind: PartKind::Rect(RectPart {
                bounds: Rect::new(0.0, 0.0, 2.0, 2.0),
                radii: NO_RADII,
                fill: Some(Paint::Solid(Rgba8::new(0, 0, 255, 255))),
                borders: Borders::none(),
                shadows: Vec::new(),
            }),
        });
        let normal = Frame {
            size: Size { width: 2, height: 2 },
            root,
            resources: Resources::default(),
            damage: vec![Rect::new(0.0, 0.0, 2.0, 2.0)],
        };
        let mut preview = Layer::plain(20);
        preview.opacity = 0.6;
        preview.parts.push(Part {
            id: 21,
            kind: PartKind::Rect(RectPart {
                bounds: Rect::new(0.0, 0.0, 2.0, 2.0),
                radii: NO_RADII,
                fill: Some(Paint::Solid(Rgba8::new(255, 0, 0, 255))),
                borders: Borders::none(),
                shadows: Vec::new(),
            }),
        });
        let offer = |id, image| DragOffer {
            id,
            input: 5,
            pointer: 3,
            effect: DragEffect::Copy,
            text: Some("same press payload".into()),
            files: Vec::new(),
            image,
        };
        let prepare = |id, required, preview, image| {
            Request::DragPrepare(Box::new(desen_frame::DragPreparation {
                mode: desen_frame::DragPreparationMode::Press,
                offer: offer(id, image),
                preview,
                image_required: required,
                source_epoch: 7,
                press: Point { x: 1.0, y: 1.0 },
                slop: 3.0,
                to_local: desen_frame::IDENTITY,
            }))
        };
        let actual = prepare(
            41,
            true,
            Some(Box::new(preview)),
            Some(Box::new(DragImage {
                layer: 20,
                bounds: [0.0, 0.0, 2.0, 2.0],
                position: Point { x: 1.0, y: 1.0 },
            })),
        );
        let missing = prepare(42, true, None, None);
        let hidden = prepare(43, false, None, None);
        let seen = Rc::new(RefCell::new(Vec::new()));
        let core = ScriptedCore {
            seen: seen.clone(),
            replies: vec![tick_with(Some(normal), vec![actual, missing, hidden])],
        };
        let mut host = Host::new(
            Box::new(core),
            Box::new(desen_render_cpu::Renderer::new()),
            Box::new(desen_render_cpu::Renderer::new()),
        );
        let out = tick(&mut host, 1.0);
        let mut captured = None;
        let mut missing_seen = false;
        let mut hidden_seen = false;
        for request in out.requests {
            match request {
                ShellRequest::DragPrepare {
                    mode: desen_frame::DragPreparationMode::Press,
                    id: 41,
                    input,
                    pointer,
                    effect,
                    text,
                    files,
                    image_required,
                    image,
                    source_epoch,
                    press,
                    slop,
                    to_local,
                } => {
                    assert_eq!((input, pointer, source_epoch), (5, 3, 7));
                    assert_eq!(effect, DragEffect::Copy);
                    assert_eq!(text.as_deref(), Some("same press payload"));
                    assert!(files.is_empty());
                    assert!(image_required);
                    assert_eq!(press, Point { x: 1.0, y: 1.0 });
                    assert_eq!(slop, 3.0);
                    assert_eq!(to_local, desen_frame::IDENTITY);
                    captured = image;
                }
                ShellRequest::DragPrepare { id: 42, image_required, image, .. } => {
                    missing_seen = true;
                    assert!(image_required);
                    assert!(image.is_none(), "required absence never becomes hidden");
                }
                ShellRequest::DragPrepare { id: 43, image_required, image, .. } => {
                    hidden_seen = true;
                    assert!(!image_required);
                    assert!(image.is_none());
                }
                _ => {}
            }
        }
        let bitmap = captured.expect("the actual detached reservation image");
        assert!(missing_seen && hidden_seen, "both explicit visibility admissions survive");
        assert_eq!(bitmap.bitmap.pixels, [153, 0, 0, 153].repeat(4));
        assert_eq!(bitmap.hotspot, Point { x: 1.0, y: 1.0 });
        assert_eq!(host.pixels(), [0, 0, 255, 255].repeat(4), "reservation is not visible window content");
        assert_eq!(seen.borrow().len(), 1, "no synthetic Core message or replayed resource Frame");
    }
}
