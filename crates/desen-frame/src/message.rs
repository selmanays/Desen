//! Shell → core messages (spec 09 §4).

use crate::frame::Point;
use crate::text_input::TextEvent;

/// One message of the ordered stream a shell gives the core.
///
/// `t` is epoch milliseconds; a shell never sends a smaller `t` than the
/// previous message's.
#[derive(Debug, Clone, PartialEq)]
pub struct Message {
    pub t: f64,
    pub body: MessageBody,
}

#[derive(Debug, Clone, PartialEq)]
pub enum MessageBody {
    Load(Load),
    Launch(Launch),
    Input(Input),
    Environment(EnvironmentUpdate),
    Response(Response),
    Data(DataReply),
    Tick,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Load {
    /// The package archive bytes (`DSNPKG1`, spec 09 §7.1).
    pub archive: Vec<u8>,
    pub hash: Option<[u8; 32]>,
    pub bindings: Option<Vec<u8>>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Launch {
    pub seed: u64,
    pub environment: EnvironmentValues,
    /// Every stored value of the package: 32-byte address → blob.
    pub storage: Vec<([u8; 32], Vec<u8>)>,
    pub deep_link: Option<String>,
    pub cursors: Vec<Cursor>,
}

/// A user or platform input. `id` is unique within the stream.
#[derive(Debug, Clone, PartialEq)]
pub struct Input {
    pub id: u64,
    pub kind: InputKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum InputKind {
    Pointer(PointerInput),
    Wheel(WheelInput),
    Gesture(GestureInput),
    /// A platform-recognized discrete swipe, with its reported start position.
    Swipe(SwipeInput),
    Key(KeyInput),
    Text(TextEvent),
    Clipboard(ClipboardInput),
    /// Select All (09 §4.4 item 7). `token` is the `edit-menu` request's
    /// token when the item of a shown edit menu was chosen; the platform's
    /// Edit menu and key chords send none.
    SelectAll {
        token: Option<u64>,
    },
    Drop(DropInput),
    Assist(AssistInput),
    /// A platform-reported AT cursor fact; never a keyboard Focus action.
    AssistCursor(Option<String>),
    Back,
    DeepLink {
        url: String,
    },
    /// Browser history's destination address; native Back has no address.
    HistoryBack {
        url: String,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct Modifiers {
    pub shift: bool,
    pub alt: bool,
    pub ctrl: bool,
    pub cmd: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerPhase {
    Down,
    Move,
    Up,
    Cancel,
    Leave,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerType {
    Mouse,
    Pen,
    Touch,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerButton {
    Primary,
    Secondary,
    Middle,
    Back,
    Forward,
}

#[derive(Debug, Clone, PartialEq)]
pub struct PointerInput {
    pub kind: PointerPhase,
    /// The platform pointer id.
    pub pointer: u64,
    pub pointer_type: PointerType,
    pub button: Option<PointerButton>,
    pub buttons: Vec<PointerButton>,
    /// Logical window px.
    pub position: Point,
    pub pressure: f32,
    pub modifiers: Modifiers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WheelUnit {
    Px,
    Line,
    Page,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WheelSource {
    Mouse,
    Trackpad,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GesturePhase {
    Begin,
    Change,
    End,
    /// The platform cancelled the sequence; its last delta is not applied.
    Cancel,
}

#[derive(Debug, Clone, PartialEq)]
pub struct WheelInput {
    pub position: Point,
    pub delta: Point,
    pub unit: WheelUnit,
    pub modifiers: Modifiers,
    pub source: WheelSource,
    pub phase: Option<GesturePhase>,
    pub momentum: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum GestureKind {
    Pinch,
    Rotate,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SwipeDirection {
    Up,
    Down,
    Left,
    Right,
}

/// A discrete swipe already recognized by the native system, not raw touch
/// motion. Direction and callback position carry no invented distance/speed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SwipeInput {
    pub position: Point,
    pub direction: SwipeDirection,
}

#[derive(Debug, Clone, PartialEq)]
pub struct GestureInput {
    pub kind: GestureKind,
    pub phase: GesturePhase,
    pub scale: f32,
    pub angle: f32,
    pub position: Point,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum KeyPhase {
    Down,
    Up,
}

#[derive(Debug, Clone, PartialEq)]
pub struct KeyInput {
    pub kind: KeyPhase,
    /// The key name (spec 06 key names).
    pub key: String,
    /// The US-QWERTY name of the physical key.
    pub physical: String,
    /// The text the press inserts, if any.
    pub text: Option<String>,
    pub repeat: bool,
    pub modifiers: Modifiers,
    /// On every `down` of mod+v: the plain text and files the shell read
    /// for that press; `None` on every other key input (09 §4.4 item 6).
    pub clipboard: Option<PastedContent>,
}

/// Clipboard content delivered with the input that starts a paste.
#[derive(Debug, Clone, PartialEq)]
pub struct PastedContent {
    pub text: Option<String>,
    pub files: Vec<File>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClipboardCommand {
    Copy,
    Cut,
    Paste,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ClipboardInput {
    pub command: ClipboardCommand,
    /// For paste: the clipboard text.
    pub text: Option<String>,
    pub files: Vec<File>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DropPhase {
    Enter,
    Over,
    Leave,
    Drop,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DropInput {
    pub phase: DropPhase,
    pub position: Point,
    /// Actual advertised transfer formats, even while the platform protects payloads.
    pub offered: Vec<ClipboardFormat>,
    pub files: Vec<File>,
    pub text: Option<String>,
    /// The physical modifier snapshot of this exact platform drag event.
    pub modifiers: Modifiers,
}

#[derive(Debug, Clone, PartialEq)]
pub enum AssistAction {
    Activate,
    Focus,
    Increment,
    Decrement,
    Dismiss,
    ScrollForward,
    ScrollBackward,
    ScrollIntoView,
    Invoke(String),
}

#[derive(Debug, Clone, PartialEq)]
pub struct AssistInput {
    /// A semantics node id.
    pub node: String,
    pub action: AssistAction,
}

/// A file crossing the boundary (spec 09 §5.6).
#[derive(Debug, Clone, PartialEq)]
pub struct File {
    pub reference: u64,
    pub name: String,
    pub mime_type: String,
    pub size: u64,
    pub bytes: Option<Vec<u8>>,
}

/// Shell cursors (the `desen::Cursor` members).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Cursor {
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
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PointerKind {
    Coarse,
    Fine,
    NoPointer,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Modality {
    Pointer,
    Touch,
    Keyboard,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Os {
    Macos,
    Windows,
    Linux,
    Ios,
    Android,
    Other,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ShellKind {
    Web,
    Native,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColorScheme {
    Light,
    Dark,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Direction {
    Ltr,
    Rtl,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Contrast {
    Standard,
    More,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Permission {
    Granted,
    Denied,
    Prompt,
    Unsupported,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClipboardFormat {
    PlainText,
    Files,
    Payload,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Insets {
    pub top: f64,
    pub right: f64,
    pub bottom: f64,
    pub left: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Viewport {
    pub width: f64,
    pub height: f64,
    pub safe_area: Insets,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyRepeat {
    pub delay: f64,
    pub interval: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Permissions {
    pub camera: Permission,
    pub microphone: Permission,
    pub notifications: Permission,
}

/// Every environment value, as `launch` carries it (spec 09 §4.5, 07 §17).
#[derive(Debug, Clone, PartialEq)]
pub struct EnvironmentValues {
    pub viewport: Viewport,
    pub density: f64,
    pub pointer: PointerKind,
    pub touch: bool,
    pub hover: bool,
    pub keyboard: bool,
    pub modality: Modality,
    pub os: Os,
    pub shell: ShellKind,
    pub color_scheme: ColorScheme,
    /// A BCP 47 tag as the platform reports it; the core canonicalizes it.
    pub locale: String,
    pub direction: Direction,
    pub time_zone: String,
    pub reduced_motion: bool,
    pub reduced_transparency: bool,
    pub contrast: Contrast,
    pub text_scale: f64,
    pub window_focused: bool,
    pub fullscreen: bool,
    /// Platform settings; `None` when the shell cannot read them.
    pub multi_click: Option<f64>,
    pub key_repeat: Option<KeyRepeat>,
    pub caret_blink: Option<f64>,
    pub scroll_line: Option<f64>,
    pub suspended: bool,
    pub clipboard_formats: Option<Vec<ClipboardFormat>>,
    pub permissions: Permissions,
}

/// A later `environment` message: only the changed fields.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EnvironmentUpdate {
    pub viewport: Option<Viewport>,
    pub density: Option<f64>,
    pub pointer: Option<PointerKind>,
    pub touch: Option<bool>,
    pub hover: Option<bool>,
    pub keyboard: Option<bool>,
    pub modality: Option<Modality>,
    pub os: Option<Os>,
    pub shell: Option<ShellKind>,
    pub color_scheme: Option<ColorScheme>,
    pub locale: Option<String>,
    pub direction: Option<Direction>,
    pub time_zone: Option<String>,
    pub reduced_motion: Option<bool>,
    pub reduced_transparency: Option<bool>,
    pub contrast: Option<Contrast>,
    pub text_scale: Option<f64>,
    pub window_focused: Option<bool>,
    pub fullscreen: Option<bool>,
    pub multi_click: Option<Option<f64>>,
    pub key_repeat: Option<Option<KeyRepeat>>,
    pub caret_blink: Option<Option<f64>>,
    pub scroll_line: Option<Option<f64>>,
    pub suspended: Option<bool>,
    pub clipboard_formats: Option<Option<Vec<ClipboardFormat>>>,
    pub permissions: Option<Permissions>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Header {
    pub name: String,
    pub value: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NetworkFailure {
    Network,
    Timeout,
}

#[derive(Debug, Clone, PartialEq)]
pub enum ResponsePart {
    Head { status: u16, headers: Vec<Header> },
    Chunk { bytes: Vec<u8> },
    Progress { value: f64 },
    End,
    Error { reason: NetworkFailure },
}

/// A part of the answer to an `http` or `image-fetch` request.
#[derive(Debug, Clone, PartialEq)]
pub struct Response {
    pub request: u64,
    pub part: ResponsePart,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DataErrorKind {
    Denied,
    Unsupported,
    Network,
    Conflict,
}

/// A value in a `data` reply. Shells describe results structurally; the
/// core converts them to Desen values.
#[derive(Debug, Clone, PartialEq)]
pub enum ReplyValue {
    None,
    Bool(bool),
    Number(f64),
    Text(String),
    List(Vec<ReplyValue>),
    Record(Vec<(String, ReplyValue)>),
    File(File),
}

#[derive(Debug, Clone, PartialEq)]
pub enum DataPart {
    Update { value: ReplyValue },
    End { value: ReplyValue },
    Error { kind: DataErrorKind, message: String },
    Cancelled,
}

/// The answer to a non-HTTP request (spec 09 §4.7).
#[derive(Debug, Clone, PartialEq)]
pub struct DataReply {
    pub request: u64,
    pub part: DataPart,
}
