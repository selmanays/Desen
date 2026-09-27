//! D2108: constants that break a schema format or range (schema/00 §13,
//! 06 §6.2): ranges, `px only` rows, key names, chords, input masks, SVG
//! path data, `https` URLs and the fields of engine records.

use crate::interaction::keys::{ChordError, KeyNameError, parse_chord, parse_key_name};
use crate::interaction::{CharData, Segmenter};
use crate::unicode;
use crate::value::Value;

/// The engine's Unicode data for the key name and chord parsers.
pub(crate) struct UnicodeData;

impl Segmenter for UnicodeData {
    fn next_grapheme(&self, text: &str, offset: usize) -> usize {
        unicode::next_grapheme_boundary(text, offset).unwrap_or(text.len())
    }

    fn prev_grapheme(&self, text: &str, offset: usize) -> usize {
        unicode::prev_grapheme_boundary(text, offset).unwrap_or(0)
    }

    fn next_word_boundary(&self, text: &str, offset: usize) -> usize {
        unicode::next_word_boundary(text, offset).unwrap_or(text.len())
    }

    fn prev_word_boundary(&self, text: &str, offset: usize) -> usize {
        unicode::prev_word_boundary(text, offset).unwrap_or(0)
    }

    fn is_word_like(&self, segment: &str) -> bool {
        segment.chars().any(|c| {
            let category = unicode::general_category(c);
            category.is_letter() || category.is_number()
        })
    }
}

impl CharData for UnicodeData {
    fn nfc(&self, text: &str) -> String {
        unicode::nfc(text)
    }

    // The core has no case tables of its own yet; std's mapping is the
    // Unicode default mapping (a full mapping of one character is simple).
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

fn key_name_message(error: &KeyNameError) -> String {
    match error {
        KeyNameError::Empty => "a key name is never empty".to_string(),
        KeyNameError::NotOneGrapheme => "a key is a named key or exactly one character".to_string(),
        KeyNameError::PlusSign => "the `+` key is written `plus`".to_string(),
        KeyNameError::Whitespace => "the space bar is `Space`".to_string(),
        KeyNameError::NotLowercase { lowercase } => {
            format!("a character key is written in lowercase, `{lowercase}`")
        }
    }
}

/// Why `text` is not a key name, or `None`.
pub(crate) fn key_name_error(text: &str) -> Option<String> {
    parse_key_name(text, &UnicodeData, &UnicodeData).err().map(|e| key_name_message(&e))
}

/// Why `text` is not a chord, or `None`.
pub(crate) fn chord_error(text: &str) -> Option<String> {
    let error = parse_chord(text, &UnicodeData, &UnicodeData).err()?;
    Some(match error {
        ChordError::Empty => "a chord is never empty".to_string(),
        ChordError::EmptyPart { .. } => "a chord has no empty part around `+`".to_string(),
        ChordError::UnknownModifier { suggestion: Some(s), .. } => format!("the modifier is written `{s}`"),
        ChordError::UnknownModifier { .. } => {
            "a modifier is `mod`, `cmd`, `ctrl`, `alt` or `shift`".to_string()
        }
        ChordError::RepeatedModifier { .. } => "a modifier is written twice".to_string(),
        ChordError::ModWithCmdOrCtrl { .. } => "`mod` does not go with `cmd` or `ctrl`".to_string(),
        ChordError::ModifierAsKey { .. } => "a modifier key cannot be the chord's key".to_string(),
        ChordError::Key { error, .. } => key_name_message(&error),
    })
}

/// Why an input mask is malformed (schema/03 `input.formatting.mask`).
pub(crate) fn mask_error(mask: &str) -> Option<String> {
    let mut escaped = false;
    for c in mask.chars() {
        escaped = !escaped && c == '\\';
    }
    escaped.then(|| "a mask cannot end with an escaping `\\`".to_string())
}

/// Why a text is not SVG path data (schema/02 VE2), or `None`.
pub(crate) fn svg_path_error(data: &str) -> Option<String> {
    let bytes = data.as_bytes();
    let mut i = 0;
    let skip = |i: &mut usize| {
        while bytes.get(*i).is_some_and(|b| b.is_ascii_whitespace() || *b == b',') {
            *i += 1;
        }
    };
    let number = |i: &mut usize| -> bool {
        let start = *i;
        if matches!(bytes.get(*i), Some(b'+' | b'-')) {
            *i += 1;
        }
        let mut digits = false;
        while bytes.get(*i).is_some_and(u8::is_ascii_digit) {
            *i += 1;
            digits = true;
        }
        if bytes.get(*i) == Some(&b'.') {
            *i += 1;
            while bytes.get(*i).is_some_and(u8::is_ascii_digit) {
                *i += 1;
                digits = true;
            }
        }
        if digits && matches!(bytes.get(*i), Some(b'e' | b'E')) {
            let save = *i;
            *i += 1;
            if matches!(bytes.get(*i), Some(b'+' | b'-')) {
                *i += 1;
            }
            let mut exp = false;
            while bytes.get(*i).is_some_and(u8::is_ascii_digit) {
                *i += 1;
                exp = true;
            }
            if !exp {
                *i = save;
            }
        }
        if !digits {
            *i = start;
        }
        digits
    };
    skip(&mut i);
    if i >= bytes.len() {
        return Some("path data is empty".to_string());
    }
    let mut first = true;
    while i < bytes.len() {
        let Some(&command) = bytes.get(i) else { break };
        let arity = match command.to_ascii_uppercase() {
            b'M' | b'L' | b'T' => 2,
            b'H' | b'V' => 1,
            b'C' => 6,
            b'S' | b'Q' => 4,
            b'A' => 7,
            b'Z' => 0,
            _ => return Some(format!("`{}` is not a path command", char::from(command))),
        };
        if first && !command.eq_ignore_ascii_case(&b'M') {
            return Some("path data starts with `M` or `m`".to_string());
        }
        first = false;
        i += 1;
        skip(&mut i);
        if arity == 0 {
            continue;
        }
        let mut groups = 0;
        loop {
            let mut read = 0;
            while read < arity {
                if !number(&mut i) {
                    break;
                }
                read += 1;
                skip(&mut i);
            }
            if read == 0 && groups > 0 {
                break;
            }
            if read != arity {
                return Some(format!("`{}` takes {arity} numbers", char::from(command)));
            }
            groups += 1;
        }
    }
    None
}

/// Why a literal source text is not an `https` URL, or `None`.
pub(crate) fn https_error(url: &str) -> Option<String> {
    let https = url.get(..8).is_some_and(|scheme| scheme.eq_ignore_ascii_case("https://"));
    (!https).then(|| "a literal URL here is an `https` URL".to_string())
}

/// A value range (schema/00 §13.1).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Range {
    pub px_only: bool,
    pub integer: bool,
    pub min: Option<(f64, bool)>,
    pub max: Option<(f64, bool)>,
    /// `every field …` or `every item …`.
    pub every: bool,
}

