//! Core → shell outputs on the wire (WebAssembly → JavaScript).
//!
//! This is the core's reply as the page needs it: the Frame is already
//! rendered, so only its size and damaged pixel rectangles cross; a cursor
//! image crosses as straight-alpha pixels. The types are the host's
//! (`desen_shell::host`); this module only encodes them.

#![forbid(unsafe_code)]

use desen_frame::{
    Announcement, BodyPart, CredentialHeader, CredentialValue, Cursor, CustomAction, DragEffect, DragFile,
    EditCommand, EditMenuKind, HttpBody, HttpMethod, HttpRequest, HttpStream, InputResult, Live, LoadFailure,
    LoadResult, MediaKind, MediaOpen, MediaSettings, MediaSource, NavigationOperation, PartContent,
    Politeness, Rect, RuntimeDiagnostic, Schedule, SemanticsDiff, SemanticsNode, Severity, StoreFile,
    StoreOperation, TextInputPhase, TextInputSession, TextInputType,
};
pub use desen_shell::host::{Bitmap, CursorBitmap, DragBitmap, FrameReport, ShellRequest, TickReport};
pub use desen_shell::pixels::PixelRect;

use super::codec::{Reader, WireError, WireResult, Writer, impl_code};
use super::message::{
    read_file, read_header, read_point, read_range, write_file, write_header, write_point, write_range,
};

impl_code!(Severity, "severity", [Error, Warning, Info]);
impl_code!(Politeness, "semantics politeness", [Off, Polite, Assertive]);
impl_code!(LoadFailure, "load failure", [Hash, Archive, Header, Engine, Check]);
impl_code!(EditMenuKind, "edit menu kind", [Menu, Callout]);
impl_code!(EditCommand, "edit command", [Cut, Copy, Paste, SelectAll]);
impl_code!(TextInputPhase, "text input phase", [Open, Update, Close]);
impl_code!(TextInputType, "text input type", [Line, Multiline]);
impl_code!(HttpMethod, "http method", [Get, Post, Put, Patch, Delete]);
impl_code!(DragEffect, "drag effect", [Move, Copy, Link]);
impl_code!(desen_frame::DragPreparationMode, "drag preparation mode", [Press, Data, Query]);
impl_code!(MediaKind, "media kind", [Video, Audio]);
impl_code!(HttpStream, "http stream", [Sse, Ndjson, WebSocket]);
impl_code!(StoreOperation, "store operation", [Create, Open, Read, Write, History, Export]);
impl_code!(NavigationOperation, "navigation operation", [Push, Replace, Back]);

/// Everything one call into the module can answer.
#[derive(Debug, Clone, PartialEq)]
pub enum Output {
    /// The message needs no answer.
    None,
    Load(LoadResult),
    Tick(TickReport),
    /// Renderer-only repaint; no Core schedule or request stream.
    Media {
        frame: Option<FrameReport>,
    },
    /// The shell could not decode the message; it never reached the core.
    Rejected(String),
}

