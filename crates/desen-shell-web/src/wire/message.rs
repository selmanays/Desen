//! Shell → core messages on the wire (JavaScript → WebAssembly).

#![forbid(unsafe_code)]

use desen_frame::{
    AssistAction, AssistInput, ClipboardCommand, ClipboardFormat, ClipboardInput, ColorScheme, Contrast,
    Cursor, DataErrorKind, DataPart, DataReply, DeleteDirection, DeleteUnit, Direction, DropInput, DropPhase,
    EnvironmentUpdate, EnvironmentValues, File, GestureInput, GestureKind, GesturePhase, Header, Input,
    InputKind, Insets, KeyInput, KeyPhase, KeyRepeat, Launch, Load, Message, MessageBody, Modality,
    Modifiers, NetworkFailure, Os, PastedContent, Permission, Permissions, Point, PointerButton,
    PointerInput, PointerKind, PointerPhase, PointerType, ReplyValue, Response, ResponsePart, ShellKind,
    SwipeDirection, SwipeInput, TextEvent, TextRange, Viewport, WheelInput, WheelSource, WheelUnit,
};

use super::codec::{Code, MAX_NESTING, Reader, WireError, WireResult, Writer, impl_code};

impl_code!(PointerPhase, "pointer phase", [Down, Move, Up, Cancel, Leave]);
impl_code!(PointerType, "pointer type", [Mouse, Pen, Touch]);
impl_code!(PointerButton, "pointer button", [Primary, Secondary, Middle, Back, Forward]);
impl_code!(WheelUnit, "wheel unit", [Px, Line, Page]);
impl_code!(WheelSource, "wheel source", [Mouse, Trackpad]);
impl_code!(GesturePhase, "gesture phase", [Begin, Change, End, Cancel]);
impl_code!(GestureKind, "gesture kind", [Pinch, Rotate]);
impl_code!(SwipeDirection, "swipe direction", [Up, Down, Left, Right]);
impl_code!(KeyPhase, "key phase", [Down, Up]);
impl_code!(ClipboardCommand, "clipboard command", [Copy, Cut, Paste]);
impl_code!(DropPhase, "drop phase", [Enter, Over, Leave, Drop]);
impl_code!(
    Cursor,
    "cursor",
    [
        Auto,
        Default,
        Pointer,
        IBeam,
        VerticalIBeam,
        Crosshair,
        Move,
        Grab,
        Grabbing,
        NotAllowed,
        Wait,
        Progress,
        Help,
        ContextMenu,
        Copy,
        Alias,
        ZoomIn,
        ZoomOut,
        ResizeHorizontal,
        ResizeVertical,
        ResizeDiagonalDown,
        ResizeDiagonalUp,
        ResizeColumn,
        ResizeRow,
        Rotate,
        Hidden,
        Custom,
    ]
);
impl_code!(PointerKind, "pointer kind", [Coarse, Fine, NoPointer]);
impl_code!(Modality, "modality", [Pointer, Touch, Keyboard]);
impl_code!(Os, "os", [Macos, Windows, Linux, Ios, Android, Other]);
impl_code!(ShellKind, "shell", [Web, Native]);
impl_code!(ColorScheme, "color scheme", [Light, Dark]);
impl_code!(Direction, "direction", [Ltr, Rtl]);
impl_code!(Contrast, "contrast", [Standard, More]);
impl_code!(Permission, "permission", [Granted, Denied, Prompt, Unsupported]);
impl_code!(ClipboardFormat, "clipboard format", [PlainText, Files, Payload]);
impl_code!(NetworkFailure, "network failure", [Network, Timeout]);
impl_code!(DataErrorKind, "data error kind", [Denied, Unsupported, Network, Conflict]);
impl_code!(DeleteDirection, "delete direction", [Backward, Forward]);
impl_code!(DeleteUnit, "delete unit", [Grapheme, Word, Line]);

const BODY_LOAD: u8 = 0;
const BODY_LAUNCH: u8 = 1;
const BODY_INPUT: u8 = 2;
const BODY_ENVIRONMENT: u8 = 3;
const BODY_RESPONSE: u8 = 4;
const BODY_DATA: u8 = 5;
const BODY_TICK: u8 = 6;

