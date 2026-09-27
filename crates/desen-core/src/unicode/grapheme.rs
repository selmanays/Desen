//! Extended grapheme clusters (UAX #29 §3, Unicode 16.0.0).
//!
//! Every boundary is a safe restart point: no rule looks back across a
//! boundary (the sequences GB9c, GB11 and GB12–GB13 look back over never
//! contain one). So the forward scan starts fresh at each cluster, and random
//! access walks back only to the nearest boundary that the two adjacent
//! characters decide on their own.

use super::props::{
    GraphemeBreak as G, IndicConjunctBreak as Incb, grapheme_break, indic_conjunct_break,
    is_extended_pictographic,
};

/// The grapheme clusters of `text`, each with its byte offset.
pub fn graphemes(text: &str) -> Graphemes<'_> {
    Graphemes { text, front: 0, back: text.len() }
}

/// The number of grapheme clusters in `text`.
pub fn grapheme_count(text: &str) -> usize {
    graphemes(text).count()
}

/// Every grapheme boundary of `text` in increasing order: 0, the start of
/// each later cluster, and `text.len()`. An empty text has the one boundary 0.
pub fn grapheme_boundaries(text: &str) -> impl Iterator<Item = usize> + '_ {
    let starts = graphemes(text).map(|(offset, _)| offset).skip(1);
    core::iter::once(0).chain(starts).chain((!text.is_empty()).then_some(text.len()))
}

/// Whether `offset` is a grapheme boundary of `text`. 0 and `text.len()`
/// always are; an offset inside a character or past the end is not.
pub fn is_grapheme_boundary(text: &str, offset: usize) -> bool {
    if offset == 0 || offset == text.len() {
        return true;
    }
    if !text.is_char_boundary(offset) {
        return false;
    }
    let mut at = safe_start(text, offset);
    while at < offset {
        at = cluster_end(text, at);
    }
    at == offset
}

/// The first grapheme boundary after `offset`, or `None` at or past the end.
pub fn next_grapheme_boundary(text: &str, offset: usize) -> Option<usize> {
    if offset >= text.len() {
        return None;
    }
    let mut at = safe_start(text, floor_char_boundary(text, offset));
    loop {
        at = cluster_end(text, at);
        if at > offset {
            return Some(at);
        }
    }
}

/// The last grapheme boundary before `offset`, or `None` at 0. An offset
/// past the end counts as `text.len()`.
pub fn prev_grapheme_boundary(text: &str, offset: usize) -> Option<usize> {
    let offset = offset.min(text.len());
    if offset == 0 {
        return None;
    }
    let before = floor_char_boundary(text, offset - 1);
    let mut at = safe_start(text, before);
    loop {
        let end = cluster_end(text, at);
        if end >= offset {
            return Some(at);
        }
        at = end;
    }
}

/// An iterator over the grapheme clusters of a text; see [`graphemes`].
#[derive(Clone, Debug)]
pub struct Graphemes<'a> {
    text: &'a str,
    front: usize,
    back: usize,
}

impl<'a> Iterator for Graphemes<'a> {
    type Item = (usize, &'a str);

    fn next(&mut self) -> Option<Self::Item> {
        if self.front >= self.back {
            return None;
        }
        let start = self.front;
        let end = cluster_end(self.text, start).min(self.back);
        self.front = end;
        Some((start, self.text.get(start..end).unwrap_or_default()))
    }
}

impl DoubleEndedIterator for Graphemes<'_> {
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.front >= self.back {
            return None;
        }
        let end = self.back;
        let start = prev_grapheme_boundary(self.text, end).unwrap_or(0).max(self.front);
        self.back = start;
        Some((start, self.text.get(start..end).unwrap_or_default()))
    }
}

pub(super) fn floor_char_boundary(text: &str, offset: usize) -> usize {
    let mut at = offset.min(text.len());
    while !text.is_char_boundary(at) {
        at -= 1;
    }
    at
}

/// The pair rules GB3–GB9b and GB999: whether `a ÷ b` when no longer
/// context applies.
fn pair_breaks(a: G, b: G) -> bool {
    match (a, b) {
        (G::Cr, G::Lf) => false,
        (G::Control | G::Cr | G::Lf, _) | (_, G::Control | G::Cr | G::Lf) => true,
        (G::L, G::L | G::V | G::Lv | G::Lvt) => false,
        (G::Lv | G::V, G::V | G::T) => false,
        (G::Lvt | G::T, G::T) => false,
        (_, G::Extend | G::Zwj | G::SpacingMark) => false,
        (G::Prepend, _) => false,
        _ => true,
    }
}

