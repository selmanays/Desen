//! Native TX13 range signals; not an assignable ontology property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum End {
    Grapheme(usize),
    TextEnd,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Range {
    pub start: usize,
    pub end: End,
    /// Native endpoint circles; never exposed as schema range fields.
    pub handles: [bool; 2],
}

/// The actual selected graphemes and their shared interaction-plane endpoints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PaintRange {
    pub start: u32,
    pub end: u32,
    pub handles: [bool; 2],
}