const INPUT_POINTER: u8 = 0;
const INPUT_WHEEL: u8 = 1;
const INPUT_GESTURE: u8 = 2;
const INPUT_KEY: u8 = 3;
const INPUT_TEXT: u8 = 4;
const INPUT_CLIPBOARD: u8 = 5;
const INPUT_SELECT_ALL: u8 = 6;
// Legacy tag7 carried no physical modifier/advertisement snapshot.
// It is rejected rather than fabricating input facts from window state.
const INPUT_DROP: u8 = 13;
const INPUT_ASSIST: u8 = 8;
const INPUT_ASSIST_CURSOR: u8 = 14;
const INPUT_BACK: u8 = 9;
const INPUT_DEEP_LINK: u8 = 10;
const INPUT_HISTORY_BACK: u8 = 11;
const INPUT_SWIPE: u8 = 12;

const MOD_SHIFT: u8 = 1;
const MOD_ALT: u8 = 2;
const MOD_CTRL: u8 = 4;
const MOD_CMD: u8 = 8;

/// Encodes one message, version byte first.
pub fn encode_message(message: &Message) -> Vec<u8> {
    let mut w = Writer::new();
    w.f64(message.t);
    match &message.body {
        MessageBody::Load(load) => {
            w.u8(BODY_LOAD);
            w.bytes(&load.archive);
            w.option(load.hash.as_ref(), |w, h| w.raw(h));
            w.option(load.bindings.as_deref(), |w, b| w.bytes(b));
        }
        MessageBody::Launch(launch) => {
            w.u8(BODY_LAUNCH);
            write_launch(&mut w, launch);
        }
        MessageBody::Input(input) => {
            w.u8(BODY_INPUT);
            w.varint(input.id);
            write_input(&mut w, &input.kind);
        }
        MessageBody::Environment(update) => {
            w.u8(BODY_ENVIRONMENT);
            write_environment_update(&mut w, update);
        }
        MessageBody::Response(response) => {
            w.u8(BODY_RESPONSE);
            w.varint(response.request);
            write_response_part(&mut w, &response.part);
        }
        MessageBody::Data(data) => {
            w.u8(BODY_DATA);
            w.varint(data.request);
            write_data_part(&mut w, &data.part);
        }
        MessageBody::Tick => w.u8(BODY_TICK),
    }
    w.finish()
}

/// Decodes one message; every byte must belong to it.
pub fn decode_message(bytes: &[u8]) -> WireResult<Message> {
    let mut r = Reader::new(bytes)?;
    let t = r.f64()?;
    let body = match r.u8()? {
        BODY_LOAD => MessageBody::Load(Load {
            archive: r.bytes()?,
            hash: r.option(Reader::raw32)?,
            bindings: r.option(Reader::bytes)?,
        }),
        BODY_LAUNCH => MessageBody::Launch(read_launch(&mut r)?),
        BODY_INPUT => {
            let id = r.varint()?;
            MessageBody::Input(Input { id, kind: read_input(&mut r)? })
        }
        BODY_ENVIRONMENT => MessageBody::Environment(read_environment_update(&mut r)?),
        BODY_RESPONSE => {
            let request = r.varint()?;
            MessageBody::Response(Response { request, part: read_response_part(&mut r)? })
        }
        BODY_DATA => {
            let request = r.varint()?;
            MessageBody::Data(DataReply { request, part: read_data_part(&mut r)? })
        }
        BODY_TICK => MessageBody::Tick,
        tag => return Err(WireError::Tag { what: "message", tag }),
    };
    r.finish()?;
    Ok(Message { t, body })
}

pub(crate) fn write_point(w: &mut Writer, p: Point) {
    w.f32(p.x);
    w.f32(p.y);
}

pub(crate) fn read_point(r: &mut Reader<'_>) -> WireResult<Point> {
    Ok(Point { x: r.f32()?, y: r.f32()? })
}

fn write_modifiers(w: &mut Writer, m: Modifiers) {
    let mut bits = 0;
    if m.shift {
        bits |= MOD_SHIFT;
    }
    if m.alt {
        bits |= MOD_ALT;
    }
    if m.ctrl {
        bits |= MOD_CTRL;
    }
    if m.cmd {
        bits |= MOD_CMD;
    }
    w.u8(bits);
}