/// Whether the boundary between `a` and `b` is decided by the two
/// characters alone to be a break, whatever precedes `a`.
fn definite_break(a: char, b: char) -> bool {
    let (ga, gb) = (grapheme_break(a), grapheme_break(b));
    if !pair_breaks(ga, gb) {
        return false;
    }
    let conjunct = indic_conjunct_break(b) == Incb::Consonant
        && matches!(indic_conjunct_break(a), Incb::Extend | Incb::Linker);
    let emoji = ga == G::Zwj && is_extended_pictographic(b);
    let flags = ga == G::RegionalIndicator && gb == G::RegionalIndicator;
    !(conjunct || emoji || flags)
}

/// The last definite boundary at or before `offset` (a char boundary).
fn safe_start(text: &str, offset: usize) -> usize {
    let head = text.get(..offset).unwrap_or_default();
    let mut after = text.get(offset..).and_then(|rest| rest.chars().next());
    for (at, a) in head.char_indices().rev() {
        match after {
            Some(b) if !definite_break(a, b) => after = Some(a),
            _ => return at + a.len_utf8(),
        }
    }
    0
}

/// The state GB9c, GB11 and GB12–GB13 carry through a cluster.
#[derive(Clone, Copy)]
struct Context {
    /// GB9c: `Consonant [Extend Linker]*`, and whether a Linker was seen.
    conjunct: Option<bool>,
    /// GB11: `ExtPict Extend*`, and whether a ZWJ follows it.
    emoji: Option<bool>,
    /// GB12–GB13: the number of regional indicators just before.
    flags: usize,
}

impl Context {
    fn new(c: char, g: G) -> Self {
        let mut context = Context { conjunct: None, emoji: None, flags: 0 };
        context.push(c, g);
        context
    }

    fn push(&mut self, c: char, g: G) {
        self.conjunct = match (indic_conjunct_break(c), self.conjunct) {
            (Incb::Consonant, _) => Some(false),
            (Incb::Linker, Some(_)) => Some(true),
            (Incb::Extend, Some(linked)) => Some(linked),
            _ => None,
        };
        self.emoji = if is_extended_pictographic(c) {
            Some(false)
        } else {
            match (g, self.emoji) {
                (G::Extend, Some(false)) => Some(false),
                (G::Zwj, Some(false)) => Some(true),
                _ => None,
            }
        };
        self.flags = if g == G::RegionalIndicator { self.flags + 1 } else { 0 };
    }

    fn joins(&self, prev: G, c: char, g: G) -> bool {
        (self.conjunct == Some(true) && indic_conjunct_break(c) == Incb::Consonant)
            || (self.emoji == Some(true) && is_extended_pictographic(c))
            || (prev == G::RegionalIndicator && g == G::RegionalIndicator && self.flags % 2 == 1)
    }
}

