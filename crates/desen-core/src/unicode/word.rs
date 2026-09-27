//! Word boundaries (UAX #29 §4, Unicode 16.0.0).
//!
//! Characters are read as units: a base character with the Extend, Format
//! and ZWJ characters that WB4 attaches to it. Every word boundary is a safe
//! restart point, and so is every paragraph start (after CR, LF or Newline,
//! where WB4 does not attach), which random access restarts from.

use super::props::{
    WordBreak as W, is_complex_context, is_extended_pictographic, is_ideographic_or_hiragana, word_break,
};

/// A word segment: the text between two adjacent word boundaries.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WordSegment<'a> {
    /// The byte offset of the segment in the text.
    pub offset: usize,
    /// The segment's text.
    pub text: &'a str,
    /// Whether the segment is a word rather than spaces, punctuation or
    /// symbols: the classification `Intl.Segmenter`'s `isWordLike` reports
    /// (see [`last_unit_word_like`]).
    pub word_like: bool,
}

impl WordSegment<'_> {
    /// The byte offset just past the segment.
    pub fn end(&self) -> usize {
        self.offset + self.text.len()
    }
}

/// The word segments of `text` in order.
pub fn words(text: &str) -> Words<'_> {
    Words { text, at: 0 }
}

/// The word segment that contains the character at `offset`; at or past the
/// end, the last segment. `None` for an empty text. Double-click selection
/// selects this segment (spec schema/02 TX13).
pub fn word_at(text: &str, offset: usize) -> Option<WordSegment<'_>> {
    if text.is_empty() {
        return None;
    }
    let target = super::grapheme::floor_char_boundary(text, offset.min(text.len() - 1));
    let start = paragraph_start(text, target);
    let mut last = None;
    for segment in (Words { text, at: start }) {
        if segment.end() > target {
            return Some(segment);
        }
        last = Some(segment);
    }
    last
}

/// Whether `offset` is a word boundary of `text`. 0 and `text.len()` always
/// are; an offset inside a character or past the end is not.
pub fn is_word_boundary(text: &str, offset: usize) -> bool {
    if offset == 0 || offset == text.len() {
        return true;
    }
    if !text.is_char_boundary(offset) {
        return false;
    }
    let mut at = paragraph_start(text, offset);
    while at < offset {
        at = segment_end(text, at).0;
    }
    at == offset
}

/// The first word boundary after `offset`, or `None` at or past the end.
pub fn next_word_boundary(text: &str, offset: usize) -> Option<usize> {
    if offset >= text.len() {
        return None;
    }
    let mut at = paragraph_start(text, super::grapheme::floor_char_boundary(text, offset));
    loop {
        at = segment_end(text, at).0;
        if at > offset {
            return Some(at);
        }
    }
}

/// The last word boundary before `offset`, or `None` at 0. An offset past
/// the end counts as `text.len()`.
pub fn prev_word_boundary(text: &str, offset: usize) -> Option<usize> {
    let offset = offset.min(text.len());
    if offset == 0 {
        return None;
    }
    let before = super::grapheme::floor_char_boundary(text, offset - 1);
    let mut at = paragraph_start(text, before);
    loop {
        let end = segment_end(text, at).0;
        if end >= offset {
            return Some(at);
        }
        at = end;
    }
}

/// The start of the nearest word-like segment that starts before `offset`,
/// or 0: the caret target of "previous word start" (spec schema/03 I3).
pub fn prev_word_start(text: &str, offset: usize) -> usize {
    let mut limit = offset.min(text.len());
    while limit > 0 {
        let start = paragraph_start(text, super::grapheme::floor_char_boundary(text, limit - 1));
        let found = Words { text, at: start }
            .take_while(|segment| segment.offset < limit)
            .filter(|segment| segment.word_like)
            .last();
        if let Some(segment) = found {
            return segment.offset;
        }
        limit = start;
    }
    0
}

/// The end of the nearest word-like segment that ends after `offset`, or
/// `text.len()`: the caret target of "next word end" (spec schema/03 I3,
/// `macos` and `ios`).
pub fn next_word_end(text: &str, offset: usize) -> usize {
    following_words(text, offset).find(|segment| segment.end() > offset).map_or(text.len(), |s| s.end())
}

/// The start of the nearest word-like segment that starts after `offset`,
/// or `text.len()`: the caret target of "next word start" (spec schema/03
/// I3, other platforms).
pub fn next_word_start(text: &str, offset: usize) -> usize {
    following_words(text, offset).find(|segment| segment.offset > offset).map_or(text.len(), |s| s.offset)
}

