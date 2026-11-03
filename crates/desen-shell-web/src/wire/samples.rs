//! Named sample values covering every variant of the wire format. The same
//! names and values appear in `web/tests/wire.test.mjs`.

use desen_frame::*;

use desen_shell::host::DragBitmap;

use super::{Bitmap, CursorBitmap, FrameReport, Output, PixelRect, ShellRequest, TickReport};

fn msg(t: f64, body: MessageBody) -> Message {
    Message { t, body }
}

fn input(id: u64, kind: InputKind) -> Message {
    msg(2000.0, MessageBody::Input(Input { id, kind }))
}

fn text(event: TextEvent) -> Message {
    input(20, InputKind::Text(event))
}

fn mods(shift: bool, alt: bool, ctrl: bool, cmd: bool) -> Modifiers {
    Modifiers { shift, alt, ctrl, cmd }
}

pub fn file() -> File {
    File {
        reference: 9,
        name: "a.png".into(),
        mime_type: "image/png".into(),
        size: 3,
        bytes: Some(vec![1, 2, 3]),
    }
}

pub fn environment() -> EnvironmentValues {
    EnvironmentValues {
        viewport: Viewport {
            width: 1280.0,
            height: 800.0,
            safe_area: Insets { top: 1.0, right: 2.0, bottom: 3.0, left: 4.0 },
        },
        density: 2.0,
        pointer: PointerKind::Fine,
        touch: false,
        hover: true,
        keyboard: true,
        modality: Modality::Pointer,
        os: Os::Macos,
        shell: ShellKind::Web,
        color_scheme: ColorScheme::Dark,
        locale: "tr-TR".into(),
        direction: Direction::Ltr,
        time_zone: "Europe/Istanbul".into(),
        reduced_motion: true,
        reduced_transparency: false,
        contrast: Contrast::More,
        text_scale: 1.25,
        window_focused: true,
        fullscreen: false,
        multi_click: None,
        key_repeat: Some(KeyRepeat { delay: 500.0, interval: 33.0 }),
        caret_blink: Some(530.0),
        scroll_line: None,
        suspended: false,
        clipboard_formats: Some(vec![ClipboardFormat::PlainText, ClipboardFormat::Files]),
        permissions: Permissions {
            camera: Permission::Prompt,
            microphone: Permission::Denied,
            notifications: Permission::Unsupported,
        },
    }
}

