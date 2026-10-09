//! Text helpers: interpolation writing (spec 05 §11) and the grapheme
//! rules of the text functions (05 §14.7).

use std::cell::OnceCell;

use super::env::{EvalError, EvalResult};
use super::ops::kind_name;
use crate::base::number::format_number;
use crate::unicode::{Graphemes, grapheme_boundaries, graphemes, is_grapheme_boundary};
use crate::value::{Color, Value};

/// How a value is written inside a text (05 §11 item 2): text as is,
/// `none` as `""`, numbers positionally, symbols by name, paths dotted and
/// colors as `#RRGGBB` or `#RRGGBBAA`. Other kinds are R7006.
pub fn text_of(value: &Value) -> EvalResult<String> {
    Ok(match value {
        Value::Text(text) => text.to_string(),
        Value::None => String::new(),
        Value::Number(x) => positional(*x),
        Value::Symbol(name) => name.to_string(),
        Value::Path(path) => path.to_string(),
        Value::Color(color) => color_text(*color),
        other => {
            return Err(EvalError::new(
                "R7006",
                format!("A {} cannot be written in a text.", kind_name(other)),
            ));
        }
    })
}

/// The shortest decimal that reads back as `x`, written positionally:
/// never with an exponent, `-` for negatives, `.` as the separator.
pub fn positional(x: f64) -> String {
    let text = format_number(x);
    let Some((mantissa, exponent)) = text.split_once('e') else {
        return text;
    };
    let (sign, mantissa) = match mantissa.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", mantissa),
    };
    let digits: String = mantissa.chars().filter(char::is_ascii_digit).collect();
    let exponent: i64 = exponent.trim_start_matches('+').parse().unwrap_or(0);
    // The mantissa has one digit before its point.
    let point = exponent + 1;
    let len = digits.len() as i64;
    let mut out = String::from(sign);
    if point >= len {
        out.push_str(&digits);
        out.extend(std::iter::repeat_n('0', (point - len) as usize));
    } else if point <= 0 {
        out.push_str("0.");
        out.extend(std::iter::repeat_n('0', (-point) as usize));
        out.push_str(&digits);
    } else {
        let (whole, fraction) = digits.split_at(point as usize);
        out.push_str(whole);
        out.push('.');
        out.push_str(fraction);
    }
    out
}

/// `#RRGGBB`, or `#RRGGBBAA` below full alpha, in uppercase.
pub fn color_text(color: Color) -> String {
    if color.a == 255 {
        format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
    } else {
        format!("#{:02X}{:02X}{:02X}{:02X}", color.r, color.g, color.b, color.a)
    }
}

/// The Unicode White_Space property (PropList.txt, stable since 6.0).
pub fn is_white_space(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{D}'
            | '\u{20}'
            | '\u{85}'
            | '\u{A0}'
            | '\u{1680}'
            | '\u{2000}'..='\u{200A}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
    )
}

#[cfg(test)]
thread_local! {
    static BOUNDARY_INDEXES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static BOUNDARY_WALKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// A text's aligned matching, with an index only when grapheme positions
/// are needed.
pub(crate) struct Aligned<'a> {
    text: &'a str,
    boundaries: OnceCell<Vec<usize>>,
}

impl<'a> Aligned<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Aligned { text, boundaries: OnceCell::new() }
    }

    fn index(&self) -> &[usize] {
        self.boundaries.get_or_init(|| {
            #[cfg(test)]
            BOUNDARY_INDEXES.with(|count| count.set(count.get() + 1));
            grapheme_boundaries(self.text).collect()
        })
    }

    pub(crate) fn is_boundary(&self, offset: usize) -> bool {
        self.boundaries.get().map_or_else(
            || is_grapheme_boundary(self.text, offset),
            |boundaries| boundaries.binary_search(&offset).is_ok(),
        )
    }

    /// The number of graphemes.
    pub(crate) fn count(&self) -> usize {
        self.index().len().saturating_sub(1)
    }

    /// The grapheme index of a boundary offset.
    pub(crate) fn index_of_offset(&self, offset: usize) -> usize {
        self.index().partition_point(|&b| b < offset)
    }

    /// The byte offset of grapheme boundary `index` (clamped to the end).
    pub(crate) fn offset(&self, index: usize) -> usize {
        self.index().get(index).copied().unwrap_or(self.text.len())
    }

    /// The first occurrence of a non-empty `part` at or after byte `from`
    /// that starts and ends on grapheme boundaries.
    pub(crate) fn find(&self, part: &str, from: usize) -> Option<usize> {
        Matcher::new(self).find(part, from)
    }

    /// Every non-overlapping aligned occurrence of a non-empty `part`, from
    /// the left, as byte ranges.
    pub(crate) fn occurrences(&self, part: &str) -> Vec<(usize, usize)> {
        let mut matcher = Matcher::new(self);
        let mut out = Vec::new();
        let mut at = 0;
        while let Some(found) = matcher.find(part, at) {
            out.push((found, found + part.len()));
            at = found + part.len();
        }
        out
    }
}

/// Boundary tests at increasing offsets walk each cluster at most once.
/// Random access at every candidate could repeatedly scan the context of
/// a long regional-indicator run (GB12–GB13).
struct BoundaryCursor<'a> {
    clusters: Graphemes<'a>,
    at: usize,
}

impl<'a> BoundaryCursor<'a> {
    fn new(text: &'a str) -> Self {
        BoundaryCursor { clusters: graphemes(text), at: 0 }
    }

    fn is_boundary(&mut self, offset: usize) -> bool {
        while self.at < offset {
            let Some((at, cluster)) = self.clusters.next() else { return false };
            #[cfg(test)]
            BOUNDARY_WALKS.with(|count| count.set(count.get() + 1));
            self.at = at + cluster.len();
        }
        self.at == offset
    }
}