/// The word-like segments from the paragraph around `offset` on.
fn following_words(text: &str, offset: usize) -> impl Iterator<Item = WordSegment<'_>> {
    let start = paragraph_start(text, super::grapheme::floor_char_boundary(text, offset));
    Words { text, at: start }.filter(|segment| segment.word_like)
}

/// An iterator over the word segments of a text; see [`words`].
#[derive(Clone, Debug)]
pub struct Words<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Iterator for Words<'a> {
    type Item = WordSegment<'a>;

    fn next(&mut self) -> Option<Self::Item> {
        if self.at >= self.text.len() {
            return None;
        }
        let offset = self.at;
        let (end, word_like) = segment_end(self.text, offset);
        self.at = end;
        Some(WordSegment { offset, text: self.text.get(offset..end).unwrap_or_default(), word_like })
    }
}

/// The last paragraph start at or before `offset` (a char boundary): 0, or a
/// position after LF, Newline, or a CR that no LF follows.
fn paragraph_start(text: &str, offset: usize) -> usize {
    let head = text.get(..offset).unwrap_or_default();
    let mut after = text.get(offset..).and_then(|rest| rest.chars().next());
    for (at, c) in head.char_indices().rev() {
        let ends = match word_break(c) {
            W::Lf | W::Newline => true,
            W::Cr => after != Some('\n'),
            _ => false,
        };
        if ends {
            return at + c.len_utf8();
        }
        after = Some(c);
    }
    0
}

/// A base character and the characters WB4 attaches to it.
#[derive(Clone, Copy)]
struct Unit {
    start: usize,
    end: usize,
    class: W,
    first: char,
    last: char,
    /// Whether any character of the unit is an ideograph or hiragana.
    ideographic: bool,
}

fn unit_at(text: &str, start: usize) -> Option<Unit> {
    let rest = text.get(start..)?;
    let mut chars = rest.char_indices();
    let (_, first) = chars.next()?;
    let class = word_break(first);
    let mut unit = Unit {
        start,
        end: start + first.len_utf8(),
        class,
        first,
        last: first,
        ideographic: is_ideographic_or_hiragana(first),
    };
    if matches!(class, W::Cr | W::Lf | W::Newline) {
        return Some(unit);
    }
    for (at, c) in chars {
        if !matches!(word_break(c), W::Extend | W::Format | W::Zwj) {
            break;
        }
        unit.end = start + at + c.len_utf8();
        unit.last = c;
        unit.ideographic |= is_ideographic_or_hiragana(c);
    }
    Some(unit)
}

fn is_ah_letter(class: W) -> bool {
    matches!(class, W::ALetter | W::HebrewLetter)
}

fn is_mid_letter_q(class: W) -> bool {
    matches!(class, W::MidLetter | W::MidNumLet | W::SingleQuote)
}

fn is_mid_num_q(class: W) -> bool {
    matches!(class, W::MidNum | W::MidNumLet | W::SingleQuote)
}

/// Whether there is a boundary between units `left` and `right` (WB3–WB999).
/// `before` precedes `left` within the segment; `after` follows `right`.
fn breaks(before: Option<W>, left: &Unit, right: &Unit, after: Option<W>, flags: usize) -> bool {
    let (l, r) = (left.class, right.class);
    match (l, r) {
        (W::Cr, W::Lf) => return false,
        (W::Cr | W::Lf | W::Newline, _) | (_, W::Cr | W::Lf | W::Newline) => return true,
        _ => {}
    }
    if word_break(left.last) == W::Zwj && is_extended_pictographic(right.first) {
        return false;
    }
    if word_break(left.last) == W::WSegSpace && r == W::WSegSpace {
        return false;
    }
    let joined = (is_ah_letter(l) && is_ah_letter(r))
        || (is_ah_letter(l) && is_mid_letter_q(r) && after.is_some_and(is_ah_letter))
        || (before.is_some_and(is_ah_letter) && is_mid_letter_q(l) && is_ah_letter(r))
        || (l == W::HebrewLetter && r == W::SingleQuote)
        || (l == W::HebrewLetter && r == W::DoubleQuote && after == Some(W::HebrewLetter))
        || (before == Some(W::HebrewLetter) && l == W::DoubleQuote && r == W::HebrewLetter)
        || (l == W::Numeric && r == W::Numeric)
        || (is_ah_letter(l) && r == W::Numeric)
        || (l == W::Numeric && is_ah_letter(r))
        || (before == Some(W::Numeric) && is_mid_num_q(l) && r == W::Numeric)
        || (l == W::Numeric && is_mid_num_q(r) && after == Some(W::Numeric))
        || (l == W::Katakana && r == W::Katakana)
        || (matches!(l, W::ALetter | W::HebrewLetter | W::Numeric | W::Katakana | W::ExtendNumLet)
            && r == W::ExtendNumLet)
        || (l == W::ExtendNumLet && matches!(r, W::ALetter | W::HebrewLetter | W::Numeric | W::Katakana))
        || (l == W::RegionalIndicator && r == W::RegionalIndicator && flags % 2 == 1);
    !joined
}