pub fn messages() -> Vec<(&'static str, Message)> {
    let p = Point { x: 10.5, y: 20.25 };
    vec![
        (
            "load-minimal",
            msg(
                1000.5,
                MessageBody::Load(Load { archive: b"DSNPKG1\n".to_vec(), hash: None, bindings: None }),
            ),
        ),
        (
            "load-full",
            msg(
                1000.5,
                MessageBody::Load(Load {
                    archive: vec![0, 255],
                    hash: Some([7; 32]),
                    bindings: Some(b"{}".to_vec()),
                }),
            ),
        ),
        (
            "launch",
            msg(
                1001.0,
                MessageBody::Launch(Launch {
                    seed: 0x0123_4567_89ab_cdef,
                    environment: environment(),
                    storage: vec![([1; 32], b"blob".to_vec()), ([2; 32], Vec::new())],
                    deep_link: None,
                    cursors: vec![Cursor::Default, Cursor::Pointer, Cursor::IBeam, Cursor::Hidden],
                }),
            ),
        ),
        (
            "pointer-down",
            input(
                1,
                InputKind::Pointer(PointerInput {
                    kind: PointerPhase::Down,
                    pointer: 1,
                    pointer_type: PointerType::Mouse,
                    button: Some(PointerButton::Primary),
                    buttons: vec![PointerButton::Primary],
                    position: p,
                    pressure: 0.5,
                    modifiers: mods(true, false, false, true),
                }),
            ),
        ),
        (
            "pointer-move-chorded",
            input(
                2,
                InputKind::Pointer(PointerInput {
                    kind: PointerPhase::Move,
                    pointer: 300,
                    pointer_type: PointerType::Pen,
                    button: None,
                    buttons: vec![PointerButton::Primary, PointerButton::Secondary, PointerButton::Forward],
                    position: Point { x: -4.0, y: 1e6 },
                    pressure: 0.25,
                    modifiers: Modifiers::default(),
                }),
            ),
        ),
        (
            "wheel-trackpad",
            input(
                3,
                InputKind::Wheel(WheelInput {
                    position: p,
                    delta: Point { x: 0.0, y: -120.0 },
                    unit: WheelUnit::Px,
                    modifiers: mods(false, false, true, false),
                    source: WheelSource::Trackpad,
                    phase: None,
                    momentum: false,
                }),
            ),
        ),
        (
            "wheel-line",
            input(
                4,
                InputKind::Wheel(WheelInput {
                    position: p,
                    delta: Point { x: 1.0, y: 3.0 },
                    unit: WheelUnit::Line,
                    modifiers: Modifiers::default(),
                    source: WheelSource::Mouse,
                    phase: Some(GesturePhase::Begin),
                    momentum: true,
                }),
            ),
        ),
        ("swipe", input(16, InputKind::Swipe(SwipeInput { position: p, direction: SwipeDirection::Left }))),
        (
            "gesture",
            input(
                5,
                InputKind::Gesture(GestureInput {
                    kind: GestureKind::Rotate,
                    phase: GesturePhase::Change,
                    scale: 1.5,
                    angle: -0.75,
                    position: p,
                }),
            ),
        ),
        (
            "key-down",
            input(
                6,
                InputKind::Key(KeyInput {
                    kind: KeyPhase::Down,
                    key: "a".into(),
                    physical: "a".into(),
                    text: Some("A".into()),
                    repeat: false,
                    modifiers: mods(true, false, false, false),
                    clipboard: None,
                }),
            ),
        ),
        (
            "key-paste",
            input(
                8,
                InputKind::Key(KeyInput {
                    kind: KeyPhase::Down,
                    key: "v".into(),
                    physical: "v".into(),
                    text: None,
                    repeat: false,
                    modifiers: mods(false, false, false, true),
                    clipboard: Some(PastedContent {
                        text: Some("pasted text".into()),
                        files: vec![File {
                            reference: 9,
                            name: "a.png".into(),
                            mime_type: "image/png".into(),
                            size: 3,
                            bytes: Some(vec![1, 2, 3]),
                        }],
                    }),
                }),
            ),
        ),
        (
            "key-up",
            input(
                7,
                InputKind::Key(KeyInput {
                    kind: KeyPhase::Up,
                    key: "Enter".into(),
                    physical: "Enter".into(),
                    text: None,
                    repeat: true,
                    modifiers: mods(false, true, true, false),
                    clipboard: None,
                }),
            ),
        ),
        ("insert", text(TextEvent::Insert { text: "héllo 🎉".into() })),
        ("delete", text(TextEvent::Delete { direction: DeleteDirection::Forward, unit: DeleteUnit::Word })),
        ("compose", text(TextEvent::Compose { text: "かな".into(), cursor: 2 })),
        ("compose-end", text(TextEvent::ComposeEnd { text: "仮名".into() })),
        ("compose-cancel", text(TextEvent::ComposeCancel)),
        ("replace", text(TextEvent::Replace { range: TextRange { start: 1, end: 300 }, text: "x".into() })),
        ("select", text(TextEvent::Select { range: TextRange { start: 0, end: 5 } })),
        (
            "clipboard-paste",
            input(
                8,
                InputKind::Clipboard(ClipboardInput {
                    command: ClipboardCommand::Paste,
                    text: Some("pasted".into()),
                    files: vec![file()],
                }),
            ),
        ),
        (
            "clipboard-copy",
            input(
                9,
                InputKind::Clipboard(ClipboardInput {
                    command: ClipboardCommand::Copy,
                    text: None,
                    files: Vec::new(),
                }),
            ),
        ),
        ("select-all", input(10, InputKind::SelectAll { token: None })),
        // A menu's token past 2^53 stays exact (a JavaScript BigInt).
        ("select-all-menu", input(10, InputKind::SelectAll { token: Some((1 << 53) + 1) })),
        (
            "drop",
            input(
                11,
                InputKind::Drop(DropInput {
                    phase: DropPhase::Drop,
                    position: p,
                    offered: vec![ClipboardFormat::Files, ClipboardFormat::PlainText],
                    modifiers: Modifiers { shift: true, alt: true, ctrl: false, cmd: false },
                    files: vec![File { bytes: None, ..file() }],
                    text: Some("t".into()),
                }),
            ),
        ),
        (
            "assist-invoke",
            input(
                12,
                InputKind::Assist(AssistInput {
                    node: "/a/b".into(),
                    action: AssistAction::Invoke("expand".into()),
                }),
            ),
        ),
        (
            "assist-activate",
            input(13, InputKind::Assist(AssistInput { node: "n".into(), action: AssistAction::Activate })),
        ),
        ("back", input(14, InputKind::Back)),
        ("deep-link", input(u64::MAX, InputKind::DeepLink { url: "https://example.com/x".into() })),
        ("history-back", input(15, InputKind::HistoryBack { url: "/workflow?step=2".into() })),
        (
            "environment-partial",
            msg(
                3000.0,
                MessageBody::Environment(EnvironmentUpdate {
                    viewport: Some(Viewport {
                        width: 640.0,
                        height: 480.0,
                        safe_area: Insets { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 },
                    }),
                    density: Some(1.5),
                    color_scheme: Some(ColorScheme::Light),
                    locale: Some("en".into()),
                    window_focused: Some(false),
                    multi_click: Some(None),
                    key_repeat: Some(Some(KeyRepeat { delay: 250.0, interval: 50.0 })),
                    suspended: Some(true),
                    clipboard_formats: Some(None),
                    permissions: Some(Permissions {
                        camera: Permission::Granted,
                        microphone: Permission::Granted,
                        notifications: Permission::Denied,
                    }),
                    ..EnvironmentUpdate::default()
                }),
            ),
        ),
        ("environment-empty", msg(3000.0, MessageBody::Environment(EnvironmentUpdate::default()))),
        (
            "response-head",
            msg(
                4000.0,
                MessageBody::Response(Response {
                    request: 5,
                    part: ResponsePart::Head {
                        status: 404,
                        headers: vec![Header { name: "content-type".into(), value: "text/plain".into() }],
                    },
                }),
            ),
        ),
        (
            "response-chunk",
            msg(
                4000.0,
                MessageBody::Response(Response {
                    request: 5,
                    part: ResponsePart::Chunk { bytes: vec![9, 8] },
                }),
            ),
        ),
        (
            "response-progress",
            msg(
                4000.0,
                MessageBody::Response(Response { request: 5, part: ResponsePart::Progress { value: 0.5 } }),
            ),
        ),
        (
            "response-end",
            msg(4000.0, MessageBody::Response(Response { request: 5, part: ResponsePart::End })),
        ),
        (
            "response-error",
            msg(
                4000.0,
                MessageBody::Response(Response {
                    request: 5,
                    part: ResponsePart::Error { reason: NetworkFailure::Timeout },
                }),
            ),
        ),
        (
            "data-update",
            msg(
                5000.0,
                MessageBody::Data(DataReply {
                    request: 6,
                    part: DataPart::Update {
                        value: ReplyValue::Record(vec![
                            ("text".into(), ReplyValue::Text("hi".into())),
                            ("n".into(), ReplyValue::Number(-2.5)),
                            (
                                "list".into(),
                                ReplyValue::List(vec![
                                    ReplyValue::None,
                                    ReplyValue::Bool(true),
                                    ReplyValue::File(file()),
                                ]),
                            ),
                        ]),
                    },
                }),
            ),
        ),
        (
            "assist-cursor",
            msg(
                4998.0,
                MessageBody::Input(Input {
                    id: 71,
                    kind: InputKind::AssistCursor(Some("screens/home.dsn#home/item".into())),
                }),
            ),
        ),
        (
            "assist-cursor-clear",
            msg(4999.0, MessageBody::Input(Input { id: 72, kind: InputKind::AssistCursor(None) })),
        ),
        (
            "data-end",
            msg(
                5000.0,
                MessageBody::Data(DataReply { request: 6, part: DataPart::End { value: ReplyValue::None } }),
            ),
        ),
        (
            "data-error",
            msg(
                5000.0,
                MessageBody::Data(DataReply {
                    request: 6,
                    part: DataPart::Error { kind: DataErrorKind::Unsupported, message: "no".into() },
                }),
            ),
        ),
        (
            "data-cancelled",
            msg(5000.0, MessageBody::Data(DataReply { request: 6, part: DataPart::Cancelled })),
        ),
        ("tick", msg(6000.25, MessageBody::Tick)),
    ]
}