struct Matcher<'s, 't> {
    text: &'t str,
    index: Option<&'s [usize]>,
    starts: BoundaryCursor<'t>,
    ends: BoundaryCursor<'t>,
}

impl<'s, 't> Matcher<'s, 't> {
    fn new(aligned: &'s Aligned<'t>) -> Self {
        Matcher {
            text: aligned.text,
            index: aligned.boundaries.get().map(Vec::as_slice),
            starts: BoundaryCursor::new(aligned.text),
            ends: BoundaryCursor::new(aligned.text),
        }
    }

    fn find(&mut self, part: &str, from: usize) -> Option<usize> {
        if part.is_empty() {
            return None;
        }
        let mut at = from;
        while at <= self.text.len() {
            let rest = self.text.get(at..)?;
            let found = at + rest.find(part)?;
            let boundary = match self.index {
                Some(index) => {
                    index.binary_search(&found).is_ok() && index.binary_search(&(found + part.len())).is_ok()
                }
                None => self.starts.is_boundary(found) && self.ends.is_boundary(found + part.len()),
            };
            if boundary {
                return Some(found);
            }
            // Retry one character further; an unaligned match may hide an
            // aligned one that overlaps it.
            let step = self.text.get(found..).and_then(|s| s.chars().next()).map_or(1, char::len_utf8);
            at = found + step;
        }
        None
    }
}

/// The graphemes of a text as separate texts.
pub(crate) fn grapheme_texts(text: &str) -> Vec<Value> {
    graphemes(text).map(|(_, g)| Value::Text(g.into())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The full boundary index's matching rule, independent of the cursors.
    fn indexed_find(text: &str, index: &[usize], part: &str, from: usize) -> Option<usize> {
        if part.is_empty() {
            return None;
        }
        let mut at = from;
        while at <= text.len() {
            let found = at + text.get(at..)?.find(part)?;
            if index.binary_search(&found).is_ok() && index.binary_search(&(found + part.len())).is_ok() {
                return Some(found);
            }
            at = found + text.get(found..)?.chars().next()?.len_utf8();
        }
        None
    }

    #[test]
    fn aligned_matching_builds_an_index_only_for_grapheme_positions() {
        for text in [
            "",
            "a.b..c",
            "a\r\n\n\r",
            "a\0\u{301}b",
            "e\u{301}e",
            "\u{600}aab",
            "\u{1100}\u{1161}\u{11A8}x",
            "🇹🇷🇩🇪🇫",
            "👨\u{200D}👩\u{200D}👧x",
            "👍\u{301}\u{200D}❤\u{FE0F}x",
            "\u{915}\u{93C}\u{200D}\u{94D}\u{937}x",
            "\u{915}\u{93E}x",
        ] {
            let index: Vec<_> = grapheme_boundaries(text).collect();
            let chars: Vec<_> = text.char_indices().map(|(at, _)| at).chain([text.len()]).collect();
            BOUNDARY_INDEXES.with(|count| count.set(0));
            let aligned = Aligned::new(text);
            for offset in 0..=text.len() + 1 {
                assert_eq!(aligned.is_boundary(offset), index.binary_search(&offset).is_ok());
            }
            for (i, &start) in chars.iter().enumerate() {
                for &end in &chars[i..] {
                    let part = &text[start..end];
                    for from in 0..=text.len() + 1 {
                        assert_eq!(aligned.find(part, from), indexed_find(text, &index, part, from));
                    }
                    let mut expected = Vec::new();
                    let mut from = 0;
                    while let Some(at) = indexed_find(text, &index, part, from) {
                        expected.push((at, at + part.len()));
                        from = at + part.len();
                    }
                    assert_eq!(aligned.occurrences(part), expected);
                }
            }
            assert_eq!(BOUNDARY_INDEXES.with(std::cell::Cell::get), 0, "matching indexed {text:?}");
            assert_eq!(aligned.count(), index.len() - 1);
            for offset in 0..=text.len() + 1 {
                assert_eq!(aligned.index_of_offset(offset), index.partition_point(|&b| b < offset));
            }
            for at in 0..=index.len() + 1 {
                assert_eq!(aligned.offset(at), index.get(at).copied().unwrap_or(text.len()));
            }
            assert_eq!(BOUNDARY_INDEXES.with(std::cell::Cell::get), 1, "positions share one index");
        }
        assert_eq!(Aligned::new("\r\nx").find("\r", 0), None);
        assert_eq!(Aligned::new("e\u{301}e").find("e", 0), Some(3));
        assert_eq!(Aligned::new("🇹🇹🇹").find("🇹", 0), Some(8));
        assert_eq!(Aligned::new("👨\u{200D}👩x").find("👩", 0), None);
    }

    #[test]
    fn aligned_search_walks_regional_indicator_context_once() {
        let text = "🇹".repeat(2049);
        let clusters = graphemes(&text).count();
        BOUNDARY_INDEXES.with(|count| count.set(0));
        BOUNDARY_WALKS.with(|count| count.set(0));
        let aligned = Aligned::new(&text);
        assert_eq!(aligned.find("🇹", 0), Some(2048 * "🇹".len()));
        assert!(BOUNDARY_WALKS.with(std::cell::Cell::get) <= 2 * clusters);
        BOUNDARY_WALKS.with(|count| count.set(0));
        let matches = aligned.occurrences("🇹🇹");
        let expected: Vec<_> = (0..1024).map(|i| (i * 8, (i + 1) * 8)).collect();
        assert_eq!(matches, expected);
        assert!(BOUNDARY_WALKS.with(std::cell::Cell::get) <= 2 * clusters);
        assert_eq!(BOUNDARY_INDEXES.with(std::cell::Cell::get), 0, "search needs no full index");
    }
}
