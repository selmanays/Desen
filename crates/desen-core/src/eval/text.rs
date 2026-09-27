//! Text helpers: interpolation writing (spec 05 §11) and the grapheme
//! rules of the text functions (05 §14.7).

use super::env::{EvalError, EvalResult};
use super::ops::kind_name;
use crate::base::number::format_number;
use crate::unicode::{grapheme_boundaries, graphemes};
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

/// The grapheme boundaries of a text, for aligned matching.
pub(crate) struct Aligned<'a> {
    text: &'a str,
    boundaries: Vec<usize>,
}

impl<'a> Aligned<'a> {
    pub(crate) fn new(text: &'a str) -> Self {
        Aligned { text, boundaries: grapheme_boundaries(text).collect() }
    }

    pub(crate) fn is_boundary(&self, offset: usize) -> bool {
        self.boundaries.binary_search(&offset).is_ok()
    }

    /// The number of graphemes.
    pub(crate) fn count(&self) -> usize {
        self.boundaries.len().saturating_sub(1)
    }

    /// The grapheme index of a boundary offset.
    pub(crate) fn index_of_offset(&self, offset: usize) -> usize {
        self.boundaries.partition_point(|&b| b < offset)
    }

    /// The byte offset of grapheme boundary `index` (clamped to the end).
    pub(crate) fn offset(&self, index: usize) -> usize {
        self.boundaries.get(index).copied().unwrap_or(self.text.len())
    }

    /// The first occurrence of a non-empty `part` at or after byte `from`
    /// that starts and ends on grapheme boundaries.
    pub(crate) fn find(&self, part: &str, from: usize) -> Option<usize> {
        if part.is_empty() {
            return None;
        }
        let mut at = from;
        while at <= self.text.len() {
            let rest = self.text.get(at..)?;
            let found = at + rest.find(part)?;
            if self.is_boundary(found) && self.is_boundary(found + part.len()) {
                return Some(found);
            }
            // Retry one character further; an unaligned match may hide an
            // aligned one that overlaps it.
            let step = self.text.get(found..).and_then(|s| s.chars().next()).map_or(1, char::len_utf8);
            at = found + step;
        }
        None
    }

    /// Every non-overlapping aligned occurrence of a non-empty `part`, from
    /// the left, as byte ranges.
    pub(crate) fn occurrences(&self, part: &str) -> Vec<(usize, usize)> {
        let mut out = Vec::new();
        let mut at = 0;
        while let Some(found) = self.find(part, at) {
            out.push((found, found + part.len()));
            at = found + part.len();
        }
        out
    }
}

/// The graphemes of a text as separate texts.
pub(crate) fn grapheme_texts(text: &str) -> Vec<Value> {
    graphemes(text).map(|(_, g)| Value::Text(g.into())).collect()
}