pub fn session() -> TextInputSession {
    TextInputSession {
        target: Some("screens/access.dsn#access/editor".into()),
        phase: TextInputPhase::Update,
        caret: Rect { x: 1.0, y: 2.0, width: 1.5, height: 16.0 },
        value: "añb".into(),
        selection: TextRange { start: 1, end: 2 },
        preedit: Some(TextRange { start: 1, end: 2 }),
        input_type: TextInputType::Multiline,
        keyboard_type: "email".into(),
        autocomplete: Some("username".into()),
        secure: false,
        readonly: true,
        editable: true,
        reset: true,
    }
}

pub fn outputs() -> Vec<(&'static str, Output)> {
    let diagnostic = RuntimeDiagnostic {
        code: "R7207".into(),
        severity: Severity::Warning,
        message: "quota".into(),
        subject: Some("/playground".into()),
    };
    vec![
        ("none", Output::None),
        (
            "load-ok",
            Output::Load(LoadResult { hash: [3; 32], ok: true, reason: None, diagnostics: Vec::new() }),
        ),
        (
            "load-failed",
            Output::Load(LoadResult {
                hash: [0; 32],
                ok: false,
                reason: Some(LoadFailure::Check),
                diagnostics: vec![RuntimeDiagnostic {
                    code: "D2401".into(),
                    severity: Severity::Error,
                    message: "type".into(),
                    subject: None,
                }],
            }),
        ),
        ("media-empty", Output::Media { frame: None }),
        (
            "media-frame",
            Output::Media {
                frame: Some(FrameReport {
                    width: 16,
                    height: 12,
                    damage: vec![PixelRect { x: 2, y: 3, width: 4, height: 5 }],
                }),
            },
        ),
        ("tick-empty", Output::Tick(TickReport::default())),
        (
            "tick-semantics",
            Output::Tick(TickReport {
                semantics: Some(SemanticsDiff {
                    add: vec![SemanticsNode {
                        id: "screens/access.dsn#access/control".into(),
                        parent: None,
                        index: 0,
                        role: "slider".into(),
                        name: "Actual name".into(),
                        description: "Actual description".into(),
                        value: None,
                        states: vec![("value-now".into(), "2".into()), ("language".into(), "en".into())],
                        relations: vec![("controls".into(), vec!["screens/access.dsn#access/panel".into()])],
                        actions: vec!["increment".into(), "invoke".into()],
                        custom_actions: vec![CustomAction {
                            name: "archive".into(),
                            label: "Archive selected note".into(),
                        }],
                        name_from_relation: false,
                        description_from_relation: true,
                        bounds: Rect { x: 1.0, y: 2.0, width: 30.0, height: 40.0 },
                        live: Some(Live { politeness: Politeness::Polite, atomic: true, busy: false }),
                        protected: true,
                    }],
                    update: vec![],
                    remove: vec!["retired-generation".into()],
                    focus: None,
                    announcements: vec![
                        Announcement { text: "First".into(), politeness: Politeness::Polite },
                        Announcement { text: "Second".into(), politeness: Politeness::Assertive },
                    ],
                }),
                ..TickReport::default()
            }),
        ),
        (
            "tick-full",
            Output::Tick(TickReport {
                frame: Some(FrameReport {
                    width: 2560,
                    height: 1600,
                    damage: vec![PixelRect { x: 0, y: 0, width: 2560, height: 1600 }],
                }),
                requests: vec![
                    ShellRequest::StorageWrite { key: [4; 32], value: b"{\"v\":1}".to_vec() },
                    ShellRequest::StorageDelete { key: [5; 32] },
                    ShellRequest::ClipboardWrite { text: "copied".into() },
                    ShellRequest::ClipboardRead { id: 1 },
                    ShellRequest::OpenUrl { url: "https://example.com".into() },
                    ShellRequest::Cursor { kind: Cursor::Pointer, image: None },
                    ShellRequest::Cursor {
                        kind: Cursor::Custom,
                        image: Some(CursorBitmap {
                            bitmap: Bitmap { width: 1, height: 2, pixels: vec![1, 2, 3, 4, 5, 6, 7, 8] },
                            hotspot: Point { x: 0.5, y: 1.0 },
                        }),
                    },
                    ShellRequest::EditMenu {
                        kind: EditMenuKind::Callout,
                        position: Point { x: 3.0, y: 4.0 },
                        anchor: Rect { x: 1.0, y: 2.0, width: 3.0, height: 4.0 },
                        commands: vec![EditCommand::Copy, EditCommand::SelectAll],
                        token: u64::MAX,
                    },
                    ShellRequest::EditMenuClose,
                    ShellRequest::TextInput(session()),
                    ShellRequest::Window { id: 2, title: Some("Title".into()), fullscreen: None },
                    ShellRequest::Window { id: 3, title: None, fullscreen: Some(true) },
                    ShellRequest::RequestCancel { id: 4 },
                    ShellRequest::FileOpen {
                        id: 5,
                        multiple: true,
                        accept: vec!["image/*".into(), ".dsn".into()],
                    },
                    ShellRequest::FileSave {
                        id: 6,
                        name: "a.txt".into(),
                        content: Some(b"hi".to_vec()),
                        url: None,
                    },
                    ShellRequest::HttpCancel { id: 7 },
                    ShellRequest::ImageFetch { id: 8, url: "https://example.com/a.png".into() },
                    ShellRequest::DragPrepare {
                        mode: desen_frame::DragPreparationMode::Press,
                        id: 28,
                        input: 29,
                        pointer: 30,
                        effect: DragEffect::Copy,
                        text: Some("press snapshot".into()),
                        files: Vec::new(),
                        image_required: true,
                        image: Some(DragBitmap {
                            bitmap: Bitmap { width: 1, height: 1, pixels: vec![10, 20, 30, 255] },
                            hotspot: Point { x: -2.5, y: 3.0 },
                        }),
                        source_epoch: 31,
                        press: Point { x: 10.0, y: 15.0 },
                        slop: 4.0,
                        to_local: [0.5, 0.0, -10.0, 0.0, 0.5, -5.0, 0.0, 0.0, 1.0],
                    },
                    ShellRequest::DragPrepare {
                        mode: desen_frame::DragPreparationMode::Data,
                        id: 32,
                        input: 29,
                        pointer: 30,
                        effect: DragEffect::Copy,
                        text: Some("press snapshot".into()),
                        files: Vec::new(),
                        image_required: true,
                        image: None,
                        source_epoch: 31,
                        press: Point { x: 10.0, y: 15.0 },
                        slop: 4.0,
                        to_local: [0.5, 0.0, -10.0, 0.0, 0.5, -5.0, 0.0, 0.0, 1.0],
                    },
                    ShellRequest::DragPrepare {
                        mode: desen_frame::DragPreparationMode::Query,
                        id: 33,
                        input: 29,
                        pointer: 30,
                        effect: DragEffect::Copy,
                        text: Some("press snapshot".into()),
                        files: Vec::new(),
                        image_required: true,
                        image: Some(DragBitmap {
                            bitmap: Bitmap { width: 1, height: 1, pixels: vec![10, 20, 30, 255] },
                            hotspot: Point { x: -2.5, y: 3.0 },
                        }),
                        source_epoch: 31,
                        press: Point { x: 10.0, y: 15.0 },
                        slop: 4.0,
                        to_local: [0.5, 0.0, -10.0, 0.0, 0.5, -5.0, 0.0, 0.0, 1.0],
                    },
                    ShellRequest::DragAdmission { id: 33, started: false },
                    ShellRequest::DragAdmission { id: 33, started: true },
                    ShellRequest::DragOffer {
                        id: 25,
                        input: 26,
                        pointer: 27,
                        effect: DragEffect::Copy,
                        text: Some("actual drag text".into()),
                        files: vec![
                            DragFile {
                                name: "bytes.txt".into(),
                                mime_type: "text/plain".into(),
                                size: 2,
                                source: PartContent::Bytes(b"hi".to_vec()),
                            },
                            DragFile {
                                name: "a.png".into(),
                                mime_type: "image/png".into(),
                                size: 3,
                                source: PartContent::File(file()),
                            },
                        ],
                        image_required: true,
                        image: Some(DragBitmap {
                            bitmap: Bitmap { width: 1, height: 1, pixels: vec![10, 20, 30, 255] },
                            hotspot: Point { x: -2.5, y: 3.0 },
                        }),
                    },
                ],
                inputs: vec![
                    InputResult { id: 1, consumed: true, text_input: true, native_drag_ready: true },
                    InputResult { id: 2, consumed: false, text_input: false, native_drag_ready: false },
                ],
                schedule: Schedule { due: Some(1_700_000_000_123.5), vsync: true },
                diagnostics: vec![diagnostic],
                semantics: None,
            }),
        ),
        ("tick-http", Output::Tick(TickReport { requests: http_requests(), ..TickReport::default() })),
        (
            "tick-navigation",
            Output::Tick(TickReport {
                requests: vec![
                    ShellRequest::Navigation {
                        operation: NavigationOperation::Push,
                        url: Some("/items/%C3%A7%2Fa?count=12.5".into()),
                        input: Some(u64::MAX),
                    },
                    ShellRequest::Navigation {
                        operation: NavigationOperation::Replace,
                        url: Some("/".into()),
                        input: None,
                    },
                    ShellRequest::Navigation {
                        operation: NavigationOperation::Back,
                        url: None,
                        input: Some(300),
                    },
                ],
                ..TickReport::default()
            }),
        ),
        ("rejected", Output::Rejected("unknown message tag 9".into())),
    ]
}

