//! The universal interaction behaviors (spec 06 §4–§9, schema/03).
//!
//! Every component here is pure and deterministic: it reads the input
//! message fields, the time `t` of the message and what the runtime tells it
//! about the thing tree through small traits, and returns what the runtime
//! must dispatch or apply. None of them owns things, runs handlers or reads a
//! clock.
//!
//! - `keys`: key names and chords (06 §6.2), `key` and `shortcut` matching
//!   (§6.3), held keys and modifiers (§5.11), release routing (§6.1),
//!   activation keys (§6.7) and the fixed chords of the key chain (§6.6).
//! - `pointer`: the primary-pointer gesture machine for mouse and pen
//!   (§5): capture, SLOP, claims, cancel, click, count, context, back; and
//!   hover transitions (§4.13).
//! - `focus`: Tab order and stops (§7.9), focus scopes (§7.10), request
//!   resolution (§7.3), press focus (§7.4), loss and restore (§7.5),
//!   modality and `focus-visible` (§7.7).
//! - `scroll`: wheel routing, latching and zoom (schema/03 S6, S8), scroll
//!   keys (S9), scrollbars (S12) and the reveal computation (06 §7.8).
//! - `text_edit`: the text input model (schema/03 C17, I1–I10) and the
//!   text-input session data (09 §6).
//! - `constants`: the 07 §17 constants these use.
//!
//! Text offsets are UTF-8 byte offsets into the value unless a name says
//! code points (the text-input protocol) or graphemes (`input.selection`).
//! Positions are logical window px (viewport space) unless stated.

pub mod constants;
pub mod focus;
pub mod keys;
pub mod pointer;
pub mod scroll;
pub mod text_edit;

use desen_frame::Os;

/// Unicode segmentation the components need; the runtime implements it over
/// `crate::unicode` (UAX #29 at the engine's Unicode version).
///
/// Offsets are byte offsets on boundaries of `text`. Implementations may be
/// imperfect: callers sanitize every result, so a wrong answer never panics
/// or loops.
pub trait Segmenter {
    /// The first extended grapheme cluster boundary after `offset`, or
    /// `text.len()`.
    fn next_grapheme(&self, text: &str, offset: usize) -> usize;
    /// The last extended grapheme cluster boundary before `offset`, or 0.
    fn prev_grapheme(&self, text: &str, offset: usize) -> usize;
    /// The first UAX #29 word boundary after `offset`, or `text.len()`.
    fn next_word_boundary(&self, text: &str, offset: usize) -> usize;
    /// The last UAX #29 word boundary before `offset`, or 0.
    fn prev_word_boundary(&self, text: &str, offset: usize) -> usize;
    /// Whether a word segment (the text between two adjacent word
    /// boundaries) is a word: it holds a letter, number or ideograph, not
    /// only spaces or punctuation.
    fn is_word_like(&self, segment: &str) -> bool;
}

/// Unicode character data the components need; the runtime implements it
/// over `crate::unicode`.
pub trait CharData {
    /// The NFC form of `text`.
    fn nfc(&self, text: &str) -> String;
    /// The Unicode simple lowercase mapping.
    fn simple_lowercase(&self, c: char) -> char;
    /// The Unicode simple uppercase mapping.
    fn simple_uppercase(&self, c: char) -> char;
}

/// Whether `os` follows the Apple conventions (`macos`, `ios`): `mod` is
/// `cmd` and the text editing keys of schema/03 I3 are the Apple column.
pub fn is_apple(os: Os) -> bool {
    matches!(os, Os::Macos | Os::Ios)
}

fn floor_char_boundary(text: &str, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while offset > 0 && !text.is_char_boundary(offset) {
        offset -= 1;
    }
    offset
}

fn ceil_char_boundary(text: &str, offset: usize) -> usize {
    let mut offset = offset.min(text.len());
    while offset < text.len() && !text.is_char_boundary(offset) {
        offset += 1;
    }
    offset
}

/// `Segmenter::next_grapheme`, forced to move forward onto a char boundary.
fn next_grapheme(seg: &impl Segmenter, text: &str, offset: usize) -> usize {
    let offset = floor_char_boundary(text, offset);
    if offset >= text.len() {
        return text.len();
    }
    let next = seg.next_grapheme(text, offset);
    if next > offset && next <= text.len() && text.is_char_boundary(next) {
        next
    } else {
        ceil_char_boundary(text, offset + 1)
    }
}

