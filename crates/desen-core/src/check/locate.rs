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
}

pub(crate) use crate::syntax::identity::{entry_identity, member_identity, thing_identity};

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
}