/// Whether a segment that ends with `unit` is word-like, following ICU's
/// word break rule statuses (which `isWordLike` reports): the last unit is a
/// letter, a digit, kana, a complex-context letter (Thai, Khmer and others,
/// which ICU counts as letters), or a bare connector (`_`) or apostrophe
/// that WB13a or WB7a joined to what precedes it; or any of its characters
/// is an ideograph or hiragana (ICU's ideograph rule also starts at an
/// attached ideographic mark such as U+16FE4). A connector or apostrophe
/// with attached characters, or one on its own, is not.
fn last_unit_word_like(unit: &Unit, joined: bool) -> bool {
    if unit.ideographic {
        return true;
    }
    match unit.class {
        W::ALetter | W::HebrewLetter | W::Numeric | W::Katakana => true,
        W::ExtendNumLet | W::SingleQuote => joined && unit.end == unit.start + unit.first.len_utf8(),
        W::Extend | W::Format | W::Zwj => false,
        _ => is_complex_context(unit.first),
    }
}

/// The end of the segment that starts at `start` (a boundary or paragraph
/// start), and whether it is word-like.
fn segment_end(text: &str, start: usize) -> (usize, bool) {
    let Some(mut left) = unit_at(text, start) else {
        return (text.len(), false);
    };
    let mut before = None;
    let mut flags = usize::from(left.class == W::RegionalIndicator);
    let mut word_like = last_unit_word_like(&left, false);
    let mut right = unit_at(text, left.end);
    while let Some(unit) = right {
        let next = unit_at(text, unit.end);
        if breaks(before, &left, &unit, next.map(|n| n.class), flags) {
            return (unit.start, word_like);
        }
        word_like = last_unit_word_like(&unit, true);
        flags = if unit.class == W::RegionalIndicator { flags + 1 } else { 0 };
        before = Some(left.class);
        left = unit;
        right = next;
    }
    (text.len(), word_like)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn split(text: &str) -> Vec<String> {
        words(text).map(|s| if s.word_like { format!("{}*", s.text) } else { s.text.to_string() }).collect()
    }

    #[test]
    fn sentences() {
        assert_eq!(
            split("The quick (\"brown\") fox can't jump 32.3 feet, right?"),
            [
                "The*", " ", "quick*", " ", "(", "\"", "brown*", "\"", ")", " ", "fox*", " ", "can't*", " ",
                "jump*", " ", "32.3*", " ", "feet*", ",", " ", "right*", "?"
            ]
        );
        assert_eq!(
            split("İstanbul'da 1.234,56 TL ödedi."),
            ["İstanbul'da*", " ", "1.234,56*", " ", "TL*", " ", "ödedi*", "."]
        );
    }

    #[test]
    fn ignored_characters_attach() {
        assert_eq!(split("a\u{301}b"), ["a\u{301}b*"]);
        assert_eq!(split("\u{301}a"), ["\u{301}", "a*"]);
        assert_eq!(split("a\u{AD}b"), ["a\u{AD}b*"]);
        assert_eq!(split("a.\u{301}b"), ["a.\u{301}b*"]);
        assert_eq!(split("\n\u{301}"), ["\n", "\u{301}"]);
    }

    #[test]
    fn letters_and_numbers() {
        assert_eq!(split("a1b2"), ["a1b2*"]);
        assert_eq!(split("3.14"), ["3.14*"]);
        assert_eq!(split("3..14"), ["3*", ".", ".", "14*"]);
        assert_eq!(split("e.g."), ["e.g*", "."]);
        assert_eq!(split("a:b"), ["a:b*"]);
        assert_eq!(split("a_b _ __"), ["a_b*", " ", "_", " ", "__*"]);
        assert_eq!(split("a_\u{301} _\u{301}_"), ["a_\u{301}", " ", "_\u{301}_*"]);
    }

    #[test]
    fn hebrew_quotes() {
        assert_eq!(split("\u{5D0}'"), ["\u{5D0}'*"]);
        assert_eq!(split("\u{5D0}'\u{301}"), ["\u{5D0}'\u{301}"]);
        assert_eq!(split("\u{5D0}\"\u{5D1}"), ["\u{5D0}\"\u{5D1}*"]);
        assert_eq!(split("a\"b"), ["a*", "\"", "b*"]);
    }

    #[test]
    fn katakana_and_ideographs() {
        assert_eq!(split("カタカナ"), ["カタカナ*"]);
        assert_eq!(split("カ_a"), ["カ_a*"]);
        assert_eq!(split("漢字"), ["漢*", "字*"]);
        assert_eq!(split("\u{17000}\u{2E80}"), ["\u{17000}*", "\u{2E80}"]);
        assert_eq!(split("ひら"), ["ひ*", "ら*"]);
        // Without a dictionary, complex-context letters are words of their own.
        assert_eq!(split("ไทย ก\u{E34}"), ["ไ*", "ท*", "ย*", " ", "ก\u{E34}*"]);
    }

    #[test]
    fn spaces_emoji_and_flags() {
        assert_eq!(split("a   b"), ["a*", "   ", "b*"]);
        assert_eq!(split("a \u{301} b"), ["a*", " \u{301}", " ", "b*"]);
        assert_eq!(split("🇹🇷🇩🇪🇫"), ["🇹🇷", "🇩🇪", "🇫"]);
        assert_eq!(split("👨\u{200D}👩"), ["👨\u{200D}👩"]);
        assert_eq!(split("a\u{200D}👩"), ["a\u{200D}👩"]);
        assert_eq!(split("\u{200D}ℹ"), ["\u{200D}ℹ*"]);
        assert_eq!(split("\r\n\r\u{2028}"), ["\r\n", "\r", "\u{2028}"]);
    }

    #[test]
    fn word_at_offsets() {
        let text = "hello, wide world";
        let at = |o| word_at(text, o).map(|s| (s.offset, s.text, s.word_like));
        assert_eq!(at(0), Some((0, "hello", true)));
        assert_eq!(at(4), Some((0, "hello", true)));
        assert_eq!(at(5), Some((5, ",", false)));
        assert_eq!(at(6), Some((6, " ", false)));
        assert_eq!(at(9), Some((7, "wide", true)));
        assert_eq!(at(text.len()), Some((12, "world", true)));
        assert_eq!(at(99), Some((12, "world", true)));
        assert_eq!(word_at("", 0), None);
        let multi = "ab\ncd\n";
        assert_eq!(word_at(multi, 4).map(|s| s.text), Some("cd"));
        assert_eq!(word_at(multi, 3).map(|s| s.text), Some("cd"));
        assert_eq!(word_at(multi, 2).map(|s| s.text), Some("\n"));
        assert_eq!(word_at(multi, 6).map(|s| (s.offset, s.text)), Some((5, "\n")));
        assert_eq!(word_at("aé b", 2).map(|s| s.text), Some("aé"));
    }

    #[test]
    fn caret_targets() {
        let text = "hello, wide  world\n\n(ok)";
        // Starts: hello 0, wide 7, world 13, ok 21; ends 5, 11, 18, 23.
        let prev: Vec<usize> = (0..=text.len()).map(|o| prev_word_start(text, o)).collect();
        assert_eq!(prev[0], 0);
        assert_eq!(prev[3], 0);
        assert_eq!(prev[7], 0);
        assert_eq!(prev[8], 7);
        assert_eq!(prev[13], 7);
        assert_eq!(prev[21], 13, "across empty paragraphs");
        assert_eq!(prev[text.len()], 21);
        assert_eq!(next_word_end(text, 0), 5);
        assert_eq!(next_word_end(text, 5), 11);
        assert_eq!(next_word_end(text, 18), 23);
        assert_eq!(next_word_end(text, 23), text.len());
        assert_eq!(next_word_end(text, 99), text.len());
        assert_eq!(next_word_start(text, 0), 7);
        assert_eq!(next_word_start(text, 7), 13);
        assert_eq!(next_word_start(text, 13), 21);
        assert_eq!(next_word_start(text, 21), text.len());
        assert_eq!(prev_word_start("", 5), 0);
        assert_eq!(next_word_end("", 0), 0);
        assert_eq!(next_word_start("  ", 0), 2);
        // Offsets inside a character are rounded down.
        assert_eq!(prev_word_start("aé b", 2), 0);
        assert_eq!(next_word_end("aé b", 2), 3);
    }

    #[test]
    fn random_access_agrees_with_forward_scan() {
        let text = "can't 3.5\r\n🇹🇷🇩🇪🇫 x\u{301}y a.b\u{2028}\u{301}z";
        let mut all = vec![0];
        all.extend(words(text).map(|s| s.end()));
        for offset in 0..=text.len() + 1 {
            assert_eq!(is_word_boundary(text, offset), all.contains(&offset), "{offset}");
            let next = all.iter().copied().find(|&b| b > offset);
            assert_eq!(next_word_boundary(text, offset), next, "next {offset}");
            let prev = all.iter().copied().rev().find(|&b| b < offset.min(text.len()));
            assert_eq!(prev_word_boundary(text, offset), prev, "prev {offset}");
        }
    }
}