fn read_modifiers(r: &mut Reader<'_>) -> WireResult<Modifiers> {
    let bits = r.u8()?;
    if bits & !(MOD_SHIFT | MOD_ALT | MOD_CTRL | MOD_CMD) != 0 {
        return Err(WireError::Bits { what: "modifiers", bits: u64::from(bits) });
    }
    Ok(Modifiers {
        shift: bits & MOD_SHIFT != 0,
        alt: bits & MOD_ALT != 0,
        ctrl: bits & MOD_CTRL != 0,
        cmd: bits & MOD_CMD != 0,
    })
}

/// Pressed buttons are a set: bit `code` per button. Decoding yields them
/// in declaration order.
fn write_buttons(w: &mut Writer, buttons: &[PointerButton]) {
    let mut bits = 0u8;
    for button in buttons {
        bits |= 1 << button.code();
    }
    w.u8(bits);
}

fn read_buttons(r: &mut Reader<'_>) -> WireResult<Vec<PointerButton>> {
    let bits = r.u8()?;
    let mut buttons = Vec::new();
    for code in 0..8u8 {
        if bits & (1 << code) != 0 {
            let button = PointerButton::from_code(code)
                .ok_or(WireError::Bits { what: "pointer buttons", bits: u64::from(bits) })?;
            buttons.push(button);
        }
    }
    Ok(buttons)
}

pub(crate) fn write_file(w: &mut Writer, file: &File) {
    w.varint(file.reference);
    w.str(&file.name);
    w.str(&file.mime_type);
    w.varint(file.size);
    w.option(file.bytes.as_deref(), |w, b| w.bytes(b));
}

pub(crate) fn read_file(r: &mut Reader<'_>) -> WireResult<File> {
    Ok(File {
        reference: r.varint()?,
        name: r.string()?,
        mime_type: r.string()?,
        size: r.varint()?,
        bytes: r.option(Reader::bytes)?,
    })
}

pub(crate) fn write_header(w: &mut Writer, header: &Header) {
    w.str(&header.name);
    w.str(&header.value);
}

pub(crate) fn read_header(r: &mut Reader<'_>) -> WireResult<Header> {
    Ok(Header { name: r.string()?, value: r.string()? })
}

pub(crate) fn write_range(w: &mut Writer, range: TextRange) {
    w.u32(range.start);
    w.u32(range.end);
}

pub(crate) fn read_range(r: &mut Reader<'_>) -> WireResult<TextRange> {
    Ok(TextRange { start: r.u32()?, end: r.u32()? })
}

fn write_launch(w: &mut Writer, launch: &Launch) {
    w.varint(launch.seed);
    write_environment(w, &launch.environment);
    w.list(&launch.storage, |w, (key, value)| {
        w.raw(key);
        w.bytes(value);
    });
    w.option(launch.deep_link.as_deref(), |w, s| w.str(s));
    w.list(&launch.cursors, |w, c| w.code(*c));
}

fn read_launch(r: &mut Reader<'_>) -> WireResult<Launch> {
    Ok(Launch {
        seed: r.varint()?,
        environment: read_environment(r)?,
        storage: r.list(|r| Ok((r.raw32()?, r.bytes()?)))?,
        deep_link: r.option(Reader::string)?,
        cursors: r.list(Reader::code)?,
    })
}

fn write_viewport(w: &mut Writer, v: &Viewport) {
    w.f64(v.width);
    w.f64(v.height);
    w.f64(v.safe_area.top);
    w.f64(v.safe_area.right);
    w.f64(v.safe_area.bottom);
    w.f64(v.safe_area.left);
}

fn read_viewport(r: &mut Reader<'_>) -> WireResult<Viewport> {
    Ok(Viewport {
        width: r.f64()?,
        height: r.f64()?,
        safe_area: Insets { top: r.f64()?, right: r.f64()?, bottom: r.f64()?, left: r.f64()? },
    })
}

fn write_key_repeat(w: &mut Writer, k: &KeyRepeat) {
    w.f64(k.delay);
    w.f64(k.interval);
}

