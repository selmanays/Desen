//! The text-input protocol (spec 09 §6).

use crate::frame::Rect;

/// Offsets are Unicode scalar value (code point) offsets into `value`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub struct TextRange {
    pub start: u32,
    pub end: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextInputPhase {
    Open,
    Update,
    Close,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TextInputType {
    Line,
    Multiline,
}

/// A text-input session update: core → shell (spec 09 §6.1).
#[derive(Debug, Clone, PartialEq)]
pub struct TextInputSession {
    /// The exact runtime semantics identity, independent of the caret box.
    pub target: Option<String>,
    pub phase: TextInputPhase,
    /// The caret box in logical window px.
    pub caret: Rect,
    pub value: String,
    pub selection: TextRange,
    pub preedit: Option<TextRange>,
    pub input_type: TextInputType,
    pub keyboard_type: String,
    pub autocomplete: Option<String>,
    pub secure: bool,
    pub readonly: bool,
    pub editable: bool,
    /// The value changed outside the input's own edit, or the core ended a
    /// running composition itself; drop any composition.
    pub reset: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeleteDirection {
    Backward,
    Forward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DeleteUnit {
    Grapheme,
    Word,
    Line,
}

/// Text events: shell → core (spec 09 §6.2).
#[derive(Debug, Clone, PartialEq)]
pub enum TextEvent {
    Insert { text: String },
    Delete { direction: DeleteDirection, unit: DeleteUnit },
    Compose { text: String, cursor: u32 },
    ComposeEnd { text: String },
    ComposeCancel,
    Replace { range: TextRange, text: String },
    Select { range: TextRange },
}
