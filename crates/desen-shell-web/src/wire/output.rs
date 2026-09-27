//! Core → shell outputs on the wire (WebAssembly → JavaScript).
//!
//! This is the core's reply as the page needs it: the Frame is already
//! rendered, so only its size and damaged pixel rectangles cross; a cursor
//! image crosses as straight-alpha pixels.

#![forbid(unsafe_code)]

use desen_frame::{
    Cursor, EditCommand, EditMenuKind, InputResult, LoadFailure, LoadResult, Point, Rect, Request,
    RuntimeDiagnostic, Schedule, Severity, TextInputPhase, TextInputSession, TextInputType,
};

use super::codec::{Reader, WireError, WireResult, Writer, impl_code};
use super::message::{read_point, read_range, write_point, write_range};

impl_code!(Severity, "severity", [Error, Warning, Info]);
impl_code!(LoadFailure, "load failure", [Hash, Archive, Header, Engine, Check]);
impl_code!(EditMenuKind, "edit menu kind", [Menu, Callout]);
impl_code!(EditCommand, "edit command", [Cut, Copy, Paste, SelectAll]);
impl_code!(TextInputPhase, "text input phase", [Open, Update, Close]);
impl_code!(TextInputType, "text input type", [Line, Multiline]);

/// A rectangle of whole device pixels inside the frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PixelRect {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
}

/// A rendered frame: the pixel buffer now holds it and `damage` lists the
/// rectangles the page must copy.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FrameReport {
    pub width: u32,
    pub height: u32,
    pub damage: Vec<PixelRect>,
}

/// Straight-alpha RGBA8 pixels, row-major.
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

/// A request as the page receives it: `desen_frame::Request` with the
/// cursor image rasterized.
#[derive(Debug, Clone, PartialEq)]
pub enum ShellRequest {
    StorageWrite { key: [u8; 32], value: Vec<u8> },
    StorageDelete { key: [u8; 32] },
    ClipboardWrite { text: String },
    ClipboardRead { id: u64 },
    OpenUrl { url: String },
    Cursor { kind: Cursor, image: Option<CursorBitmap> },
    EditMenu { kind: EditMenuKind, position: Point, anchor: Rect, commands: Vec<EditCommand> },
    EditMenuClose,
    TextInput(TextInputSession),
    Window { id: u64, title: Option<String>, fullscreen: Option<bool> },
    RequestCancel { id: u64 },
    FileOpen { id: u64, multiple: bool, accept: Vec<String> },
    FileSave { id: u64, name: String, content: Option<Vec<u8>>, url: Option<String> },
    HttpCancel { id: u64 },
    ImageFetch { id: u64, url: String },
}