fn read_key_repeat(r: &mut Reader<'_>) -> WireResult<KeyRepeat> {
    Ok(KeyRepeat { delay: r.f64()?, interval: r.f64()? })
}

fn write_permissions(w: &mut Writer, p: &Permissions) {
    w.code(p.camera);
    w.code(p.microphone);
    w.code(p.notifications);
}

fn read_permissions(r: &mut Reader<'_>) -> WireResult<Permissions> {
    Ok(Permissions { camera: r.code()?, microphone: r.code()?, notifications: r.code()? })
}

fn write_formats(w: &mut Writer, formats: &[ClipboardFormat]) {
    w.list(formats, |w, f| w.code(*f));
}

fn read_formats(r: &mut Reader<'_>) -> WireResult<Vec<ClipboardFormat>> {
    r.list(Reader::code)
}

fn write_environment(w: &mut Writer, e: &EnvironmentValues) {
    write_viewport(w, &e.viewport);
    w.f64(e.density);
    w.code(e.pointer);
    w.bool(e.touch);
    w.bool(e.hover);
    w.bool(e.keyboard);
    w.code(e.modality);
    w.code(e.os);
    w.code(e.shell);
    w.code(e.color_scheme);
    w.str(&e.locale);
    w.code(e.direction);
    w.str(&e.time_zone);
    w.bool(e.reduced_motion);
    w.bool(e.reduced_transparency);
    w.code(e.contrast);
    w.f64(e.text_scale);
    w.bool(e.window_focused);
    w.bool(e.fullscreen);
    w.option(e.multi_click, Writer::f64);
    w.option(e.key_repeat.as_ref(), write_key_repeat);
    w.option(e.caret_blink, Writer::f64);
    w.option(e.scroll_line, Writer::f64);
    w.bool(e.suspended);
    w.option(e.clipboard_formats.as_deref(), write_formats);
    write_permissions(w, &e.permissions);
}

fn read_environment(r: &mut Reader<'_>) -> WireResult<EnvironmentValues> {
    Ok(EnvironmentValues {
        viewport: read_viewport(r)?,
        density: r.f64()?,
        pointer: r.code()?,
        touch: r.bool()?,
        hover: r.bool()?,
        keyboard: r.bool()?,
        modality: r.code()?,
        os: r.code()?,
        shell: r.code()?,
        color_scheme: r.code()?,
        locale: r.string()?,
        direction: r.code()?,
        time_zone: r.string()?,
        reduced_motion: r.bool()?,
        reduced_transparency: r.bool()?,
        contrast: r.code()?,
        text_scale: r.f64()?,
        window_focused: r.bool()?,
        fullscreen: r.bool()?,
        multi_click: r.option(Reader::f64)?,
        key_repeat: r.option(read_key_repeat)?,
        caret_blink: r.option(Reader::f64)?,
        scroll_line: r.option(Reader::f64)?,
        suspended: r.bool()?,
        clipboard_formats: r.option(read_formats)?,
        permissions: read_permissions(r)?,
    })
}

/// The fields of an environment update, in `EnvironmentValues` order; bit
/// `i` of the presence mask marks field `i`.
const ENV_FIELDS: u32 = 26;