/// `Segmenter::prev_grapheme`, forced to move backward onto a char boundary.
fn prev_grapheme(seg: &impl Segmenter, text: &str, offset: usize) -> usize {
    let offset = floor_char_boundary(text, offset);
    if offset == 0 {
        return 0;
    }
    let prev = seg.prev_grapheme(text, offset);
    if prev < offset && text.is_char_boundary(prev) { prev } else { floor_char_boundary(text, offset - 1) }
}

fn next_word_boundary(seg: &impl Segmenter, text: &str, offset: usize) -> usize {
    let offset = floor_char_boundary(text, offset);
    if offset >= text.len() {
        return text.len();
    }
    let next = seg.next_word_boundary(text, offset);
    if next > offset && next <= text.len() && text.is_char_boundary(next) {
        next
    } else {
        next_grapheme(seg, text, offset)
    }
}

fn prev_word_boundary(seg: &impl Segmenter, text: &str, offset: usize) -> usize {
    let offset = floor_char_boundary(text, offset);
    if offset == 0 {
        return 0;
    }
    let prev = seg.prev_word_boundary(text, offset);
    if prev < offset && text.is_char_boundary(prev) { prev } else { prev_grapheme(seg, text, offset) }
}

/// Snaps `offset` down to a grapheme boundary.
fn floor_grapheme(seg: &impl Segmenter, text: &str, offset: usize) -> usize {
    let offset = floor_char_boundary(text, offset);
    if offset == 0 || offset == text.len() {
        return offset;
    }
    let before = prev_grapheme(seg, text, offset);
    if next_grapheme(seg, text, before) == offset { offset } else { before }
}

/// Snaps `offset` up to a grapheme boundary.
fn ceil_grapheme(seg: &impl Segmenter, text: &str, offset: usize) -> usize {
    let floor = floor_grapheme(seg, text, offset);
    if floor == offset.min(text.len()) { floor } else { next_grapheme(seg, text, floor) }
}

/// Whether `text` is exactly one grapheme.
fn is_single_grapheme(seg: &impl Segmenter, text: &str) -> bool {
    !text.is_empty() && next_grapheme(seg, text, 0) == text.len()
}

/// The number of graphemes in `text`.
fn grapheme_count(seg: &impl Segmenter, text: &str) -> usize {
    let mut count = 0;
    let mut offset = 0;
    while offset < text.len() {
        offset = next_grapheme(seg, text, offset);
        count += 1;
    }
    count
}

/// The byte offset of grapheme index `index`, clamped to the end.
fn grapheme_offset(seg: &impl Segmenter, text: &str, index: usize) -> usize {
    let mut offset = 0;
    for _ in 0..index {
        if offset >= text.len() {
            break;
        }
        offset = next_grapheme(seg, text, offset);
    }
    offset
}

#[cfg(test)]
pub(crate) mod testing {
    //! A small Unicode fake: a grapheme is a char plus following combining
    //! marks (U+0300–U+036F); words are runs of alphanumerics, runs of
    //! whitespace, or single other chars.

    use super::{CharData, Segmenter};

    pub struct FakeUnicode;

    fn is_mark(c: char) -> bool {
        ('\u{300}'..='\u{36f}').contains(&c)
    }

    #[derive(PartialEq, Clone, Copy)]
    enum Class {
        Word,
        Space,
        Other,
    }

    fn class(c: char) -> Class {
        if c.is_alphanumeric() {
            Class::Word
        } else if c.is_whitespace() {
            Class::Space
        } else {
            Class::Other
        }
    }

    impl Segmenter for FakeUnicode {
        fn next_grapheme(&self, text: &str, offset: usize) -> usize {
            let mut chars = text[offset..].char_indices();
            if chars.next().is_none() {
                return text.len();
            }
            for (i, c) in chars {
                if !is_mark(c) {
                    return offset + i;
                }
            }
            text.len()
        }

        fn prev_grapheme(&self, text: &str, offset: usize) -> usize {
            for (i, c) in text[..offset].char_indices().rev() {
                if !is_mark(c) {
                    return i;
                }
            }
            0
        }

