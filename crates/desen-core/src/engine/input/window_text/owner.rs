//! One window selection stores positions and native member identities, never text.
use super::*;
use crate::base::hash::{WordMap, WordSet};
use crate::text::selection::{End, Range};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Position {
    pub thing: ThingId,
    pub grapheme: usize,
}
#[derive(Clone, Copy)]
struct Span {
    anchor: Position,
    focus: Position,
}

pub(super) struct Selection {
    pub scope: ThingId,
    pub lease: u64,
    pub anchor: Position,
    pub focus: Position,
    pub touch: bool,
    members: Vec<ThingId>,
    indices: WordMap<ThingId, usize>,
}
impl Selection {
    pub fn new(scope: ThingId, lease: u64, members: Vec<ThingId>, anchor: Position) -> Option<Self> {
        let indices: WordMap<_, _> = members.iter().enumerate().map(|(i, &thing)| (thing, i)).collect();
        if !indices.contains_key(&anchor.thing) {
            return None;
        }
        Some(Self { scope, lease, anchor, focus: anchor, touch: false, members, indices })
    }
    pub fn members(&self) -> &[ThingId] {
        &self.members
    }
    pub fn contains(&self, thing: ThingId) -> bool {
        self.indices.contains_key(&thing)
    }
    fn endpoints(&self, span: Span) -> Option<((usize, Position), (usize, Position))> {
        let a = (*self.indices.get(&span.anchor.thing)?, span.anchor);
        let f = (*self.indices.get(&span.focus.thing)?, span.focus);
        Some(if (a.0, a.1.grapheme) <= (f.0, f.1.grapheme) { (a, f) } else { (f, a) })
    }
    fn at(&self, span: Span, index: usize) -> Option<Range> {
        let ((from, a), (to, b)) = self.endpoints(span)?;
        if index < from || index > to || from == to && a.grapheme == b.grapheme {
            return None;
        }
        let start = if index == from { a.grapheme } else { 0 };
        let end = if index == to { End::Grapheme(b.grapheme) } else { End::TextEnd };
        let handles = [self.touch && index == from, self.touch && index == to];
        if end == End::Grapheme(start) && !handles.iter().any(|shown| *shown) {
            None
        } else {
            Some(Range { start, end, handles })
        }
    }
    pub fn ends(&self) -> Option<(Position, Position)> {
        self.endpoints(Span { anchor: self.anchor, focus: self.focus }).map(|(a, b)| (a.1, b.1))
    }
    pub fn set_touch(&mut self, touch: bool) -> Vec<(ThingId, Option<Range>)> {
        if self.touch == touch {
            return Vec::new();
        }
        let Some((a, b)) = self.ends() else {
            self.touch = touch;
            return Vec::new();
        };
        self.touch = touch;
        let mut out = vec![(a.thing, self.range(a.thing))];
        if a.thing != b.thing {
            out.push((b.thing, self.range(b.thing)));
        }
        out
    }
    pub fn range(&self, thing: ThingId) -> Option<Range> {
        self.at(Span { anchor: self.anchor, focus: self.focus }, *self.indices.get(&thing)?)
    }
    /// Only entering/leaving members plus the endpoint members are writes.
    /// An unchanged full interior is never revisited for every pointer move.
    pub fn focus(&mut self, focus: Position) -> Vec<(ThingId, Option<Range>)> {
        self.span(self.anchor, focus)
    }
    pub fn before(&self, a: Position, b: Position) -> bool {
        match (self.indices.get(&a.thing), self.indices.get(&b.thing)) {
            (Some(a_index), Some(b_index)) => (a_index, a.grapheme) < (b_index, b.grapheme),
            _ => false,
        }
    }
    pub fn span(&mut self, anchor: Position, focus: Position) -> Vec<(ThingId, Option<Range>)> {
        if !self.indices.contains_key(&anchor.thing)
            || !self.indices.contains_key(&focus.thing)
            || self.anchor == anchor && self.focus == focus
        {
            return Vec::new();
        }
        let old = Span { anchor: self.anchor, focus: self.focus };
        let new = Span { anchor, focus };
        let mut changed = WordSet::default();
        let old_span = self.endpoints(old).map(|(a, b)| (a.0, b.0));
        let new_span = self.endpoints(new).map(|(a, b)| (a.0, b.0));
        if let (Some((a, b)), Some((c, d))) = (old_span, new_span) {
            for edge in [a, b, c, d] {
                changed.insert(edge);
            }
            if a < c {
                for i in a..(b + 1).min(c) {
                    changed.insert(i);
                }
            }
            if b > d {
                for i in a.max(d + 1)..=b {
                    changed.insert(i);
                }
            }
            if c < a {
                for i in c..(d + 1).min(a) {
                    changed.insert(i);
                }
            }
            if d > b {
                for i in c.max(b + 1)..=d {
                    changed.insert(i);
                }
            }
        }
        let mut changes = Vec::new();
        for index in changed {
            let before = self.at(old, index);
            let after = self.at(new, index);
            if before != after {
                changes.push((self.members[index], after));
            }
        }
        self.anchor = anchor;
        self.focus = focus;
        changes
    }
    pub fn clear(&self) -> Vec<(ThingId, Option<Range>)> {
        let span = Span { anchor: self.anchor, focus: self.focus };
        let Some((a, b)) = self.endpoints(span) else { return Vec::new() };
        (a.0..=b.0).filter(|&i| self.at(span, i).is_some()).map(|i| (self.members[i], None)).collect()
    }
    /// Invoked only by actual Copy or the one post-press M2 snapshot.
    /// The reader excludes hidden/culled/exiting/native-invalid members.
    pub fn copy(&self, mut read: impl FnMut(ThingId) -> Option<Rc<str>>) -> Option<String> {
        let span = Span { anchor: self.anchor, focus: self.focus };
        let (a, b) = self.endpoints(span)?;
        let mut out = String::new();
        for i in a.0..=b.0 {
            let Some(range) = self.at(span, i) else { continue };
            let Some(text) = read(self.members[i]) else { continue };
            let start = crate::unicode::grapheme_boundaries(&text).nth(range.start).unwrap_or(text.len());
            let end = match range.end {
                End::TextEnd => text.len(),
                End::Grapheme(end) => {
                    crate::unicode::grapheme_boundaries(&text).nth(end).unwrap_or(text.len())
                }
            };
            if start >= end {
                continue;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(&text[start..end]);
        }
        (!out.is_empty()).then_some(out)
    }
}

#[cfg(test)]
impl Selection {
    pub(super) fn oracle_snapshot(
        &self,
        thing: &mut impl FnMut(ThingId) -> crate::runtime::OracleValue,
    ) -> crate::runtime::OracleValue {
        use crate::runtime::oracle::{boolean, record, sequence, uint};
        record([
            ("scope", thing(self.scope)),
            ("lease", uint(self.lease)),
            ("anchor", oracle_position(self.anchor, thing)),
            ("focus", oracle_position(self.focus, thing)),
            ("touch", boolean(self.touch)),
            ("members", sequence(self.members.iter().copied().map(thing))),
        ])
    }
}
#[cfg(test)]
pub(super) fn oracle_position(
    p: Position,
    thing: &mut impl FnMut(ThingId) -> crate::runtime::OracleValue,
) -> crate::runtime::OracleValue {
    use crate::runtime::oracle::{record, uint};
    record([("thing", thing(p.thing)), ("grapheme", uint(p.grapheme as u64))])
}