fn write_environment_update(w: &mut Writer, u: &EnvironmentUpdate) {
    let present = [
        u.viewport.is_some(),
        u.density.is_some(),
        u.pointer.is_some(),
        u.touch.is_some(),
        u.hover.is_some(),
        u.keyboard.is_some(),
        u.modality.is_some(),
        u.os.is_some(),
        u.shell.is_some(),
        u.color_scheme.is_some(),
        u.locale.is_some(),
        u.direction.is_some(),
        u.time_zone.is_some(),
        u.reduced_motion.is_some(),
        u.reduced_transparency.is_some(),
        u.contrast.is_some(),
        u.text_scale.is_some(),
        u.window_focused.is_some(),
        u.fullscreen.is_some(),
        u.multi_click.is_some(),
        u.key_repeat.is_some(),
        u.caret_blink.is_some(),
        u.scroll_line.is_some(),
        u.suspended.is_some(),
        u.clipboard_formats.is_some(),
        u.permissions.is_some(),
    ];
    let mut mask = 0u32;
    for (bit, is_present) in present.iter().enumerate() {
        if *is_present {
            mask |= 1 << bit;
        }
    }
    w.u32(mask);
    if let Some(v) = &u.viewport {
        write_viewport(w, v);
    }
    if let Some(v) = u.density {
        w.f64(v);
    }
    if let Some(v) = u.pointer {
        w.code(v);
    }
    for v in [u.touch, u.hover, u.keyboard].into_iter().flatten() {
        w.bool(v);
    }
    if let Some(v) = u.modality {
        w.code(v);
    }
    if let Some(v) = u.os {
        w.code(v);
    }
    if let Some(v) = u.shell {
        w.code(v);
    }
    if let Some(v) = u.color_scheme {
        w.code(v);
    }
    if let Some(v) = &u.locale {
        w.str(v);
    }
    if let Some(v) = u.direction {
        w.code(v);
    }
    if let Some(v) = &u.time_zone {
        w.str(v);
    }
    for v in [u.reduced_motion, u.reduced_transparency].into_iter().flatten() {
        w.bool(v);
    }
    if let Some(v) = u.contrast {
        w.code(v);
    }
    if let Some(v) = u.text_scale {
        w.f64(v);
    }
    for v in [u.window_focused, u.fullscreen].into_iter().flatten() {
        w.bool(v);
    }
    if let Some(v) = u.multi_click {
        w.option(v, Writer::f64);
    }
    if let Some(v) = &u.key_repeat {
        w.option(v.as_ref(), write_key_repeat);
    }
    if let Some(v) = u.caret_blink {
        w.option(v, Writer::f64);
    }
    if let Some(v) = u.scroll_line {
        w.option(v, Writer::f64);
    }
    if let Some(v) = u.suspended {
        w.bool(v);
    }
    if let Some(v) = &u.clipboard_formats {
        w.option(v.as_deref(), write_formats);
    }
    if let Some(v) = &u.permissions {
        write_permissions(w, v);
    }
}

fn read_environment_update(r: &mut Reader<'_>) -> WireResult<EnvironmentUpdate> {
    let mask = r.u32()?;
    if mask >> ENV_FIELDS != 0 {
        return Err(WireError::Bits { what: "environment fields", bits: u64::from(mask) });
    }
    let has = |bit: u32| mask & (1 << bit) != 0;
    let mut u = EnvironmentUpdate::default();
    if has(0) {
        u.viewport = Some(read_viewport(r)?);
    }
    if has(1) {
        u.density = Some(r.f64()?);
    }
    if has(2) {
        u.pointer = Some(r.code()?);
    }
    if has(3) {
        u.touch = Some(r.bool()?);
    }
    if has(4) {
        u.hover = Some(r.bool()?);
    }
    if has(5) {
        u.keyboard = Some(r.bool()?);
    }
    if has(6) {
        u.modality = Some(r.code()?);
    }
    if has(7) {
        u.os = Some(r.code()?);
    }
    if has(8) {
        u.shell = Some(r.code()?);
    }
    if has(9) {
        u.color_scheme = Some(r.code()?);
    }
    if has(10) {
        u.locale = Some(r.string()?);
    }
    if has(11) {
        u.direction = Some(r.code()?);
    }
    if has(12) {
        u.time_zone = Some(r.string()?);
    }
    if has(13) {
        u.reduced_motion = Some(r.bool()?);
    }
    if has(14) {
        u.reduced_transparency = Some(r.bool()?);
    }
    if has(15) {
        u.contrast = Some(r.code()?);
    }
    if has(16) {
        u.text_scale = Some(r.f64()?);
    }
    if has(17) {
        u.window_focused = Some(r.bool()?);
    }
    if has(18) {
        u.fullscreen = Some(r.bool()?);
    }
    if has(19) {
        u.multi_click = Some(r.option(Reader::f64)?);
    }
    if has(20) {
        u.key_repeat = Some(r.option(read_key_repeat)?);
    }
    if has(21) {
        u.caret_blink = Some(r.option(Reader::f64)?);
    }
    if has(22) {
        u.scroll_line = Some(r.option(Reader::f64)?);
    }
    if has(23) {
        u.suspended = Some(r.bool()?);
    }
    if has(24) {
        u.clipboard_formats = Some(r.option(read_formats)?);
    }
    if has(25) {
        u.permissions = Some(read_permissions(r)?);
    }
    Ok(u)
}