const OUTPUT_NONE: u8 = 0;
const OUTPUT_LOAD: u8 = 1;
const OUTPUT_TICK: u8 = 2;
const OUTPUT_REJECTED: u8 = 3;
const OUTPUT_MEDIA: u8 = 4;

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
                w.bool(input.text_input);
                w.bool(input.native_drag_ready);
            });
            w.option(tick.schedule.due, Writer::f64);
            w.bool(tick.schedule.vsync);
            w.list(&tick.diagnostics, write_diagnostic);
            w.option(tick.semantics.as_ref(), write_semantics);
        }
        Output::Media { frame } => {
            w.u8(OUTPUT_MEDIA);
            w.option(frame.as_ref(), write_frame_report);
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
            inputs: r.list(|r| {
                Ok(InputResult {
                    id: r.varint()?,
                    consumed: r.bool()?,
                    text_input: r.bool()?,
                    native_drag_ready: r.bool()?,
                })
            })?,
            schedule: Schedule { due: r.option(Reader::f64)?, vsync: r.bool()? },
            diagnostics: r.list(read_diagnostic)?,
            semantics: r.option(read_semantics)?,
        }),
        OUTPUT_MEDIA => Output::Media { frame: r.option(read_frame_report)? },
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
    w.option(s.target.as_deref(), Writer::str);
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
    let target = r.option(Reader::string)?;
    Ok(TextInputSession {
        target,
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
        ShellRequest::MediaOpen(request) => {
            w.u8(21);
            w.varint(request.id);
            w.code(request.kind);
            write_media_source(w, &request.source);
            write_media_settings(w, request.settings);
        }
        ShellRequest::MediaUpdate { id, settings } => {
            w.u8(22);
            w.varint(*id);
            write_media_settings(w, *settings);
        }
        ShellRequest::MediaClose { id } => {
            w.u8(23);
            w.varint(*id);
        }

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
        ShellRequest::EditMenu { kind, position, anchor, commands, token } => {
            w.u8(6);
            w.code(*kind);
            write_point(w, *position);
            write_rect(w, *anchor);
            w.list(commands, |w, c| w.code(*c));
            w.varint(*token);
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
        ShellRequest::Http(http) => {
            w.u8(15);
            write_http(w, http);
        }
        ShellRequest::DirectoryOpen { id } => {
            w.u8(16);
            w.varint(*id);
        }
        ShellRequest::Store { id, operation, store, prefix, revision, label, files } => {
            w.u8(17);
            w.varint(*id);
            w.code(*operation);
            for value in [store, prefix, revision, label] {
                w.option(value.as_deref(), Writer::str);
            }
            w.list(files, |w, file| {
                w.str(&file.path);
                w.bytes(&file.bytes);
            });
        }
        ShellRequest::CredentialStore { slot, value, persist } => {
            w.u8(19);
            w.str(slot);
            w.str(value.expose());
            w.bool(*persist);
        }
        ShellRequest::CredentialClear { slots } => {
            w.u8(20);
            w.list(slots, |w, slot| w.str(slot));
        }
        ShellRequest::DragOffer { id, input, pointer, effect, text, files, image_required, image } => {
            w.u8(24);
            w.varint(*id);
            w.varint(*input);
            w.varint(*pointer);
            w.code(*effect);
            w.option(text.as_deref(), Writer::str);
            w.list(files, |w, file| {
                w.str(&file.name);
                w.str(&file.mime_type);
                w.varint(file.size);
                match &file.source {
                    PartContent::Bytes(bytes) => {
                        w.u8(PART_BYTES);
                        w.bytes(bytes);
                    }
                    PartContent::File(file) => {
                        w.u8(PART_FILE);
                        write_file(w, file);
                    }
                }
            });
            w.bool(*image_required);
            w.option(image.as_ref(), |w, image| {
                w.u32(image.bitmap.width);
                w.u32(image.bitmap.height);
                write_point(w, image.hotspot);
                w.bytes(&image.bitmap.pixels);
            });
        }
        ShellRequest::DragPrepare {
            mode,
            id,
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
            w.u8(25);
            w.varint(*id);
            w.varint(*input);
            w.varint(*pointer);
            w.code(*effect);
            w.option(text.as_deref(), Writer::str);
            w.list(files, |w, file| {
                w.str(&file.name);
                w.str(&file.mime_type);
                w.varint(file.size);
                match &file.source {
                    PartContent::Bytes(bytes) => {
                        w.u8(PART_BYTES);
                        w.bytes(bytes);
                    }
                    PartContent::File(file) => {
                        w.u8(PART_FILE);
                        write_file(w, file);
                    }
                }
            });
            w.bool(*image_required);
            w.option(image.as_ref(), |w, image| {
                w.u32(image.bitmap.width);
                w.u32(image.bitmap.height);
                write_point(w, image.hotspot);
                w.bytes(&image.bitmap.pixels);
            });
            w.varint(*source_epoch);
            write_point(w, *press);
            w.f32(*slop);
            for value in to_local {
                w.f32(*value);
            }
            w.code(*mode);
        }
        ShellRequest::DragAdmission { id, started } => {
            w.u8(26);
            w.varint(*id);
            w.bool(*started);
        }
        ShellRequest::Navigation { operation, url, input } => {
            w.u8(18);
            w.code(*operation);
            w.option(url.as_deref(), Writer::str);
            w.option(*input, Writer::varint);
        }
    }
}

const BODY_BYTES: u8 = 0;
const BODY_MULTIPART: u8 = 1;
const PART_BYTES: u8 = 0;
const PART_FILE: u8 = 1;

fn write_http(w: &mut Writer, http: &HttpRequest) {
    w.varint(http.id);
    w.code(http.method);
    w.str(&http.url);
    w.list(&http.headers, write_header);
    w.option(http.body.as_ref(), |w, body| match body {
        HttpBody::Bytes(bytes) => {
            w.u8(BODY_BYTES);
            w.bytes(bytes);
        }
        HttpBody::Multipart(parts) => {
            w.u8(BODY_MULTIPART);
            w.list(parts, write_part);
        }
    });
    w.list(&http.credentials, |w, c| {
        w.str(&c.slot);
        w.str(&c.header);
        w.str(&c.format);
    });
    w.bool(http.cookies);
    w.option(http.stream, Writer::code);
    w.u32(http.timeout);
}

fn read_http(r: &mut Reader<'_>) -> WireResult<HttpRequest> {
    Ok(HttpRequest {
        id: r.varint()?,
        method: r.code()?,
        url: r.string()?,
        headers: r.list(read_header)?,
        body: r.option(|r| match r.u8()? {
            BODY_BYTES => Ok(HttpBody::Bytes(r.bytes()?)),
            BODY_MULTIPART => Ok(HttpBody::Multipart(r.list(read_part)?)),
            tag => Err(WireError::Tag { what: "http body", tag }),
        })?,
        credentials: r
            .list(|r| Ok(CredentialHeader { slot: r.string()?, header: r.string()?, format: r.string()? }))?,
        cookies: r.bool()?,
        stream: r.option(Reader::code)?,
        timeout: r.u32()?,
    })
}

fn write_part(w: &mut Writer, part: &BodyPart) {
    w.str(&part.name);
    w.option(part.filename.as_deref(), Writer::str);
    w.str(&part.mime_type);
    match &part.content {
        PartContent::Bytes(bytes) => {
            w.u8(PART_BYTES);
            w.bytes(bytes);
        }
        PartContent::File(file) => {
            w.u8(PART_FILE);
            write_file(w, file);
        }
    }
}

fn read_part(r: &mut Reader<'_>) -> WireResult<BodyPart> {
    Ok(BodyPart {
        name: r.string()?,
        filename: r.option(Reader::string)?,
        mime_type: r.string()?,
        content: match r.u8()? {
            PART_BYTES => PartContent::Bytes(r.bytes()?),
            PART_FILE => PartContent::File(read_file(r)?),
            tag => return Err(WireError::Tag { what: "body part", tag }),
        },
    })
}

fn read_cursor_bitmap(r: &mut Reader<'_>) -> WireResult<CursorBitmap> {
    let width = r.u32()?;
    let height = r.u32()?;
    let hotspot = read_point(r)?;
    let pixels = r.bytes()?;
    let expected = u64::from(width)
        .checked_mul(u64::from(height))
        .and_then(|pixels| pixels.checked_mul(4))
        .ok_or(WireError::Length)?;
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
            token: r.varint()?,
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
        15 => ShellRequest::Http(read_http(r)?),
        16 => ShellRequest::DirectoryOpen { id: r.varint()? },
        17 => ShellRequest::Store {
            id: r.varint()?,
            operation: r.code()?,
            store: r.option(Reader::string)?,
            prefix: r.option(Reader::string)?,
            revision: r.option(Reader::string)?,
            label: r.option(Reader::string)?,
            files: r.list(|r| Ok(StoreFile { path: r.string()?, bytes: r.bytes()? }))?,
        },
        18 => ShellRequest::Navigation {
            operation: r.code()?,
            url: r.option(Reader::string)?,
            input: r.option(Reader::varint)?,
        },
        19 => ShellRequest::CredentialStore {
            slot: r.string()?,
            value: CredentialValue::new(&r.string()?),
            persist: r.bool()?,
        },
        20 => ShellRequest::CredentialClear { slots: r.list(Reader::string)? },
        21 => ShellRequest::MediaOpen(Box::new(MediaOpen {
            id: r.varint()?,
            kind: r.code()?,
            source: read_media_source(r)?,
            settings: read_media_settings(r)?,
        })),
        22 => ShellRequest::MediaUpdate { id: r.varint()?, settings: read_media_settings(r)? },
        23 => ShellRequest::MediaClose { id: r.varint()? },
        24 => ShellRequest::DragOffer {
            id: r.varint()?,
            input: r.varint()?,
            pointer: r.varint()?,
            effect: r.code()?,
            text: r.option(Reader::string)?,
            files: r.list(|r| {
                Ok(DragFile {
                    name: r.string()?,
                    mime_type: r.string()?,
                    size: r.varint()?,
                    source: match r.u8()? {
                        PART_BYTES => PartContent::Bytes(r.bytes()?),
                        PART_FILE => PartContent::File(read_file(r)?),
                        tag => return Err(WireError::Tag { what: "drag file", tag }),
                    },
                })
            })?,
            image_required: r.bool()?,
            image: r.option(|r| {
                let image = read_cursor_bitmap(r)?;
                Ok(DragBitmap { bitmap: image.bitmap, hotspot: image.hotspot })
            })?,
        },
        25 => ShellRequest::DragPrepare {
            id: r.varint()?,
            input: r.varint()?,
            pointer: r.varint()?,
            effect: r.code()?,
            text: r.option(Reader::string)?,
            files: r.list(|r| {
                Ok(DragFile {
                    name: r.string()?,
                    mime_type: r.string()?,
                    size: r.varint()?,
                    source: match r.u8()? {
                        PART_BYTES => PartContent::Bytes(r.bytes()?),
                        PART_FILE => PartContent::File(read_file(r)?),
                        tag => return Err(WireError::Tag { what: "drag file", tag }),
                    },
                })
            })?,
            image_required: r.bool()?,
            image: r.option(|r| {
                let image = read_cursor_bitmap(r)?;
                Ok(DragBitmap { bitmap: image.bitmap, hotspot: image.hotspot })
            })?,
            source_epoch: r.varint()?,
            press: read_point(r)?,
            slop: r.f32()?,
            to_local: [
                r.f32()?,
                r.f32()?,
                r.f32()?,
                r.f32()?,
                r.f32()?,
                r.f32()?,
                r.f32()?,
                r.f32()?,
                r.f32()?,
            ],
            mode: r.code()?,
        },
        26 => ShellRequest::DragAdmission { id: r.varint()?, started: r.bool()? },
        tag => return Err(WireError::Tag { what: "request", tag }),
    })
}

