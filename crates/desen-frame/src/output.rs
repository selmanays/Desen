//! Core → shell outputs (spec 09 §5).

use crate::frame::{Frame, Point, Rect};
use crate::message::{Cursor, File, Header};
use crate::text_input::TextInputSession;

/// What the core returns after a tick.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TickOutput {
    pub frame: Option<Frame>,
    pub semantics: Option<SemanticsDiff>,
    pub requests: Vec<Request>,
    pub inputs: Vec<InputResult>,
    pub schedule: Schedule,
    pub diagnostics: Vec<RuntimeDiagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InputResult {
    pub id: u64,
    pub consumed: bool,
    /// This input's real text activation still owns the editable session.
    pub text_input: bool,
    /// This actual primary Down may preserve platform drag initiation.
    /// No gesture, payload or grant has been started by this metadata.
    pub native_drag_ready: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Schedule {
    /// Epoch ms of the earliest pending timer.
    pub due: Option<f64>,
    /// The core wants a tick at the next vsync.
    pub vsync: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Severity {
    Error,
    Warning,
    Info,
}

/// A runtime diagnostic as the shell sees it (spec 10 §5).
#[derive(Debug, Clone, PartialEq)]
pub struct RuntimeDiagnostic {
    /// For example `R7207`.
    pub code: String,
    pub severity: Severity,
    pub message: String,
    /// The runtime identity of the thing involved, if any.
    pub subject: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LoadFailure {
    Hash,
    Archive,
    Header,
    Engine,
    Check,
}

/// The core's answer to `load` (spec 09 §5.1, §7.3).
#[derive(Debug, Clone, PartialEq)]
pub struct LoadResult {
    pub hash: [u8; 32],
    pub ok: bool,
    pub reason: Option<LoadFailure>,
    /// Load-time diagnostics (parse and check), for development shells.
    pub diagnostics: Vec<RuntimeDiagnostic>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditMenuKind {
    Menu,
    Callout,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EditCommand {
    Cut,
    Copy,
    Paste,
    SelectAll,
}

#[derive(Debug, Clone, PartialEq)]
pub struct CursorImage {
    pub frame: Frame,
    pub hotspot: Point,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DragEffect {
    Move,
    Copy,
    Link,
}
#[derive(Debug, Clone, PartialEq)]
pub struct DragImage {
    /// The actual isolated M2 preview layer in this window's FrameIds authority.
    pub layer: u64,
    /// Pre-window-clipped physical device bounds: x0,y0,x1,y1.
    pub bounds: [f64; 4],
    /// The actual pointer in physical window/device px, before snapshot cropping.
    pub position: Point,
}
#[derive(Debug, Clone, PartialEq)]
pub struct DragFile {
    pub name: String,
    pub mime_type: String,
    pub size: u64,
    pub source: PartContent,
}
#[derive(Debug, Clone, PartialEq)]
pub struct DragOffer {
    pub id: u64,
    pub input: u64,
    pub pointer: u64,
    pub effect: DragEffect,
    pub text: Option<String>,
    pub files: Vec<DragFile>,
    pub image: Option<Box<DragImage>>,
}

/// The phase of one same-owner native transport preparation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DragPreparationMode {
    /// The approved Web source and raster reservation at completed press.
    Press,
    /// Frozen data/effect only; no source or preview reservation.
    Data,
    /// A genuine provider query with its current native Frame preview.
    Query,
}

/// A native transport preparation, before any drag lifecycle starts.
/// The sidecar uses the SAME Frame's resource additions and id authority.
#[derive(Debug, Clone, PartialEq)]
pub struct DragPreparation {
    pub mode: DragPreparationMode,
    pub offer: DragOffer,
    pub preview: Option<Box<crate::Layer>>,
    pub image_required: bool,
    pub source_epoch: u64,
    pub press: Point,
    pub slop: f32,
    /// Device-window coordinates to this real owning Core's pointer space.
    pub to_local: crate::Transform,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

/// How a streamed response arrives (spec 09 §4.6 item 3). A request that
/// does not stream has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HttpStream {
    Sse,
    Ndjson,
    WebSocket,
}

/// A transient credential on its way to the host. Debug output never
/// prints its value; only a host transport/store should call `expose`.
#[derive(Clone, PartialEq, Eq)]
pub struct CredentialValue(std::sync::Arc<str>);
impl CredentialValue {
    pub fn new(value: &str) -> Self {
        Self(std::sync::Arc::from(value))
    }
    pub fn expose(&self) -> &str {
        &self.0
    }
}
impl std::fmt::Debug for CredentialValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CredentialValue([redacted])")
    }
}

/// A credential slot the shell fills from its own store: `format` with
/// `{value}` replaced by the slot's value, sent under `header` (spec 09
/// §5.4 item 3). The core never holds the value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialHeader {
    pub slot: String,
    pub header: String,
    pub format: String,
}

/// What a part of a multipart body holds. A file part carries the
/// shell's `File` reference; the shell streams its bytes (09 §5.4 item 2,
/// §5.6 item 4).
#[derive(Debug, Clone, PartialEq)]
pub enum PartContent {
    Bytes(Vec<u8>),
    File(File),
}

/// One part of a multipart body (`Part` of spec 09 §5.4).
#[derive(Debug, Clone, PartialEq)]
pub struct BodyPart {
    pub name: String,
    pub filename: Option<String>,
    /// The part's MIME type.
    pub mime_type: String,
    pub content: PartContent,
}

#[derive(Debug, Clone, PartialEq)]
pub enum HttpBody {
    Bytes(Vec<u8>),
    /// A multipart body: its parts in order.
    Multipart(Vec<BodyPart>),
}

/// An HTTP request (spec 09 §5.4). Only the binding adapter builds one;
/// its answer comes back as `response` messages with its `id` (09 §4.6).
#[derive(Debug, Clone, PartialEq)]
pub struct HttpRequest {
    pub id: u64,
    pub method: HttpMethod,
    pub url: String,
    pub headers: Vec<Header>,
    pub body: Option<HttpBody>,
    pub credentials: Vec<CredentialHeader>,
    /// On the web the request goes with the browser's credentials (09
    /// §5.4 item 5).
    pub cookies: bool,
    pub stream: Option<HttpStream>,
    /// Milliseconds until the response head arrives; a stream has no total
    /// timeout (09 §5.4 item 6).
    pub timeout: u32,
}

/// An operation on a user-granted, versioned file store.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum StoreOperation {
    Create,
    Open,
    Read,
    Write,
    History,
    Export,
}

/// An immutable file snapshot, relative to the store's content prefix.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoreFile {
    pub path: String,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum NavigationOperation {
    Push,
    Replace,
    Back,
}

/// A typed request to the shell (spec 09 §5.3). Requests carry no Desen
/// names, paths or expressions. Credential, media, embed and system
/// requests join this list with the features that produce them.
///
/// Web wire tags are assigned explicitly by the owning codec. New requests
/// retain existing tags and use the next unused wire tag.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    DragPrepare(Box<DragPreparation>),
    MediaOpen(Box<crate::MediaOpen>),
    MediaUpdate {
        id: u64,
        settings: crate::MediaSettings,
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
        kind: Cursor,
        image: Option<Box<CursorImage>>,
    },
    EditMenu {
        kind: EditMenuKind,
        position: Point,
        anchor: Rect,
        commands: Vec<EditCommand>,
        /// The menu's token: a Select All chosen from it carries it back
        /// (09 §5.10 item 4).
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
    /// A prepared offer from the actual M2 gesture, carried by its request ledger.
    DragOffer(Box<DragOffer>),
    DragAdmission {
        id: u64,
        started: bool,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Politeness {
    Off,
    Polite,
    Assertive,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Live {
    pub politeness: Politeness,
    pub atomic: bool,
    pub busy: bool,
}

/// A custom action keeps its invocation identity and its separately authored label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CustomAction {
    pub name: String,
    pub label: String,
}

/// A semantics node (spec 09 §5.9). States are pre-rendered as name/value
/// text pairs so the shell never sees Desen values.
#[derive(Debug, Clone, PartialEq)]
pub struct SemanticsNode {
    pub id: String,
    pub parent: Option<String>,
    pub index: u32,
    pub role: String,
    pub name: String,
    pub description: String,
    pub value: Option<String>,
    pub states: Vec<(String, String)>,
    pub relations: Vec<(String, Vec<String>)>,
    pub actions: Vec<String>,
    pub custom_actions: Vec<CustomAction>,
    /// True only when the corresponding A4 relation fallback actually won.
    pub name_from_relation: bool,
    pub description_from_relation: bool,
    /// Window device px.
    pub bounds: Rect,
    pub live: Option<Live>,
    pub protected: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Announcement {
    pub text: String,
    pub politeness: Politeness,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct SemanticsDiff {
    pub add: Vec<SemanticsNode>,
    pub update: Vec<SemanticsNode>,
    pub remove: Vec<String>,
    pub focus: Option<String>,
    pub announcements: Vec<Announcement>,
}
