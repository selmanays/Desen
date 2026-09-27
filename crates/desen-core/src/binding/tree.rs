//! JSON with where each part is in its text: the deploy check locates its
//! diagnostics in `bindings.json` with it (10 §2.2), and a response is
//! decoded from it, so a number knows its token (04 §10: an integer token
//! beyond ±2^53 is `shape`).

use crate::base::json::{self, Json, JsonError, Span};

/// A JSON value and the byte range of its text.
#[derive(Debug, Clone, PartialEq)]
pub struct JsonNode {
    pub kind: JsonKind,
    pub span: Span,
}

#[derive(Debug, Clone, PartialEq)]
pub enum JsonKind {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonNode>),
    /// Members in document order, repeated names included.
    Object(Vec<JsonMember>),
}

/// An object member: its name, where the name is, and its value.
#[derive(Debug, Clone, PartialEq)]
pub struct JsonMember {
    pub name: String,
    pub name_span: Span,
    pub value: JsonNode,
}

/// Parses `text` as one JSON value nesting at most `max_depth` deep.
pub fn parse(text: &str, max_depth: usize) -> Result<JsonNode, JsonError> {
    let (value, spans) = json::parse_with_spans(text, max_depth)?;
    let mut spans = spans.into_iter();
    Ok(locate(value, &mut spans))
}

/// Pairs a value with its spans, which come in document order.
fn locate(value: Json, spans: &mut impl Iterator<Item = Span>) -> JsonNode {
    let span = spans.next().unwrap_or_default();
    let kind = match value {
        Json::Null => JsonKind::Null,
        Json::Bool(b) => JsonKind::Bool(b),
        Json::Number(x) => JsonKind::Number(x),
        Json::String(s) => JsonKind::String(s),
        Json::Array(items) => JsonKind::Array(items.into_iter().map(|item| locate(item, spans)).collect()),
        Json::Object(members) => JsonKind::Object(
            members
                .into_iter()
                .map(|(name, value)| {
                    let name_span = spans.next().unwrap_or_default();
                    JsonMember { name, name_span, value: locate(value, spans) }
                })
                .collect(),
        ),
    };
    JsonNode { kind, span }
}

impl JsonNode {
    pub fn as_str(&self) -> Option<&str> {
        match &self.kind {
            JsonKind::String(s) => Some(s),
            _ => None,
        }
    }

    pub fn members(&self) -> Option<&[JsonMember]> {
        match &self.kind {
            JsonKind::Object(members) => Some(members),
            _ => None,
        }
    }

    pub fn items(&self) -> Option<&[JsonNode]> {
        match &self.kind {
            JsonKind::Array(items) => Some(items),
            _ => None,
        }
    }

    /// The first member named `name`, for an object.
    pub fn member(&self, name: &str) -> Option<&JsonMember> {
        self.members()?.iter().find(|m| m.name == name)
    }

    /// The value of the first member named `name`, for an object.
    pub fn get(&self, name: &str) -> Option<&JsonNode> {
        self.member(name).map(|m| &m.value)
    }

    /// Whether this is a number written as an integer token beyond ±2^53,
    /// which has no exact binary64 (04 §10).
    pub fn is_unsafe_integer(&self, text: &str) -> bool {
        const TWO_TO_53: f64 = 9_007_199_254_740_992.0;
        matches!(self.kind, JsonKind::Number(x) if x.abs() >= TWO_TO_53)
            && text.get(self.span.0..self.span.1).is_some_and(json::has_unsafe_integer)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;

    #[test]
    fn values_know_their_text() {
        let text = r#"{"a": [1, "x"], "b": null}"#;
        let node = parse(text, json::MAX_DEPTH).unwrap();
        let at = |span: Span| &text[span.0..span.1];
        assert_eq!(at(node.span), text);
        let a = node.member("a").unwrap();
        assert_eq!((a.name.as_str(), at(a.name_span), at(a.value.span)), ("a", "\"a\"", "[1, \"x\"]"));
        let items = a.value.items().unwrap();
        assert_eq!((at(items[0].span), at(items[1].span)), ("1", "\"x\""));
        assert_eq!(items[1].as_str(), Some("x"));
        assert_eq!(node.get("b").map(|b| &b.kind), Some(&JsonKind::Null));
        assert_eq!(node.get("c"), None);
    }

    #[test]
    fn finds_unsafe_integer_tokens() {
        let text = "[9007199254740993, 9007199254740992, 9007199254740993.0, 1e300, 12]";
        let node = parse(text, json::MAX_DEPTH).unwrap();
        let unsafe_ones: Vec<bool> =
            node.items().unwrap().iter().map(|n| n.is_unsafe_integer(text)).collect();
        assert_eq!(unsafe_ones, [true, false, false, false, false]);
    }
}
