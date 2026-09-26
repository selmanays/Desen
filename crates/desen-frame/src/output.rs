//! Core → shell outputs (spec 09 §5).

use crate::frame::{Frame, Point, Rect};
use crate::message::Cursor;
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

/// A typed request to the shell (spec 09 §5.3). Requests carry no Desen
/// names, paths or expressions. HTTP, credential, media, embed and system
/// requests join this list with the features that produce them.
#[derive(Debug, Clone, PartialEq)]
pub enum Request {
    StorageWrite { key: [u8; 32], value: Vec<u8> },
    StorageDelete { key: [u8; 32] },
    ClipboardWrite { text: String },
    ClipboardRead { id: u64 },
    OpenUrl { url: String },
    Cursor { kind: Cursor, image: Option<Box<CursorImage>> },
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