fn write_media_settings(w: &mut Writer, settings: MediaSettings) {
    w.bool(settings.playing);
    w.option(settings.time, Writer::f64);
    w.bool(settings.looping);
    w.bool(settings.muted);
    w.f64(settings.volume);
    w.f64(settings.rate);
}
fn read_media_settings(r: &mut Reader<'_>) -> WireResult<MediaSettings> {
    Ok(MediaSettings {
        playing: r.bool()?,
        time: r.option(Reader::f64)?,
        looping: r.bool()?,
        muted: r.bool()?,
        volume: r.f64()?,
        rate: r.f64()?,
    })
}
fn write_media_source(w: &mut Writer, source: &MediaSource) {
    match source {
        MediaSource::File(file) => {
            w.u8(0);
            write_file(w, file);
        }
        MediaSource::Url(url) => {
            w.u8(1);
            w.str(url);
        }
        MediaSource::Content { name, mime_type, bytes } => {
            w.u8(2);
            w.str(name);
            w.str(mime_type);
            w.bytes(bytes);
        }
    }
}
fn read_media_source(r: &mut Reader<'_>) -> WireResult<MediaSource> {
    Ok(match r.u8()? {
        0 => MediaSource::File(read_file(r)?),
        1 => MediaSource::Url(r.string()?),
        2 => MediaSource::Content { name: r.string()?, mime_type: r.string()?, bytes: r.bytes()? },
        tag => return Err(WireError::Tag { what: "media source", tag }),
    })
}