impl ShellRequest {
    /// Converts a core request; `rasterize` renders a cursor image and may
    /// fail, in which case the cursor request carries no image.
    pub fn from_request(
        request: Request,
        rasterize: &mut dyn FnMut(&desen_frame::CursorImage) -> Option<CursorBitmap>,
    ) -> ShellRequest {
        match request {
            Request::StorageWrite { key, value } => ShellRequest::StorageWrite { key, value },
            Request::StorageDelete { key } => ShellRequest::StorageDelete { key },
            Request::ClipboardWrite { text } => ShellRequest::ClipboardWrite { text },
            Request::ClipboardRead { id } => ShellRequest::ClipboardRead { id },
            Request::OpenUrl { url } => ShellRequest::OpenUrl { url },
            Request::Cursor { kind, image } => {
                ShellRequest::Cursor { kind, image: image.and_then(|image| rasterize(&image)) }
            }
            Request::EditMenu { kind, position, anchor, commands } => {
                ShellRequest::EditMenu { kind, position, anchor, commands }
            }
            Request::EditMenuClose => ShellRequest::EditMenuClose,
            Request::TextInput(session) => ShellRequest::TextInput(session),
            Request::Window { id, title, fullscreen } => ShellRequest::Window { id, title, fullscreen },
            Request::RequestCancel { id } => ShellRequest::RequestCancel { id },
            Request::FileOpen { id, multiple, accept } => ShellRequest::FileOpen { id, multiple, accept },
            Request::FileSave { id, name, content, url } => ShellRequest::FileSave { id, name, content, url },
            Request::HttpCancel { id } => ShellRequest::HttpCancel { id },
            Request::ImageFetch { id, url } => ShellRequest::ImageFetch { id, url },
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct TickReport {
    pub frame: Option<FrameReport>,
    pub requests: Vec<ShellRequest>,
    pub inputs: Vec<InputResult>,
    pub schedule: Schedule,
    pub diagnostics: Vec<RuntimeDiagnostic>,
}

/// Everything one call into the module can answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    /// The message needs no answer.
    None,
    Load(LoadResult),
    Tick(TickReport),
    /// The shell could not decode the message; it never reached the core.
    Rejected(String),
}

const OUTPUT_NONE: u8 = 0;
const OUTPUT_LOAD: u8 = 1;
const OUTPUT_TICK: u8 = 2;
const OUTPUT_REJECTED: u8 = 3;

/// Encodes `output` into `buf`, reusing its allocation.
pub fn encode_output_into(output: &Output, buf: Vec<u8>) -> Vec<u8> {
    let mut w = Writer::reuse(buf);
    match output {
        Output::None => w.u8(OUTPUT_NONE),
        Output::Load(load) => {
            w.u8(OUTPUT_LOAD);
            w.raw(&load.hash);
            w.bool(load.ok);
            w.option(load.reason, Writer::code);
            w.list(&load.diagnostics, write_diagnostic);
        }
        Output::Tick(tick) => {
            w.u8(OUTPUT_TICK);
            w.option(tick.frame.as_ref(), write_frame_report);
            w.list(&tick.requests, write_request);
            w.list(&tick.inputs, |w, input| {
                w.varint(input.id);
                w.bool(input.consumed);
            });
            w.option(tick.schedule.due, Writer::f64);
            w.bool(tick.schedule.vsync);
            w.list(&tick.diagnostics, write_diagnostic);
        }
        Output::Rejected(reason) => {
            w.u8(OUTPUT_REJECTED);
            w.str(reason);
        }
    }
    w.finish()
}

pub fn encode_output(output: &Output) -> Vec<u8> {
    encode_output_into(output, Vec::new())
}

pub fn decode_output(bytes: &[u8]) -> WireResult<Output> {
    let mut r = Reader::new(bytes)?;
    let output = match r.u8()? {
        OUTPUT_NONE => Output::None,
        OUTPUT_LOAD => Output::Load(LoadResult {
            hash: r.raw32()?,
            ok: r.bool()?,
            reason: r.option(Reader::code)?,
            diagnostics: r.list(read_diagnostic)?,
        }),
        OUTPUT_TICK => Output::Tick(TickReport {
            frame: r.option(read_frame_report)?,
            requests: r.list(read_request)?,
            inputs: r.list(|r| Ok(InputResult { id: r.varint()?, consumed: r.bool()? }))?,
            schedule: Schedule { due: r.option(Reader::f64)?, vsync: r.bool()? },
            diagnostics: r.list(read_diagnostic)?,
        }),
        OUTPUT_REJECTED => Output::Rejected(r.string()?),
        tag => return Err(WireError::Tag { what: "output", tag }),
    };
    r.finish()?;
    Ok(output)
}

fn write_diagnostic(w: &mut Writer, d: &RuntimeDiagnostic) {
    w.str(&d.code);
    w.code(d.severity);
    w.str(&d.message);
    w.option(d.subject.as_deref(), Writer::str);
}

fn read_diagnostic(r: &mut Reader<'_>) -> WireResult<RuntimeDiagnostic> {
    Ok(RuntimeDiagnostic {
        code: r.string()?,
        severity: r.code()?,
        message: r.string()?,
        subject: r.option(Reader::string)?,
    })
}

fn write_frame_report(w: &mut Writer, f: &FrameReport) {
    w.u32(f.width);
    w.u32(f.height);
    w.list(&f.damage, |w, rect| {
        w.u32(rect.x);
        w.u32(rect.y);
        w.u32(rect.width);
        w.u32(rect.height);
    });
}

fn read_frame_report(r: &mut Reader<'_>) -> WireResult<FrameReport> {
    Ok(FrameReport {
        width: r.u32()?,
        height: r.u32()?,
        damage: r.list(|r| Ok(PixelRect { x: r.u32()?, y: r.u32()?, width: r.u32()?, height: r.u32()? }))?,
    })
}

fn write_rect(w: &mut Writer, rect: Rect) {
    w.f32(rect.x);
    w.f32(rect.y);
    w.f32(rect.width);
    w.f32(rect.height);
}

fn read_rect(r: &mut Reader<'_>) -> WireResult<Rect> {
    Ok(Rect { x: r.f32()?, y: r.f32()?, width: r.f32()?, height: r.f32()? })
}

const SESSION_SECURE: u8 = 1;
const SESSION_READONLY: u8 = 2;
const SESSION_EDITABLE: u8 = 4;
const SESSION_RESET: u8 = 8;

fn write_session(w: &mut Writer, s: &TextInputSession) {
    w.code(s.phase);
    write_rect(w, s.caret);
    w.str(&s.value);
    write_range(w, s.selection);
    w.option(s.preedit, write_range);
    w.code(s.input_type);
    w.str(&s.keyboard_type);
    w.option(s.autocomplete.as_deref(), Writer::str);
    let mut flags = 0;
    for (on, bit) in [
        (s.secure, SESSION_SECURE),
        (s.readonly, SESSION_READONLY),
        (s.editable, SESSION_EDITABLE),
        (s.reset, SESSION_RESET),
    ] {
        if on {
            flags |= bit;
        }
    }
    w.u8(flags);
}

fn read_session(r: &mut Reader<'_>) -> WireResult<TextInputSession> {
    let phase = r.code()?;
    let caret = read_rect(r)?;
    let value = r.string()?;
    let selection = read_range(r)?;
    let preedit = r.option(read_range)?;
    let input_type = r.code()?;
    let keyboard_type = r.string()?;
    let autocomplete = r.option(Reader::string)?;
    let flags = r.u8()?;
    if flags & !(SESSION_SECURE | SESSION_READONLY | SESSION_EDITABLE | SESSION_RESET) != 0 {
        return Err(WireError::Bits { what: "text input flags", bits: u64::from(flags) });
    }
    Ok(TextInputSession {
        phase,
        caret,
        value,
        selection,
        preedit,
        input_type,
        keyboard_type,
        autocomplete,
        secure: flags & SESSION_SECURE != 0,
        readonly: flags & SESSION_READONLY != 0,
        editable: flags & SESSION_EDITABLE != 0,
        reset: flags & SESSION_RESET != 0,
    })
}

fn write_request(w: &mut Writer, request: &ShellRequest) {
    match request {
        ShellRequest::StorageWrite { key, value } => {
            w.u8(0);
            w.raw(key);
            w.bytes(value);
        }
        ShellRequest::StorageDelete { key } => {
            w.u8(1);
            w.raw(key);
        }
        ShellRequest::ClipboardWrite { text } => {
            w.u8(2);
            w.str(text);
        }
        ShellRequest::ClipboardRead { id } => {
            w.u8(3);
            w.varint(*id);
        }
        ShellRequest::OpenUrl { url } => {
            w.u8(4);
            w.str(url);
        }
        ShellRequest::Cursor { kind, image } => {
            w.u8(5);
            w.code(*kind);
            w.option(image.as_ref(), |w, image| {
                w.u32(image.bitmap.width);
                w.u32(image.bitmap.height);
                write_point(w, image.hotspot);
                w.bytes(&image.bitmap.pixels);
            });
        }
        ShellRequest::EditMenu { kind, position, anchor, commands } => {
            w.u8(6);
            w.code(*kind);
            write_point(w, *position);
            write_rect(w, *anchor);
            w.list(commands, |w, c| w.code(*c));
        }
        ShellRequest::EditMenuClose => w.u8(7),
        ShellRequest::TextInput(session) => {
            w.u8(8);
            write_session(w, session);
        }
        ShellRequest::Window { id, title, fullscreen } => {
            w.u8(9);
            w.varint(*id);
            w.option(title.as_deref(), Writer::str);
            w.option(*fullscreen, Writer::bool);
        }
        ShellRequest::RequestCancel { id } => {
            w.u8(10);
            w.varint(*id);
        }
        ShellRequest::FileOpen { id, multiple, accept } => {
            w.u8(11);
            w.varint(*id);
            w.bool(*multiple);
            w.list(accept, |w, a| w.str(a));
        }
        ShellRequest::FileSave { id, name, content, url } => {
            w.u8(12);
            w.varint(*id);
            w.str(name);
            w.option(content.as_deref(), Writer::bytes);
            w.option(url.as_deref(), Writer::str);
        }
        ShellRequest::HttpCancel { id } => {
            w.u8(13);
            w.varint(*id);
        }
        ShellRequest::ImageFetch { id, url } => {
            w.u8(14);
            w.varint(*id);
            w.str(url);
        }
    }
}

fn read_cursor_bitmap(r: &mut Reader<'_>) -> WireResult<CursorBitmap> {
    let width = r.u32()?;
    let height = r.u32()?;
    let hotspot = read_point(r)?;
    let pixels = r.bytes()?;
    let expected = u64::from(width) * u64::from(height) * 4;
    if pixels.len() as u64 != expected {
        return Err(WireError::Length);
    }
    Ok(CursorBitmap { bitmap: Bitmap { width, height, pixels }, hotspot })
}

fn read_request(r: &mut Reader<'_>) -> WireResult<ShellRequest> {
    Ok(match r.u8()? {
        0 => ShellRequest::StorageWrite { key: r.raw32()?, value: r.bytes()? },
        1 => ShellRequest::StorageDelete { key: r.raw32()? },
        2 => ShellRequest::ClipboardWrite { text: r.string()? },
        3 => ShellRequest::ClipboardRead { id: r.varint()? },
        4 => ShellRequest::OpenUrl { url: r.string()? },
        5 => ShellRequest::Cursor { kind: r.code::<Cursor>()?, image: r.option(read_cursor_bitmap)? },
        6 => ShellRequest::EditMenu {
            kind: r.code()?,
            position: read_point(r)?,
            anchor: read_rect(r)?,
            commands: r.list(Reader::code)?,
        },
        7 => ShellRequest::EditMenuClose,
        8 => ShellRequest::TextInput(read_session(r)?),
        9 => ShellRequest::Window {
            id: r.varint()?,
            title: r.option(Reader::string)?,
            fullscreen: r.option(Reader::bool)?,
        },
        10 => ShellRequest::RequestCancel { id: r.varint()? },
        11 => {
            ShellRequest::FileOpen { id: r.varint()?, multiple: r.bool()?, accept: r.list(Reader::string)? }
        }
        12 => ShellRequest::FileSave {
            id: r.varint()?,
            name: r.string()?,
            content: r.option(Reader::bytes)?,
            url: r.option(Reader::string)?,
        },
        13 => ShellRequest::HttpCancel { id: r.varint()? },
        14 => ShellRequest::ImageFetch { id: r.varint()?, url: r.string()? },
        tag => return Err(WireError::Tag { what: "request", tag }),
    })
}