fn write_input(w: &mut Writer, kind: &InputKind) {
    match kind {
        InputKind::Pointer(p) => {
            w.u8(INPUT_POINTER);
            w.code(p.kind);
            w.varint(p.pointer);
            w.code(p.pointer_type);
            w.option(p.button, Writer::code);
            write_buttons(w, &p.buttons);
            write_point(w, p.position);
            w.f32(p.pressure);
            write_modifiers(w, p.modifiers);
        }
        InputKind::Wheel(e) => {
            w.u8(INPUT_WHEEL);
            write_point(w, e.position);
            write_point(w, e.delta);
            w.code(e.unit);
            write_modifiers(w, e.modifiers);
            w.code(e.source);
            w.option(e.phase, Writer::code);
            w.bool(e.momentum);
        }
        InputKind::Swipe(swipe) => {
            w.u8(INPUT_SWIPE);
            write_point(w, swipe.position);
            w.code(swipe.direction);
        }
        InputKind::Gesture(g) => {
            w.u8(INPUT_GESTURE);
            w.code(g.kind);
            w.code(g.phase);
            w.f32(g.scale);
            w.f32(g.angle);
            write_point(w, g.position);
        }
        InputKind::Key(k) => {
            w.u8(INPUT_KEY);
            w.code(k.kind);
            w.str(&k.key);
            w.str(&k.physical);
            w.option(k.text.as_deref(), Writer::str);
            w.bool(k.repeat);
            write_modifiers(w, k.modifiers);
            w.option(k.clipboard.as_ref(), |w, pasted| {
                w.option(pasted.text.as_deref(), Writer::str);
                w.list(&pasted.files, write_file);
            });
        }
        InputKind::Text(event) => {
            w.u8(INPUT_TEXT);
            write_text_event(w, event);
        }
        InputKind::Clipboard(c) => {
            w.u8(INPUT_CLIPBOARD);
            w.code(c.command);
            w.option(c.text.as_deref(), Writer::str);
            w.list(&c.files, write_file);
        }
        InputKind::SelectAll { token } => {
            w.u8(INPUT_SELECT_ALL);
            w.option(*token, Writer::varint);
        }
        InputKind::Drop(d) => {
            w.u8(INPUT_DROP);
            w.code(d.phase);
            write_point(w, d.position);
            write_formats(w, &d.offered);
            write_modifiers(w, d.modifiers);
            w.list(&d.files, write_file);
            w.option(d.text.as_deref(), Writer::str);
        }
        InputKind::AssistCursor(id) => {
            w.u8(INPUT_ASSIST_CURSOR);
            w.option(id.as_deref(), Writer::str);
        }
        InputKind::Assist(a) => {
            w.u8(INPUT_ASSIST);
            w.str(&a.node);
            write_assist_action(w, &a.action);
        }
        InputKind::Back => w.u8(INPUT_BACK),
        InputKind::DeepLink { url } => {
            w.u8(INPUT_DEEP_LINK);
            w.str(url);
        }
        InputKind::HistoryBack { url } => {
            w.u8(INPUT_HISTORY_BACK);
            w.str(url);
        }
    }
}