fn bound(text: &str) -> Option<f64> {
    let text = text.trim();
    let text = text.strip_suffix("deg").or_else(|| text.strip_suffix("ms")).unwrap_or(text);
    text.trim().parse::<f64>().ok()
}

/// Parses a `range` column.
pub(crate) fn parse_range(text: &str) -> Option<Range> {
    let mut range = Range::default();
    for part in text.split(',') {
        let mut part = part.trim();
        if part == "px" {
            range.px_only = true;
            continue;
        }
        if let Some(rest) = part.strip_prefix("every field ").or_else(|| part.strip_prefix("every item ")) {
            range.every = true;
            part = rest;
        }
        if let Some(rest) = part.strip_prefix("integer ") {
            range.integer = true;
            part = rest;
        }
        if let Some(rest) = part.strip_prefix("≥ ") {
            range.min = Some((bound(rest)?, true));
        } else if let Some(rest) = part.strip_prefix("> ") {
            range.min = Some((bound(rest)?, false));
        } else if let Some(rest) = part.strip_prefix("≤ ") {
            range.max = Some((bound(rest)?, true));
        } else if let Some((low, high)) = part.split_once("..") {
            range.min = Some((bound(low)?, true));
            range.max = Some((bound(high)?, true));
        } else {
            return None;
        }
    }
    Some(range)
}