/// The end of the cluster that starts at `start` (a boundary).
pub(super) fn cluster_end(text: &str, start: usize) -> usize {
    let rest = text.get(start..).unwrap_or_default();
    let mut chars = rest.char_indices();
    let Some((_, first)) = chars.next() else {
        return text.len();
    };
    let mut prev = grapheme_break(first);
    let mut context = Context::new(first, prev);
    for (at, c) in chars {
        let g = grapheme_break(c);
        if pair_breaks(prev, g) && !context.joins(prev, c, g) {
            return start + at;
        }
        context.push(c, g);
        prev = g;
    }
    text.len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(text: &str) -> Vec<&str> {
        graphemes(text).map(|(_, g)| g).collect()
    }

    #[test]
    fn basic_clusters() {
        assert_eq!(split(""), Vec::<&str>::new());
        assert_eq!(split("abc"), ["a", "b", "c"]);
        assert_eq!(split("e\u{301}x"), ["e\u{301}", "x"]);
        assert_eq!(split("\r\n\n\r"), ["\r\n", "\n", "\r"]);
        assert_eq!(split("a\u{0}\u{301}"), ["a", "\u{0}", "\u{301}"]);
        assert_eq!(split("İstanbul"), ["İ", "s", "t", "a", "n", "b", "u", "l"]);
        assert_eq!(split("I\u{307}"), ["I\u{307}"]);
    }

    #[test]
    fn hangul() {
        assert_eq!(split("\u{1100}\u{1161}\u{11A8}"), ["\u{1100}\u{1161}\u{11A8}"]);
        assert_eq!(split("\u{AC00}\u{11A8}\u{1100}"), ["\u{AC00}\u{11A8}", "\u{1100}"]);
        assert_eq!(split("\u{AC01}\u{1161}"), ["\u{AC01}", "\u{1161}"]);
    }

    #[test]
    fn emoji() {
        let family = "👨\u{200D}👩\u{200D}👧\u{200D}👦";
        assert_eq!(split(family), [family]);
        assert_eq!(split("👍🏽👍"), ["👍🏽", "👍"]);
        assert_eq!(split("a\u{200D}👍"), ["a\u{200D}", "👍"]);
        assert_eq!(split("👍\u{301}\u{200D}❤\u{FE0F}"), ["👍\u{301}\u{200D}❤\u{FE0F}"]);
        let england = "🏴\u{E0067}\u{E0062}\u{E0065}\u{E006E}\u{E0067}\u{E007F}";
        assert_eq!(split(england), [england]);
    }

    #[test]
    fn regional_indicators_pair_up() {
        assert_eq!(split("🇹🇷🇩🇪🇫"), ["🇹🇷", "🇩🇪", "🇫"]);
        assert_eq!(split("a🇹🇷🇩"), ["a", "🇹🇷", "🇩"]);
        assert_eq!(split("🇹\u{301}🇷"), ["🇹\u{301}", "🇷"]);
    }

    #[test]
    fn indic_conjuncts() {
        // क्ष: KA VIRAMA SSA is one cluster (GB9c).
        assert_eq!(split("\u{915}\u{94D}\u{937}"), ["\u{915}\u{94D}\u{937}"]);
        // With ZWJ and a nukta between.
        assert_eq!(split("\u{915}\u{93C}\u{200D}\u{94D}\u{937}"), ["\u{915}\u{93C}\u{200D}\u{94D}\u{937}"]);
        // No linker: two clusters.
        assert_eq!(split("\u{915}\u{93C}\u{937}"), ["\u{915}\u{93C}", "\u{937}"]);
        // A linker without a consonant before it does not join.
        assert_eq!(split("a\u{94D}\u{937}"), ["a\u{94D}", "\u{937}"]);
    }

    #[test]
    fn prepend_and_spacing_marks() {
        assert_eq!(split("\u{600}1"), ["\u{600}1"]);
        assert_eq!(split("\u{915}\u{93E}"), ["\u{915}\u{93E}"]);
        assert_eq!(split("\u{600}\n"), ["\u{600}", "\n"]);
    }

    #[test]
    fn boundaries_and_counts() {
        let text = "a🇹🇷e\u{301}\r\n";
        assert_eq!(grapheme_count(text), 4);
        let all: Vec<usize> = grapheme_boundaries(text).collect();
        assert_eq!(all, [0, 1, 9, 12, 14]);
        assert_eq!(grapheme_boundaries("").collect::<Vec<_>>(), [0]);
        for offset in 0..=text.len() + 1 {
            assert_eq!(is_grapheme_boundary(text, offset), all.contains(&offset), "{offset}");
            let next = all.iter().copied().find(|&b| b > offset);
            assert_eq!(next_grapheme_boundary(text, offset), next, "next {offset}");
            let prev = all.iter().copied().rev().find(|&b| b < offset.min(text.len()));
            assert_eq!(prev_grapheme_boundary(text, offset), prev, "prev {offset}");
        }
    }

    #[test]
    fn random_access_agrees_with_forward_scan_in_long_runs() {
        let text = "🇹🇷🇩🇪🇫🇷🇮🇹🇪".to_string() + "\u{915}\u{94D}\u{937}\u{94D}\u{937}" + "a\u{301}\u{301}\u{301}";
        let all: Vec<usize> = grapheme_boundaries(&text).collect();
        for offset in 0..=text.len() {
            assert_eq!(is_grapheme_boundary(&text, offset), all.contains(&offset), "{offset}");
            let next = all.iter().copied().find(|&b| b > offset);
            assert_eq!(next_grapheme_boundary(&text, offset), next, "next {offset}");
            let prev = all.iter().copied().rev().find(|&b| b < offset);
            assert_eq!(prev_grapheme_boundary(&text, offset), prev, "prev {offset}");
        }
    }

    #[test]
    fn reverse_iteration_matches_forward() {
        let text = "x🇹🇷🇩\u{915}\u{94D}\u{937}👨\u{200D}👩e\u{301}\r\n";
        let forward: Vec<_> = graphemes(text).collect();
        let mut backward: Vec<_> = graphemes(text).rev().collect();
        backward.reverse();
        assert_eq!(forward, backward);
        let mut both = graphemes(text);
        assert_eq!(both.next(), Some((0, "x")));
        assert_eq!(both.next_back(), Some((text.len() - 2, "\r\n")));
    }
}