fn read_input(r: &mut Reader<'_>) -> WireResult<InputKind> {
    Ok(match r.u8()? {
        INPUT_POINTER => InputKind::Pointer(PointerInput {
            kind: r.code()?,
            pointer: r.varint()?,
            pointer_type: r.code()?,
            button: r.option(Reader::code)?,
            buttons: read_buttons(r)?,
            position: read_point(r)?,
            pressure: r.f32()?,
            modifiers: read_modifiers(r)?,
        }),
        INPUT_WHEEL => InputKind::Wheel(WheelInput {
            position: read_point(r)?,
            delta: read_point(r)?,
            unit: r.code()?,
            modifiers: read_modifiers(r)?,
            source: r.code()?,
            phase: r.option(Reader::code)?,
            momentum: r.bool()?,
        }),
        INPUT_GESTURE => InputKind::Gesture(GestureInput {
            kind: r.code()?,
            phase: r.code()?,
            scale: r.f32()?,
            angle: r.f32()?,
            position: read_point(r)?,
        }),
        INPUT_KEY => InputKind::Key(KeyInput {
            kind: r.code()?,
            key: r.string()?,
            physical: r.string()?,
            text: r.option(Reader::string)?,
            repeat: r.bool()?,
            modifiers: read_modifiers(r)?,
            clipboard: r.option(|r| {
                Ok(PastedContent { text: r.option(Reader::string)?, files: r.list(read_file)? })
            })?,
        }),
        INPUT_TEXT => InputKind::Text(read_text_event(r)?),
        INPUT_CLIPBOARD => InputKind::Clipboard(ClipboardInput {
            command: r.code()?,
            text: r.option(Reader::string)?,
            files: r.list(read_file)?,
        }),
        INPUT_SELECT_ALL => InputKind::SelectAll { token: r.option(Reader::varint)? },
        INPUT_DROP => InputKind::Drop(DropInput {
            phase: r.code()?,
            position: read_point(r)?,
            offered: read_formats(r)?,
            modifiers: read_modifiers(r)?,
            files: r.list(read_file)?,
            text: r.option(Reader::string)?,
        }),
        INPUT_ASSIST => InputKind::Assist(AssistInput { node: r.string()?, action: read_assist_action(r)? }),
        INPUT_ASSIST_CURSOR => InputKind::AssistCursor(r.option(Reader::string)?),
        INPUT_BACK => InputKind::Back,
        INPUT_DEEP_LINK => InputKind::DeepLink { url: r.string()? },
        INPUT_HISTORY_BACK => InputKind::HistoryBack { url: r.string()? },
        INPUT_SWIPE => InputKind::Swipe(SwipeInput { position: read_point(r)?, direction: r.code()? }),
        tag => return Err(WireError::Tag { what: "input", tag }),
    })
}

fn write_assist_action(w: &mut Writer, action: &AssistAction) {
    let code = match action {
        AssistAction::Activate => 0,
        AssistAction::Focus => 1,
        AssistAction::Increment => 2,
        AssistAction::Decrement => 3,
        AssistAction::Dismiss => 4,
        AssistAction::ScrollForward => 5,
        AssistAction::ScrollBackward => 6,
        AssistAction::ScrollIntoView => 7,
        AssistAction::Invoke(_) => 8,
    };
    w.u8(code);
    if let AssistAction::Invoke(name) = action {
        w.str(name);
    }
}

fn read_assist_action(r: &mut Reader<'_>) -> WireResult<AssistAction> {
    Ok(match r.u8()? {
        0 => AssistAction::Activate,
        1 => AssistAction::Focus,
        2 => AssistAction::Increment,
        3 => AssistAction::Decrement,
        4 => AssistAction::Dismiss,
        5 => AssistAction::ScrollForward,
        6 => AssistAction::ScrollBackward,
        7 => AssistAction::ScrollIntoView,
        8 => AssistAction::Invoke(r.string()?),
        tag => return Err(WireError::Tag { what: "assist action", tag }),
    })
}

fn write_text_event(w: &mut Writer, event: &TextEvent) {
    match event {
        TextEvent::Insert { text } => {
            w.u8(0);
            w.str(text);
        }
        TextEvent::Delete { direction, unit } => {
            w.u8(1);
            w.code(*direction);
            w.code(*unit);
        }
        TextEvent::Compose { text, cursor } => {
            w.u8(2);
            w.str(text);
            w.u32(*cursor);
        }
        TextEvent::ComposeEnd { text } => {
            w.u8(3);
            w.str(text);
        }
        TextEvent::ComposeCancel => w.u8(4),
        TextEvent::Replace { range, text } => {
            w.u8(5);
            write_range(w, *range);
            w.str(text);
        }
        TextEvent::Select { range } => {
            w.u8(6);
            write_range(w, *range);
        }
    }
}

