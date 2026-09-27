//! Where a check diagnostic points: the canonical text of its file and the
//! node's document identity (spec 10 §2.2, 08 §6.1).

use std::collections::BTreeMap;

use crate::diag::Location;
use crate::syntax::{Span, SpanKind, span_addr};

/// The canonical text of one checked file and the spans of its nodes.
#[derive(Debug, Clone, Default)]
pub(crate) struct TextMap {
    text: String,
    line_starts: Vec<usize>,
    spans: BTreeMap<(SpanKind, usize), (usize, usize)>,
}

impl TextMap {
    pub fn new(text: String, spans: Vec<Span>) -> Self {
        let mut line_starts = vec![0];
        for (i, b) in text.bytes().enumerate() {
            if b == b'\n' {
                line_starts.push(i + 1);
            }
        }
        let mut map = BTreeMap::new();
        for span in spans {
            // A node printed twice under one address keeps its widest text.
            let slot = map.entry((span.kind, span.addr)).or_insert((span.start, span.end));
            if span.end - span.start > slot.1 - slot.0 {
                *slot = (span.start, span.end);
            }
        }
        TextMap { text, line_starts, spans: map }
    }

    /// A map that knows no node; every lookup fails.
    pub fn empty() -> Self {
        TextMap::default()
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    fn point(&self, offset: usize) -> (u32, u32) {
        let line = match self.line_starts.binary_search(&offset) {
            Ok(i) => i,
            Err(i) => i.saturating_sub(1),
        };
        let start = self.line_starts.get(line).copied().unwrap_or(0);
        let column = self.text.get(start..offset).map_or(0, |s| s.chars().count());
        (u32::try_from(line + 1).unwrap_or(u32::MAX), u32::try_from(column + 1).unwrap_or(u32::MAX))
    }

    pub fn range(&self, start: usize, end: usize) -> Location {
        let (line, column) = self.point(start);
        let (end_line, end_column) = self.point(end);
        Location { line, column, end_line, end_column }
    }

    /// The location of a printed node.
    pub fn find<T>(&self, kind: SpanKind, node: &T) -> Option<Location> {
        self.spans.get(&(kind, span_addr(node))).map(|&(start, end)| self.range(start, end))
    }

    /// The whole text, for a source that is not the printed text.
    pub fn whole(&self) -> Location {
        self.range(0, self.text.trim_end_matches('\n').len())
    }
}

/// Escapes a key text, entry name or copy key for an identity (08 §6.1 item 3).
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '%' => out.push_str("%25"),
            '/' => out.push_str("%2F"),
            '#' => out.push_str("%23"),
            '@' => out.push_str("%40"),
            ':' => out.push_str("%3A"),
            '[' => out.push_str("%5B"),
            ']' => out.push_str("%5D"),
            c => out.push(c),
        }
    }
    out
}

/// `file#a/b/c`, the identity of a thing.
pub(crate) fn thing_identity(file: &str, path: &[&str]) -> String {
    format!("{file}#{}", path.join("/"))
}

/// The identity of an argument or property of a thing.
pub(crate) fn member_identity(thing: &str, key: &str) -> String {
    format!("{thing}@{}", escape(key))
}

/// The identity of a declaration entry of a member.
pub(crate) fn entry_identity(member: &str, name: &str, var: bool) -> String {
    if var { format!("{member}:${}", escape(name)) } else { format!("{member}:{}", escape(name)) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn locations_count_scalar_values() {
        let map = TextMap::new("thing a\n  label: \"é\" x\n".to_string(), Vec::new());
        assert_eq!(map.range(8, 9), Location { line: 2, column: 1, end_line: 2, end_column: 2 });
        // `é` is two bytes and one column.
        let x = map.text().find('x').unwrap();
        assert_eq!(map.range(x, x + 1).column, 14);
    }

    #[test]
    fn identities_escape_their_parts() {
        let thing = thing_identity("screens/drafts.dsn", &["drafts", "save"]);
        assert_eq!(thing, "screens/drafts.dsn#drafts/save");
        assert_eq!(
            member_identity(&thing, "interaction.keyboard.shortcut(\"mod+s\")"),
            "screens/drafts.dsn#drafts/save@interaction.keyboard.shortcut(\"mod+s\")"
        );
        assert_eq!(member_identity("f#a", "logic.when($a, changes)"), "f#a@logic.when($a, changes)");
        assert_eq!(entry_identity("f#a@state.local", "title", true), "f#a@state.local:$title");
        assert_eq!(escape("a/b:c[d]#e@f%"), "a%2Fb%3Ac%5Bd%5D%23e%40f%25");
    }
}
