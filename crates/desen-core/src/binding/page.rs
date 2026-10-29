//! Pagination positions belong to one source/tuple (04 §12.4). They are
//! neither a shared cache nor a second declaration or JSON model.

use super::pointer::Pointer;
use super::tree::{JsonKind, JsonNode};
use crate::value::Value;

#[derive(Debug, Clone, PartialEq)]
pub enum PagePosition {
    Start,
    Cursor(Value),
    Offset(u64),
    Number(u64),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum PageKind {
    Cursor,
    Offset,
    Number,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Page {
    pub kind: PageKind,
    pub param: String,
    pub size: Option<u64>,
    pub size_param: Option<String>,
    pub items: Pointer,
    pub next: Option<Pointer>,
}

impl Page {
    /// Called only after EntryCheck has validated native binding fields.
    pub(crate) fn read(node: &JsonNode) -> Option<Self> {
        let text = |name| node.get(name)?.as_str().map(str::to_string);
        let kind = match text("kind")?.as_str() {
            "cursor" => PageKind::Cursor,
            "offset" => PageKind::Offset,
            "page" => PageKind::Number,
            _ => return None,
        };
        Some(Self {
            kind,
            param: text("param")?,
            size: match node.get("size").map(|node| &node.kind) {
                Some(JsonKind::Number(value)) => Some(*value as u64),
                _ => None,
            },
            size_param: text("sizeParam"),
            items: Pointer::parse(text("items").as_deref().unwrap_or(""))?,
            next: text("next").and_then(|text| Pointer::parse(&text)),
        })
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct PageReply {
    pub value: Value,
    pub more: bool,
    pub next: Option<PagePosition>,
}