/// The range of a field of an engine record type (schema/00 §13.2 item 4),
/// or `None` for a free field. `kind` is the record's literal `kind`, which
/// decides the range of `Filter.amount`.
pub(crate) fn engine_field_range(owner: &str, field: &str, kind: Option<&str>) -> Option<&'static str> {
    match (owner, field) {
        ("Stop" | "Keyframe", "at") | ("Shape", "opacity") | ("Easing", "x1" | "x2") => Some("0..1"),
        ("Shadow", "blur") | ("Shape", "stroke-width" | "radius") => Some("≥ 0"),
        ("Filter", "amount") => match kind? {
            "brightness" | "contrast" | "saturate" => Some("≥ 0"),
            "grayscale" | "sepia" | "invert" => Some("0..1"),
            _ => None,
        },
        _ => None,
    }
}

fn describe(range_text: &str) -> String {
    format!("`{range_text}`")
}

/// Why a constant breaks a range, or `None`.
pub(crate) fn range_error(range: &Range, text: &str, value: &Value) -> Option<String> {
    match value {
        Value::List(items) if range.every => {
            items.iter().find_map(|v| range_error(&Range { every: false, ..range.clone() }, text, v))
        }
        Value::Record(record) if range.every => {
            record.iter().find_map(|(_, v)| range_error(&Range { every: false, ..range.clone() }, text, v))
        }
        Value::Length { px, pct } => {
            if range.px_only && *pct != 0.0 {
                return Some("this row takes px only; a `%` part is not allowed".to_string());
            }
            number_error(range, text, *px)
        }
        Value::Number(x) | Value::Duration(x) | Value::Angle(x) => number_error(range, text, *x),
        _ => None,
    }
}

fn number_error(range: &Range, text: &str, x: f64) -> Option<String> {
    let low = range.min.is_some_and(|(m, inclusive)| if inclusive { x < m } else { x <= m });
    let high = range.max.is_some_and(|(m, inclusive)| if inclusive { x > m } else { x >= m });
    let integer = range.integer && x.fract() != 0.0;
    (low || high || integer)
        .then(|| format!("{} is outside the range {}", crate::base::number::format_number(x), describe(text)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_every_range_of_the_schema() {
        for entry in crate::schema::entries() {
            if let Some(range) = entry.range {
                assert!(parse_range(range).is_some(), "{}: {range}", entry.path);
            }
        }
    }

    #[test]
    fn checks_ranges() {
        let r = parse_range("px, ≥ 0").unwrap();
        assert!(range_error(&r, "px, ≥ 0", &Value::Number(-1.0)).is_some());
        assert!(range_error(&r, "px, ≥ 0", &Value::Number(4.0)).is_none());
        assert!(range_error(&r, "px, ≥ 0", &Value::Length { px: 0.0, pct: 50.0 }).is_some());
        let r = parse_range("integer ≥ 1").unwrap();
        assert!(range_error(&r, "", &Value::Number(1.5)).is_some());
        assert!(range_error(&r, "", &Value::Number(0.0)).is_some());
        let r = parse_range("> 0").unwrap();
        assert!(range_error(&r, "", &Value::Number(0.0)).is_some());
        let r = parse_range("≥ 0ms").unwrap();
        assert!(range_error(&r, "", &Value::Duration(-5.0)).is_some());
        let r = parse_range("0..1").unwrap();
        assert!(range_error(&r, "", &Value::Number(1.0)).is_none());
        assert!(range_error(&r, "", &Value::Number(1.01)).is_some());
    }

    #[test]
    fn checks_formats() {
        assert!(key_name_error("Enter").is_none());
        assert!(key_name_error("a").is_none());
        assert!(key_name_error("A").is_some());
        assert!(key_name_error("Return").is_some());
        assert!(chord_error("mod+s").is_none());
        assert!(chord_error("mod+cmd+s").is_some());
        assert!(chord_error("shift+shift+a").is_some());
        assert!(mask_error("(###) ###-####").is_none());
        assert!(mask_error("##\\").is_some());
        assert!(svg_path_error("M0 0 L10 10 Z").is_none());
        assert!(svg_path_error("M 0,0 c 1 2 3 4 5 6 7 8 9 10 11 12").is_none());
        assert!(svg_path_error("L 0 0").is_some());
        assert!(svg_path_error("M 0").is_some());
        assert!(svg_path_error("M 0 0 X").is_some());
        assert!(https_error("https://example.com/a.png").is_none());
        assert!(https_error("http://example.com/a.png").is_some());
    }
}