fn read_text_event(r: &mut Reader<'_>) -> WireResult<TextEvent> {
    Ok(match r.u8()? {
        0 => TextEvent::Insert { text: r.string()? },
        1 => TextEvent::Delete { direction: r.code()?, unit: r.code()? },
        2 => TextEvent::Compose { text: r.string()?, cursor: r.u32()? },
        3 => TextEvent::ComposeEnd { text: r.string()? },
        4 => TextEvent::ComposeCancel,
        5 => TextEvent::Replace { range: read_range(r)?, text: r.string()? },
        6 => TextEvent::Select { range: read_range(r)? },
        tag => return Err(WireError::Tag { what: "text event", tag }),
    })
}

fn write_response_part(w: &mut Writer, part: &ResponsePart) {
    match part {
        ResponsePart::Head { status, headers } => {
            w.u8(0);
            w.u16(*status);
            w.list(headers, write_header);
        }
        ResponsePart::Chunk { bytes } => {
            w.u8(1);
            w.bytes(bytes);
        }
        ResponsePart::Progress { value } => {
            w.u8(2);
            w.f64(*value);
        }
        ResponsePart::End => w.u8(3),
        ResponsePart::Error { reason } => {
            w.u8(4);
            w.code(*reason);
        }
    }
}

fn read_response_part(r: &mut Reader<'_>) -> WireResult<ResponsePart> {
    Ok(match r.u8()? {
        0 => ResponsePart::Head { status: r.u16()?, headers: r.list(read_header)? },
        1 => ResponsePart::Chunk { bytes: r.bytes()? },
        2 => ResponsePart::Progress { value: r.f64()? },
        3 => ResponsePart::End,
        4 => ResponsePart::Error { reason: r.code()? },
        tag => return Err(WireError::Tag { what: "response part", tag }),
    })
}

fn write_data_part(w: &mut Writer, part: &DataPart) {
    match part {
        DataPart::Update { value } => {
            w.u8(0);
            write_value(w, value);
        }
        DataPart::End { value } => {
            w.u8(1);
            write_value(w, value);
        }
        DataPart::Error { kind, message } => {
            w.u8(2);
            w.code(*kind);
            w.str(message);
        }
        DataPart::Cancelled => w.u8(3),
    }
}

fn read_data_part(r: &mut Reader<'_>) -> WireResult<DataPart> {
    Ok(match r.u8()? {
        0 => DataPart::Update { value: read_value(r, 0)? },
        1 => DataPart::End { value: read_value(r, 0)? },
        2 => DataPart::Error { kind: r.code()?, message: r.string()? },
        3 => DataPart::Cancelled,
        tag => return Err(WireError::Tag { what: "data part", tag }),
    })
}

fn write_value(w: &mut Writer, value: &ReplyValue) {
    match value {
        ReplyValue::None => w.u8(0),
        ReplyValue::Bool(b) => {
            w.u8(1);
            w.bool(*b);
        }
        ReplyValue::Number(n) => {
            w.u8(2);
            w.f64(*n);
        }
        ReplyValue::Text(t) => {
            w.u8(3);
            w.str(t);
        }
        ReplyValue::List(items) => {
            w.u8(4);
            w.list(items, write_value);
        }
        ReplyValue::Record(fields) => {
            w.u8(5);
            w.list(fields, |w, (name, value)| {
                w.str(name);
                write_value(w, value);
            });
        }
        ReplyValue::File(file) => {
            w.u8(6);
            write_file(w, file);
        }
    }
}

fn read_value(r: &mut Reader<'_>, depth: usize) -> WireResult<ReplyValue> {
    if depth >= MAX_NESTING {
        return Err(WireError::Nesting);
    }
    Ok(match r.u8()? {
        0 => ReplyValue::None,
        1 => ReplyValue::Bool(r.bool()?),
        2 => ReplyValue::Number(r.f64()?),
        3 => ReplyValue::Text(r.string()?),
        4 => ReplyValue::List(r.list(|r| read_value(r, depth + 1))?),
        5 => ReplyValue::Record(r.list(|r| Ok((r.string()?, read_value(r, depth + 1)?)))?),
        6 => ReplyValue::File(read_file(r)?),
        tag => return Err(WireError::Tag { what: "reply value", tag }),
    })
}