        fn next_word_boundary(&self, text: &str, offset: usize) -> usize {
            let mut chars = text[offset..].char_indices();
            let Some((_, first)) = chars.next() else { return text.len() };
            let first_class = class(first);
            for (i, c) in chars {
                if is_mark(c) {
                    continue;
                }
                if first_class == Class::Other || class(c) != first_class {
                    return offset + i;
                }
            }
            text.len()
        }

        fn prev_word_boundary(&self, text: &str, offset: usize) -> usize {
            let mut chars = text[..offset].char_indices().rev().filter(|&(_, c)| !is_mark(c));
            let Some((mut start, last)) = chars.next() else { return 0 };
            let last_class = class(last);
            if last_class == Class::Other {
                return start;
            }
            for (i, c) in chars {
                if class(c) != last_class {
                    return start;
                }
                start = i;
            }
            start
        }

        fn is_word_like(&self, segment: &str) -> bool {
            segment.chars().any(char::is_alphanumeric)
        }
    }

    impl CharData for FakeUnicode {
        fn nfc(&self, text: &str) -> String {
            text.replace("e\u{301}", "\u{e9}")
        }

        fn simple_lowercase(&self, c: char) -> char {
            let mut lower = c.to_lowercase();
            match (lower.next(), lower.next()) {
                (Some(l), None) => l,
                _ => c,
            }
        }

        fn simple_uppercase(&self, c: char) -> char {
            let mut upper = c.to_uppercase();
            match (upper.next(), upper.next()) {
                (Some(u), None) => u,
                _ => c,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::testing::FakeUnicode;
    use super::*;

    /// A segmenter that answers nonsense, to show callers stay sane.
    struct Broken;

    impl Segmenter for Broken {
        fn next_grapheme(&self, _: &str, _: usize) -> usize {
            usize::MAX
        }
        fn prev_grapheme(&self, _: &str, offset: usize) -> usize {
            offset + 7
        }
        fn next_word_boundary(&self, _: &str, offset: usize) -> usize {
            offset
        }
        fn prev_word_boundary(&self, _: &str, _: usize) -> usize {
            1
        }
        fn is_word_like(&self, _: &str) -> bool {
            true
        }
    }

    #[test]
    fn broken_segmenter_still_moves_by_chars() {
        let text = "aé€";
        assert_eq!(next_grapheme(&Broken, text, 0), 1);
        assert_eq!(next_grapheme(&Broken, text, 1), 3);
        assert_eq!(next_grapheme(&Broken, text, 99), text.len());
        assert_eq!(prev_grapheme(&Broken, text, 6), 3);
        assert_eq!(prev_grapheme(&Broken, text, 2), 0);
        assert_eq!(next_word_boundary(&Broken, text, 3), 6);
        assert_eq!(prev_word_boundary(&Broken, text, 6), 1);
        assert_eq!(grapheme_count(&Broken, text), 3);
        assert_eq!(grapheme_offset(&Broken, text, 2), 3);
        assert_eq!(grapheme_offset(&Broken, text, 9), 6);
    }

    #[test]
    fn fake_segments_graphemes_and_words() {
        let text = "ae\u{301}b cd,";
        assert_eq!(next_grapheme(&FakeUnicode, text, 1), 4);
        assert_eq!(prev_grapheme(&FakeUnicode, text, 4), 1);
        assert_eq!(floor_grapheme(&FakeUnicode, text, 2), 1);
        assert_eq!(ceil_grapheme(&FakeUnicode, text, 2), 4);
        assert_eq!(ceil_grapheme(&FakeUnicode, text, 4), 4);
        assert_eq!(grapheme_count(&FakeUnicode, text), 7);
        assert_eq!(next_word_boundary(&FakeUnicode, text, 0), 5);
        assert_eq!(next_word_boundary(&FakeUnicode, text, 5), 6);
        assert_eq!(prev_word_boundary(&FakeUnicode, text, 8), 6);
        assert!(is_single_grapheme(&FakeUnicode, "e\u{301}"));
        assert!(!is_single_grapheme(&FakeUnicode, "ab"));
        assert!(is_apple(Os::Ios) && !is_apple(Os::Windows));
    }
}