fn write_semantics(w: &mut Writer, diff: &SemanticsDiff) {
    w.list(&diff.add, write_semantics_node);
    w.list(&diff.update, write_semantics_node);
    w.list(&diff.remove, |w, id| w.str(id));
    w.option(diff.focus.as_deref(), Writer::str);
    w.list(&diff.announcements, |w, notice| {
        w.str(&notice.text);
        w.code(notice.politeness);
    });
}

fn read_semantics(r: &mut Reader<'_>) -> WireResult<SemanticsDiff> {
    Ok(SemanticsDiff {
        add: r.list(read_semantics_node)?,
        update: r.list(read_semantics_node)?,
        remove: r.list(Reader::string)?,
        focus: r.option(Reader::string)?,
        announcements: r.list(|r| Ok(Announcement { text: r.string()?, politeness: r.code()? }))?,
    })
}

fn write_semantics_node(w: &mut Writer, node: &SemanticsNode) {
    w.str(&node.id);
    w.option(node.parent.as_deref(), Writer::str);
    w.u32(node.index);
    w.str(&node.role);
    w.str(&node.name);
    w.str(&node.description);
    // Defense at the custody boundary: a protected input has no semantic value.
    w.option(node.value.as_deref().filter(|_| !node.protected), Writer::str);
    w.list(&node.states, |w, (key, value)| {
        w.str(key);
        w.str(value);
    });
    w.list(&node.relations, |w, (key, ids)| {
        w.str(key);
        w.list(ids, |w, id| w.str(id));
    });
    w.list(&node.actions, |w, action| w.str(action));
    write_rect(w, node.bounds);
    w.option(node.live, |w, live| {
        w.code(live.politeness);
        w.bool(live.atomic);
        w.bool(live.busy);
    });
    w.bool(node.protected);
    w.list(&node.custom_actions, |w, action| {
        w.str(&action.name);
        w.str(&action.label);
    });
    w.bool(node.name_from_relation);
    w.bool(node.description_from_relation);
}

fn read_semantics_node(r: &mut Reader<'_>) -> WireResult<SemanticsNode> {
    let id = r.string()?;
    let parent = r.option(Reader::string)?;
    let index = r.u32()?;
    let role = r.string()?;
    let name = r.string()?;
    let description = r.string()?;
    let value = r.option(Reader::string)?;
    let states = r.list(|r| Ok((r.string()?, r.string()?)))?;
    let relations = r.list(|r| Ok((r.string()?, r.list(Reader::string)?)))?;
    let actions = r.list(Reader::string)?;
    let bounds = read_rect(r)?;
    let live = r.option(|r| Ok(Live { politeness: r.code()?, atomic: r.bool()?, busy: r.bool()? }))?;
    let protected = r.bool()?;
    let custom_actions = r.list(|r| Ok(CustomAction { name: r.string()?, label: r.string()? }))?;
    let name_from_relation = r.bool()?;
    let description_from_relation = r.bool()?;
    Ok(SemanticsNode {
        id,
        parent,
        index,
        role,
        name,
        description,
        value: value.filter(|_| !protected),
        states,
        relations,
        actions,
        bounds,
        live,
        protected,
        custom_actions,
        name_from_relation,
        description_from_relation,
    })
}
