//! JSON Pointer (RFC 6901): the `result`, `items`, `next` and `store`
//! pointers of `bindings.json` (spec 04 §11.2, §12.2, §12.4).

use super::tree::{JsonKind, JsonNode};

/// A parsed JSON Pointer: its reference tokens, unescaped. The empty
/// pointer shows the whole document.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Pointer {
    tokens: Vec<String>,
}

impl Pointer {
    /// Reads RFC 6901 text: empty, or `/` and tokens separated by `/`, in
    /// which `~` is written only as `~0` (for `~`) or `~1` (for `/`).
    /// `None` for any other text (D4513).
    pub fn parse(text: &str) -> Option<Pointer> {
        if text.is_empty() {
            return Some(Pointer::default());
        }
        let rest = text.strip_prefix('/')?;
        let mut tokens = Vec::new();
        for raw in rest.split('/') {
            let mut token = String::with_capacity(raw.len());
            let mut chars = raw.chars();
            while let Some(c) = chars.next() {
                if c != '~' {
                    token.push(c);
                    continue;
                }
                match chars.next() {
                    Some('0') => token.push('~'),
                    Some('1') => token.push('/'),
                    _ => return None,
                }
            }
            tokens.push(token);
        }
        Some(Pointer { tokens })
    }

    pub(crate) fn overlaps(&self, other: &Pointer) -> bool {
        self.tokens.starts_with(&other.tokens) || other.tokens.starts_with(&self.tokens)
    }

    /// Whether the pointer shows the whole document.
    pub fn is_whole(&self) -> bool {
        self.tokens.is_empty()
    }

    /// The pointer's RFC 6901 text.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for token in &self.tokens {
            out.push('/');
            out.push_str(&token.replace('~', "~0").replace('/', "~1"));
        }
        out
    }

    /// The value the pointer shows in `json`, or `None` when a step names
    /// no member or item. An object step whose name the object holds more
    /// than once shows nothing, since which member is meant is unknown; an
    /// array step is `0` or a number without a leading zero, and `-` (the
    /// item after the last) shows nothing.
    pub fn resolve<'j>(&self, json: &'j JsonNode) -> Option<&'j JsonNode> {
        let mut at = json;
        for token in &self.tokens {
            at = match &at.kind {
                JsonKind::Object(members) => {
                    let mut found = members.iter().filter(|m| &m.name == token);
                    let member = found.next()?;
                    if found.next().is_some() {
                        return None;
                    }
                    &member.value
                }
                JsonKind::Array(items) => items.get(array_index(token)?)?,
                _ => return None,
            };
        }
        Some(at)
    }
}

fn array_index(token: &str) -> Option<usize> {
    let digits = !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit());
    if !digits || (token.len() > 1 && token.starts_with('0')) {
        return None;
    }
    token.parse().ok()
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]

    use super::*;
    use crate::base::json::MAX_DEPTH;
    use crate::binding::tree::parse;

    #[test]
    fn parses_rfc_6901_text() {
        assert!(Pointer::parse("").unwrap().is_whole());
        for text in ["", "/", "/data", "/a~1b/~0c", "/items/0", "/-"] {
            assert_eq!(Pointer::parse(text).map(|p| p.text()).as_deref(), Some(text));
        }
        for text in ["data", "/a~", "/a~2", "#/data", " /data"] {
            assert!(Pointer::parse(text).is_none(), "{text}");
        }
    }

    /// The examples of RFC 6901 §5.
    #[test]
    fn resolves_the_rfc_examples() {
        let text = r#"{"foo": ["bar", "baz"], "": 0, "a/b": 1, "c%d": 2, "e^f": 3, "g|h": 4, "i\\j": 5,
            "k\"l": 6, " ": 7, "m~n": 8}"#;
        let doc = parse(text, MAX_DEPTH).unwrap();
        let at = |pointer: &str| {
            Pointer::parse(pointer).unwrap().resolve(&doc).map(|node| &text[node.span.0..node.span.1])
        };
        assert_eq!(at(""), Some(text));
        assert_eq!(at("/foo"), Some(r#"["bar", "baz"]"#));
        assert_eq!(at("/foo/0"), Some("\"bar\""));
        let numbers =
            [("/", "0"), ("/a~1b", "1"), ("/c%d", "2"), ("/e^f", "3"), ("/g|h", "4"), ("/i\\j", "5")];
        for (pointer, n) in numbers.into_iter().chain([("/k\"l", "6"), ("/ ", "7"), ("/m~0n", "8")]) {
            assert_eq!(at(pointer), Some(n), "{pointer}");
        }
    }

    #[test]
    fn missing_and_ambiguous_steps_show_nothing() {
        let doc = parse(r#"{"data": [1, 2], "twice": 1, "twice": 2}"#, MAX_DEPTH).unwrap();
        let at = |text: &str| Pointer::parse(text).unwrap().resolve(&doc).map(|node| node.kind.clone());
        assert_eq!(at("/data/1"), Some(JsonKind::Number(2.0)));
        for text in ["/nothing", "/data/2", "/data/-", "/data/01", "/data/x", "/data/0/deeper", "/twice"] {
            assert_eq!(at(text), None, "{text}");
        }
    }
}