fn header(name: &str, value: &str) -> Header {
    Header { name: name.into(), value: value.into() }
}

/// Every method, stream and body kind of an `http` request (09 §5.4).
pub fn http_requests() -> Vec<ShellRequest> {
    let plain = HttpRequest {
        id: 9,
        method: HttpMethod::Get,
        url: "http://127.0.0.1:8787/api/tasks".into(),
        headers: vec![header("Accept", "application/json")],
        body: None,
        credentials: Vec::new(),
        cookies: false,
        stream: None,
        timeout: 30_000,
    };
    vec![
        ShellRequest::Http(plain.clone()),
        ShellRequest::Http(HttpRequest {
            id: 10,
            method: HttpMethod::Post,
            url: "https://api.acme.com/v1/threads/a%2Fb/summary".into(),
            headers: vec![header("Content-Type", "application/json"), header("X-Client", "désen")],
            body: Some(HttpBody::Bytes(b"{\"lang\":\"tr\"}".to_vec())),
            credentials: vec![CredentialHeader {
                slot: "token".into(),
                header: "Authorization".into(),
                format: "Bearer {value}".into(),
            }],
            cookies: true,
            stream: Some(HttpStream::Sse),
            timeout: 5000,
        }),
        ShellRequest::Http(HttpRequest {
            id: 300,
            method: HttpMethod::Put,
            url: "https://api.acme.com/v1/files".into(),
            headers: Vec::new(),
            body: Some(HttpBody::Multipart(vec![
                BodyPart {
                    name: "meta".into(),
                    filename: None,
                    mime_type: "application/json".into(),
                    content: PartContent::Bytes(b"{\"n\":1}".to_vec()),
                },
                BodyPart {
                    name: "file".into(),
                    filename: Some("a.png".into()),
                    mime_type: "image/png".into(),
                    content: PartContent::File(File { bytes: None, ..file() }),
                },
            ])),
            timeout: u32::MAX,
            ..plain.clone()
        }),
        ShellRequest::Http(HttpRequest {
            id: 11,
            method: HttpMethod::Patch,
            body: Some(HttpBody::Bytes(Vec::new())),
            stream: Some(HttpStream::Ndjson),
            ..plain.clone()
        }),
        ShellRequest::Http(HttpRequest {
            id: 12,
            url: "https://api.acme.com/v1/live".into(),
            headers: Vec::new(),
            body: Some(HttpBody::Bytes(b"{\"room\":\"a\"}".to_vec())),
            stream: Some(HttpStream::WebSocket),
            timeout: 0,
            ..plain.clone()
        }),
        ShellRequest::Http(HttpRequest {
            id: u64::MAX,
            method: HttpMethod::Delete,
            headers: Vec::new(),
            ..plain
        }),
    ]
}
