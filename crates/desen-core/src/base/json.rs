//! JSON (RFC 8259): a value model, a strict parser and a deterministic
//! serializer.
//!
//! The serializer writes no whitespace, numbers in ECMAScript
//! `Number::toString` form and strings with ECMAScript `JSON.stringify`
//! escapes (spec 04 §3.5, §10). Objects keep their members in order,
//! repeated names included; what a repeat means is the reader's business
//! (spec 04 §10: a `shape` error for maps).

use std::fmt;

use super::number::{format_number, parse_json_number};

/// VALUE_NESTING: the deepest nesting of arrays and objects (spec 07 §16).
pub const MAX_DEPTH: usize = 256;

#[derive(Debug, Clone, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    /// Always finite; the parser turns `-0` into `0`.
    Number(f64),
    String(String),
    Array(Vec<Json>),
    /// Members in document order.
    Object(Vec<(String, Json)>),
}

impl Json {
    /// The value of the first member named `name`, for an object.
    pub fn get(&self, name: &str) -> Option<&Json> {
        match self {
            Json::Object(members) => members.iter().find(|(key, _)| key == name).map(|(_, value)| value),
            _ => None,
        }
    }

    /// The serialized text (see [`write`]).
    pub fn to_text(&self) -> String {
        let mut out = String::new();
        write(self, &mut out);
        out
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonErrorKind {
    /// The text ended inside a value.
    UnexpectedEnd,
    /// A character that cannot start or continue a value here.
    UnexpectedCharacter,
    /// Text after the value.
    TrailingCharacters,
    /// A number that does not follow the grammar.
    InvalidNumber,
    /// A number whose magnitude rounds to infinity.
    NumberOutOfRange,
    /// A raw control character (below U+0020) in a string.
    ControlCharacter,
    /// An escape other than the nine RFC 8259 ones.
    InvalidEscape,
    /// A `\u` escape naming an unpaired surrogate.
    UnpairedSurrogate,
    /// Arrays and objects nested deeper than the limit.
    TooDeep,
    /// The input bytes are not UTF-8.
    InvalidUtf8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct JsonError {
    pub kind: JsonErrorKind,
    /// Byte offset into the input.
    pub offset: usize,
}

impl fmt::Display for JsonError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let what = match self.kind {
            JsonErrorKind::UnexpectedEnd => "unexpected end of JSON",
            JsonErrorKind::UnexpectedCharacter => "unexpected character",
            JsonErrorKind::TrailingCharacters => "text after the JSON value",
            JsonErrorKind::InvalidNumber => "invalid number",
            JsonErrorKind::NumberOutOfRange => "number out of range",
            JsonErrorKind::ControlCharacter => "control character in string",
            JsonErrorKind::InvalidEscape => "invalid escape",
            JsonErrorKind::UnpairedSurrogate => "unpaired surrogate escape",
            JsonErrorKind::TooDeep => "JSON nested too deeply",
            JsonErrorKind::InvalidUtf8 => "JSON is not UTF-8",
        };
        write!(f, "{what} at byte {}", self.offset)
    }
}

/// Parses UTF-8 bytes. A byte order mark is not whitespace and is rejected.
pub fn parse_bytes(bytes: &[u8]) -> Result<Json, JsonError> {
    let text = std::str::from_utf8(bytes)
        .map_err(|error| JsonError { kind: JsonErrorKind::InvalidUtf8, offset: error.valid_up_to() })?;
    parse(text)
}

/// Parses one JSON value surrounded by optional whitespace, nesting at most
/// [`MAX_DEPTH`] deep.
pub fn parse(text: &str) -> Result<Json, JsonError> {
    parse_with_depth(text, MAX_DEPTH)
}

/// Parses with a custom nesting limit: `max_depth` arrays and objects may
/// enclose each other.
pub fn parse_with_depth(text: &str, max_depth: usize) -> Result<Json, JsonError> {
    let mut parser = Parser { bytes: text.as_bytes(), text, position: 0, max_depth, spans: None };
    parser.document()
}

/// A byte range of the parsed text: start, and end exclusive.
pub type Span = (usize, usize);

/// `parse_with_depth` that also says where each part of the value is: the
/// byte range of every value and of every object member's name, in
/// document order. A value comes before its items and members, and a
/// member's name right before its value, so a pre-order walk of the value
/// meets them in the order of the list.
pub fn parse_with_spans(text: &str, max_depth: usize) -> Result<(Json, Vec<Span>), JsonError> {
    let mut parser = Parser { bytes: text.as_bytes(), text, position: 0, max_depth, spans: Some(Vec::new()) };
    let value = parser.document()?;
    Ok((value, parser.spans.unwrap_or_default()))
}

/// Whether valid JSON text holds an integer token (no fraction, no
/// exponent) whose magnitude is beyond 2^53: such a token has no exact
/// number (spec 04 §10, and `parse(t, json)` of 05 §15.3).
pub fn has_unsafe_integer(text: &str) -> bool {
    const LIMIT: &str = "9007199254740992";
    let bytes = text.as_bytes();
    let mut i = 0;
    while let Some(&b) = bytes.get(i) {
        match b {
            b'"' => {
                i += 1;
                while let Some(&c) = bytes.get(i) {
                    i += if c == b'\\' { 2 } else { 1 };
                    if c == b'"' {
                        break;
                    }
                }
            }
            b'-' | b'0'..=b'9' => {
                let start = if b == b'-' { i + 1 } else { i };
                let mut end = start;
                while bytes.get(end).is_some_and(u8::is_ascii_digit) {
                    end += 1;
                }
                let integer = !matches!(bytes.get(end), Some(b'.' | b'e' | b'E'));
                let digits = text.get(start..end).unwrap_or_default();
                if integer && (digits.len() > LIMIT.len() || (digits.len() == LIMIT.len() && digits > LIMIT))
                {
                    return true;
                }
                i = end.max(i + 1);
                while bytes
                    .get(i)
                    .is_some_and(|c| c.is_ascii_digit() || matches!(c, b'.' | b'e' | b'E' | b'+' | b'-'))
                {
                    i += 1;
                }
            }
            _ => i += 1,
        }
    }
    false
}

struct Parser<'a> {
    bytes: &'a [u8],
    text: &'a str,
    position: usize,
    max_depth: usize,
    /// For `parse_with_spans`: the ranges found so far, in document order.
    spans: Option<Vec<Span>>,
}

impl Parser<'_> {
    /// One value surrounded by optional whitespace, and nothing after it.
    fn document(&mut self) -> Result<Json, JsonError> {
        self.skip_whitespace();
        let value = self.value(0)?;
        self.skip_whitespace();
        if self.position < self.bytes.len() {
            return Err(self.error(JsonErrorKind::TrailingCharacters));
        }
        Ok(value)
    }

    /// Reserves the span of a value that starts here; `close_span` ends it.
    fn open_span(&mut self) -> usize {
        let position = self.position;
        match &mut self.spans {
            Some(spans) => {
                spans.push((position, position));
                spans.len() - 1
            }
            None => 0,
        }
    }

    fn close_span(&mut self, slot: usize) {
        let position = self.position;
        if let Some(span) = self.spans.as_mut().and_then(|spans| spans.get_mut(slot)) {
            span.1 = position;
        }
    }

    fn error(&self, kind: JsonErrorKind) -> JsonError {
        JsonError { kind, offset: self.position }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.position).copied()
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.position += 1;
        }
    }

    fn expect_literal(&mut self, literal: &str, value: Json) -> Result<Json, JsonError> {
        for &expected in literal.as_bytes() {
            match self.peek() {
                None => return Err(self.error(JsonErrorKind::UnexpectedEnd)),
                Some(byte) if byte == expected => self.position += 1,
                Some(_) => return Err(self.error(JsonErrorKind::UnexpectedCharacter)),
            }
        }
        Ok(value)
    }

    /// `depth` is the number of arrays and objects around this value.
    fn value(&mut self, depth: usize) -> Result<Json, JsonError> {
        let slot = self.open_span();
        let value = self.bare_value(depth)?;
        self.close_span(slot);
        Ok(value)
    }

    fn bare_value(&mut self, depth: usize) -> Result<Json, JsonError> {
        match self.peek() {
            None => Err(self.error(JsonErrorKind::UnexpectedEnd)),
            Some(b'n') => self.expect_literal("null", Json::Null),
            Some(b't') => self.expect_literal("true", Json::Bool(true)),
            Some(b'f') => self.expect_literal("false", Json::Bool(false)),
            Some(b'"') => self.string().map(Json::String),
            Some(b'-' | b'0'..=b'9') => self.number(),
            Some(b'[') => {
                if depth >= self.max_depth {
                    return Err(self.error(JsonErrorKind::TooDeep));
                }
                self.position += 1;
                self.array(depth + 1)
            }
            Some(b'{') => {
                if depth >= self.max_depth {
                    return Err(self.error(JsonErrorKind::TooDeep));
                }
                self.position += 1;
                self.object(depth + 1)
            }
            Some(_) => Err(self.error(JsonErrorKind::UnexpectedCharacter)),
        }
    }

    fn array(&mut self, depth: usize) -> Result<Json, JsonError> {
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b']') {
            self.position += 1;
            return Ok(Json::Array(items));
        }
        loop {
            self.skip_whitespace();
            items.push(self.value(depth)?);
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.position += 1,
                Some(b']') => {
                    self.position += 1;
                    return Ok(Json::Array(items));
                }
                None => return Err(self.error(JsonErrorKind::UnexpectedEnd)),
                Some(_) => return Err(self.error(JsonErrorKind::UnexpectedCharacter)),
            }
        }
    }

    fn object(&mut self, depth: usize) -> Result<Json, JsonError> {
        let mut members = Vec::new();
        self.skip_whitespace();
        if self.peek() == Some(b'}') {
            self.position += 1;
            return Ok(Json::Object(members));
        }
        loop {
            self.skip_whitespace();
            match self.peek() {
                Some(b'"') => {}
                None => return Err(self.error(JsonErrorKind::UnexpectedEnd)),
                Some(_) => return Err(self.error(JsonErrorKind::UnexpectedCharacter)),
            }
            let name_start = self.position;
            let name = self.string()?;
            let name_end = self.position;
            if let Some(spans) = &mut self.spans {
                spans.push((name_start, name_end));
            }
            self.skip_whitespace();
            match self.peek() {
                Some(b':') => self.position += 1,
                None => return Err(self.error(JsonErrorKind::UnexpectedEnd)),
                Some(_) => return Err(self.error(JsonErrorKind::UnexpectedCharacter)),
            }
            self.skip_whitespace();
            let value = self.value(depth)?;
            members.push((name, value));
            self.skip_whitespace();
            match self.peek() {
                Some(b',') => self.position += 1,
                Some(b'}') => {
                    self.position += 1;
                    return Ok(Json::Object(members));
                }
                None => return Err(self.error(JsonErrorKind::UnexpectedEnd)),
                Some(_) => return Err(self.error(JsonErrorKind::UnexpectedCharacter)),
            }
        }
    }

    fn number(&mut self) -> Result<Json, JsonError> {
        let start = self.position;
        while matches!(self.peek(), Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
            self.position += 1;
        }
        let text = self.text.get(start..self.position).unwrap_or("");
        let value =
            parse_json_number(text).ok_or(JsonError { kind: JsonErrorKind::InvalidNumber, offset: start })?;
        if !value.is_finite() {
            return Err(JsonError { kind: JsonErrorKind::NumberOutOfRange, offset: start });
        }
        // -0 becomes 0 (spec 04 §10, 07 §14.7).
        Ok(Json::Number(value + 0.0))
    }

    /// A string starting at the opening quote.
    fn string(&mut self) -> Result<String, JsonError> {
        self.position += 1;
        let mut out = String::new();
        loop {
            // Copy the run of plain characters in one step.
            let run_start = self.position;
            while let Some(byte) = self.peek() {
                if byte == b'"' || byte == b'\\' || byte < 0x20 {
                    break;
                }
                self.position += 1;
            }
            // The run ends at an ASCII byte, so it is a char boundary.
            out.push_str(self.text.get(run_start..self.position).unwrap_or(""));
            match self.peek() {
                None => return Err(self.error(JsonErrorKind::UnexpectedEnd)),
                Some(b'"') => {
                    self.position += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.position += 1;
                    let escaped = match self.peek() {
                        None => return Err(self.error(JsonErrorKind::UnexpectedEnd)),
                        Some(b'"') => '"',
                        Some(b'\\') => '\\',
                        Some(b'/') => '/',
                        Some(b'b') => '\u{8}',
                        Some(b'f') => '\u{c}',
                        Some(b'n') => '\n',
                        Some(b'r') => '\r',
                        Some(b't') => '\t',
                        Some(b'u') => {
                            let escape_start = self.position - 1;
                            self.position += 1;
                            let unit = self.hex4()?;
                            let code = match unit {
                                0xd800..=0xdbff => {
                                    if self.bytes.get(self.position..self.position + 2) != Some(b"\\u") {
                                        return Err(JsonError {
                                            kind: JsonErrorKind::UnpairedSurrogate,
                                            offset: escape_start,
                                        });
                                    }
                                    self.position += 2;
                                    let low = self.hex4()?;
                                    if !(0xdc00..=0xdfff).contains(&low) {
                                        return Err(JsonError {
                                            kind: JsonErrorKind::UnpairedSurrogate,
                                            offset: escape_start,
                                        });
                                    }
                                    0x10000 + ((unit - 0xd800) << 10) + (low - 0xdc00)
                                }
                                0xdc00..=0xdfff => {
                                    return Err(JsonError {
                                        kind: JsonErrorKind::UnpairedSurrogate,
                                        offset: escape_start,
                                    });
                                }
                                _ => unit,
                            };
                            let ch = char::from_u32(code).ok_or(JsonError {
                                kind: JsonErrorKind::UnpairedSurrogate,
                                offset: escape_start,
                            })?;
                            out.push(ch);
                            continue;
                        }
                        Some(_) => return Err(self.error(JsonErrorKind::InvalidEscape)),
                    };
                    self.position += 1;
                    out.push(escaped);
                }
                Some(_) => return Err(self.error(JsonErrorKind::ControlCharacter)),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, JsonError> {
        let mut value = 0;
        for _ in 0..4 {
            let digit = match self.peek() {
                None => return Err(self.error(JsonErrorKind::UnexpectedEnd)),
                Some(byte) => {
                    char::from(byte).to_digit(16).ok_or(self.error(JsonErrorKind::InvalidEscape))?
                }
            };
            value = value * 16 + digit;
            self.position += 1;
        }
        Ok(value)
    }
}

#[cfg(test)]
thread_local! {
    pub(crate) static JSON_SOURCE_STARTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static JSON_SOURCE_COMPLETIONS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The one native JSON producer sink. A callback sees the actual UTF-8
/// fragment before it is appended; string escaping emits Unicode scalars or
/// its existing short escape fragments, without an intermediate escaped text.
struct JsonSink<'o, 's> {
    out: &'o mut String,
    observe: Option<&'s mut dyn FnMut(&str) -> bool>,
}
impl JsonSink<'_, '_> {
    fn push_str(&mut self, chunk: &str) -> Result<(), ()> {
        if self.observe.as_mut().is_some_and(|observe| !observe(chunk)) {
            return Err(());
        }
        self.out.push_str(chunk);
        Ok(())
    }
    fn push(&mut self, ch: char) -> Result<(), ()> {
        self.push_str(ch.encode_utf8(&mut [0; 4]))
    }
}

/// Appends the text of `value` to `out`: no whitespace, members in order,
/// numbers as ECMAScript `Number::toString` (a non-finite number, which the
/// model never holds, as `null` like `JSON.stringify`), strings with
/// `JSON.stringify` escapes. Iterative, so any depth is safe.
pub fn write(value: &Json, out: &mut String) {
    let _ = write_into(value, &mut JsonSink { out, observe: None });
}

/// A JSON string with the escapes of ECMAScript `JSON.stringify`.
pub fn write_string(text: &str, out: &mut String) {
    let _ = string_into(text, &mut JsonSink { out, observe: None });
}

fn write_into(value: &Json, out: &mut JsonSink<'_, '_>) -> Result<(), ()> {
    enum Step<'a> {
        Value(&'a Json),
        Text(&'static str),
        Name(&'a str),
    }
    let mut stack = vec![Step::Value(value)];
    while let Some(step) = stack.pop() {
        match step {
            Step::Text(text) => out.push_str(text)?,
            Step::Name(name) => {
                string_into(name, out)?;
                out.push(':')?;
            }
            Step::Value(Json::Null) => out.push_str("null")?,
            Step::Value(Json::Bool(true)) => out.push_str("true")?,
            Step::Value(Json::Bool(false)) => out.push_str("false")?,
            Step::Value(Json::Number(number)) => {
                if number.is_finite() {
                    out.push_str(&format_number(*number))?;
                } else {
                    out.push_str("null")?;
                }
            }
            Step::Value(Json::String(text)) => string_into(text, out)?,
            Step::Value(Json::Array(items)) => {
                out.push('[')?;
                stack.push(Step::Text("]"));
                for (index, item) in items.iter().enumerate().rev() {
                    stack.push(Step::Value(item));
                    if index > 0 {
                        stack.push(Step::Text(","));
                    }
                }
            }
            Step::Value(Json::Object(members)) => {
                out.push('{')?;
                stack.push(Step::Text("}"));
                for (index, (name, item)) in members.iter().enumerate().rev() {
                    stack.push(Step::Value(item));
                    stack.push(Step::Name(name));
                    if index > 0 {
                        stack.push(Step::Text(","));
                    }
                }
            }
        }
    }
    Ok(())
}

/// A JSON string with the escapes of ECMAScript `JSON.stringify`.
fn string_into(text: &str, out: &mut JsonSink<'_, '_>) -> Result<(), ()> {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    out.push('"')?;
    for ch in text.chars() {
        match ch {
            '"' => out.push_str("\\\"")?,
            '\\' => out.push_str("\\\\")?,
            '\u{8}' => out.push_str("\\b")?,
            '\u{c}' => out.push_str("\\f")?,
            '\n' => out.push_str("\\n")?,
            '\r' => out.push_str("\\r")?,
            '\t' => out.push_str("\\t")?,
            ch if u32::from(ch) < 0x20 => {
                let code = u32::from(ch) as usize;
                out.push_str("\\u00")?;
                out.push(char::from(HEX[code >> 4]))?;
                out.push(char::from(HEX[code & 0xf]))?;
            }
            ch => out.push(ch)?,
        }
    }
    out.push('"')?;
    Ok(())
}

/// The 1-based line and column (in Unicode scalar values) of a byte offset,
/// for messages.
pub fn line_column(text: &str, offset: usize) -> (usize, usize) {
    let mut line = 1;
    let mut column = 1;
    for (index, ch) in text.char_indices() {
        if index >= offset {
            break;
        }
        if ch == '\n' {
            line += 1;
            column = 1;
        } else {
            column += 1;
        }
    }
    (line, column)
}

impl Json {
    /// The text laid out for reading (see [`write_pretty`]).
    pub fn to_pretty_text(&self) -> String {
        let mut out = String::new();
        write_pretty(self, &mut out);
        out
    }
}

/// Appends the text of `value` laid out for reading, as a file holds it:
/// one member or item per line indented by two spaces per level,
/// `"name": value`, `{}` and `[]` when empty, LF line ends and a final LF.
/// Members keep their order and numbers and strings are written as
/// [`write`] writes them, so the text depends on the value alone.
/// Iterative, so any depth is safe.
pub fn write_pretty(value: &Json, out: &mut String) {
    #[cfg(test)]
    JSON_SOURCE_STARTS.with(|n| n.set(n.get() + 1));
    let _ = pretty_into(value, &mut JsonSink { out, observe: None });
    #[cfg(test)]
    JSON_SOURCE_COMPLETIONS.with(|n| n.set(n.get() + 1));
}

/// The same canonical pretty producer with cancellation before append. A
/// false result leaves only the already accepted prefix in `out`.
pub fn write_pretty_with(value: &Json, out: &mut String, observe: &mut dyn FnMut(&str) -> bool) -> bool {
    #[cfg(test)]
    JSON_SOURCE_STARTS.with(|n| n.set(n.get() + 1));
    let complete = pretty_into(value, &mut JsonSink { out, observe: Some(observe) }).is_ok();
    #[cfg(test)]
    if complete {
        JSON_SOURCE_COMPLETIONS.with(|n| n.set(n.get() + 1));
    }
    complete
}

fn pretty_into(value: &Json, out: &mut JsonSink<'_, '_>) -> Result<(), ()> {
    enum Step<'a> {
        Value(&'a Json, usize),
        Text(&'static str),
        Name(&'a str),
        /// A line end and the indent of a level.
        Line(usize),
    }
    let mut stack = vec![Step::Value(value, 0)];
    while let Some(step) = stack.pop() {
        match step {
            Step::Text(text) => out.push_str(text)?,
            Step::Name(name) => {
                string_into(name, out)?;
                out.push_str(": ")?;
            }
            Step::Line(depth) => {
                out.push('\n')?;
                for _ in 0..depth {
                    out.push_str("  ")?;
                }
            }
            Step::Value(Json::Array(items), depth) if !items.is_empty() => {
                out.push('[')?;
                stack.push(Step::Text("]"));
                stack.push(Step::Line(depth));
                for (index, item) in items.iter().enumerate().rev() {
                    if index + 1 < items.len() {
                        stack.push(Step::Text(","));
                    }
                    stack.push(Step::Value(item, depth + 1));
                    stack.push(Step::Line(depth + 1));
                }
            }
            Step::Value(Json::Object(members), depth) if !members.is_empty() => {
                out.push('{')?;
                stack.push(Step::Text("}"));
                stack.push(Step::Line(depth));
                for (index, (name, item)) in members.iter().enumerate().rev() {
                    if index + 1 < members.len() {
                        stack.push(Step::Text(","));
                    }
                    stack.push(Step::Value(item, depth + 1));
                    stack.push(Step::Name(name));
                    stack.push(Step::Line(depth + 1));
                }
            }
            // Scalars and empty containers are the same as compact text.
            Step::Value(scalar, _) => write_into(scalar, out)?,
        }
    }
    out.push('\n')?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::base::rng::SplitMix64;

    fn error_kind(text: &str) -> JsonErrorKind {
        parse(text).unwrap_err().kind
    }

    #[test]
    fn parses_every_kind_of_value() {
        let value =
            parse(" {\"a\": [1, -2.5e3, true, false, null], \"b\": {\"c\": \"d\"}, \"a\": 0} ").unwrap();
        assert_eq!(
            value,
            Json::Object(vec![
                (
                    "a".to_string(),
                    Json::Array(vec![
                        Json::Number(1.0),
                        Json::Number(-2500.0),
                        Json::Bool(true),
                        Json::Bool(false),
                        Json::Null
                    ])
                ),
                ("b".to_string(), Json::Object(vec![("c".to_string(), Json::String("d".to_string()))])),
                ("a".to_string(), Json::Number(0.0)),
            ])
        );
        assert_eq!(
            value.get("a"),
            Some(&Json::Array(vec![
                Json::Number(1.0),
                Json::Number(-2500.0),
                Json::Bool(true),
                Json::Bool(false),
                Json::Null
            ]))
        );
        assert_eq!(value.get("z"), None);
        assert_eq!(parse("[]").unwrap(), Json::Array(Vec::new()));
        assert_eq!(parse("{}").unwrap(), Json::Object(Vec::new()));
        assert_eq!(parse("\"\"").unwrap(), Json::String(String::new()));
        assert_eq!(parse("-0").unwrap().to_text(), "0");
        assert!(matches!(parse("-0").unwrap(), Json::Number(n) if n.to_bits() == 0));
    }

    #[test]
    fn decodes_escapes() {
        assert_eq!(
            parse(r#""\"\\\/\b\f\n\r\tAé中😀""#).unwrap(),
            Json::String("\"\\/\u{8}\u{c}\n\r\tAé中😀".to_string())
        );
        assert_eq!(parse("\"é😀\"").unwrap(), Json::String("é😀".to_string()));
        assert_eq!(parse(r#""é""#).unwrap(), Json::String("é".to_string()));
    }

    #[test]
    fn rejects_invalid_text() {
        use JsonErrorKind::*;
        let cases: &[(&str, JsonErrorKind)] = &[
            ("", UnexpectedEnd),
            ("   ", UnexpectedEnd),
            ("[1,]", UnexpectedCharacter),
            ("[1 2]", UnexpectedCharacter),
            ("{\"a\" 1}", UnexpectedCharacter),
            ("{\"a\":1,}", UnexpectedCharacter),
            ("{a:1}", UnexpectedCharacter),
            ("[1", UnexpectedEnd),
            ("{\"a\":", UnexpectedEnd),
            ("\"abc", UnexpectedEnd),
            ("tru", UnexpectedEnd),
            ("trux", UnexpectedCharacter),
            ("nul", UnexpectedEnd),
            ("1 2", TrailingCharacters),
            ("{} x", TrailingCharacters),
            ("01", InvalidNumber),
            ("1.", InvalidNumber),
            ("-", InvalidNumber),
            ("+1", UnexpectedCharacter),
            (".5", UnexpectedCharacter),
            ("1e999", NumberOutOfRange),
            ("-1e999", NumberOutOfRange),
            ("\"a\u{1}b\"", ControlCharacter),
            ("\"a\nb\"", ControlCharacter),
            (r#""\x""#, InvalidEscape),
            (r#""\u12G4""#, InvalidEscape),
            (r#""\ud800""#, UnpairedSurrogate),
            (r#""\ud800x""#, UnpairedSurrogate),
            (r#""\ud800A""#, UnpairedSurrogate),
            (r#""\udc00""#, UnpairedSurrogate),
            (r#""\udc00\ud800""#, UnpairedSurrogate),
            ("\u{feff}{}", UnexpectedCharacter),
            ("NaN", UnexpectedCharacter),
            ("[1]\u{a0}", TrailingCharacters),
            ("'a'", UnexpectedCharacter),
        ];
        for &(text, kind) in cases {
            assert_eq!(error_kind(text), kind, "{text:?}");
        }
        assert_eq!(parse_bytes(b"\"\xff\"").unwrap_err(), JsonError { kind: InvalidUtf8, offset: 1 });
        assert_eq!(parse("[1,]").unwrap_err().offset, 3);
    }

    #[test]
    fn limits_nesting() {
        let deep = |n: usize| format!("{}{}", "[".repeat(n), "]".repeat(n));
        assert!(parse(&deep(MAX_DEPTH)).is_ok());
        assert_eq!(error_kind(&deep(MAX_DEPTH + 1)), JsonErrorKind::TooDeep);
        assert_eq!(error_kind(&"[".repeat(100_000)), JsonErrorKind::TooDeep);
        assert_eq!(error_kind(&"{\"a\":".repeat(MAX_DEPTH + 1)), JsonErrorKind::TooDeep);
        assert!(parse_with_depth("[[1]]", 2).is_ok());
        assert_eq!(parse_with_depth("[[1]]", 1).unwrap_err().kind, JsonErrorKind::TooDeep);
        assert!(parse_with_depth("1", 0).is_ok());
    }

    #[test]
    fn serializes_like_json_stringify() {
        let value = Json::Object(vec![
            ("desen".to_string(), Json::Number(1.0)),
            (
                "v".to_string(),
                Json::Array(vec![
                    Json::Number(0.1),
                    Json::Number(1e21),
                    Json::Number(-1.5e-7),
                    Json::Number(-0.0),
                    Json::Number(f64::NAN),
                    Json::Null,
                    Json::Bool(true),
                    Json::String("a\u{1}\u{7f}\u{2028}\"\\/\u{8}\u{c}\n\r\t\u{1f}é".to_string()),
                    Json::Object(Vec::new()),
                    Json::Array(Vec::new()),
                ]),
            ),
        ]);
        assert_eq!(
            value.to_text(),
            "{\"desen\":1,\"v\":[0.1,1e+21,-1.5e-7,0,null,null,true,\"a\\u0001\u{7f}\u{2028}\\\"\\\\/\\b\\f\\n\\r\\t\\u001fé\",{},[]]}"
        );
    }

    #[test]
    fn serializes_deep_values_without_recursion() {
        let mut value = Json::Null;
        for _ in 0..100_000 {
            value = Json::Array(vec![value]);
        }
        let text = value.to_text();
        assert_eq!(text.len(), 200_004);
        // Dismantle iteratively: the default drop of so deep a value would
        // recurse.
        let mut current = value;
        while let Json::Array(mut items) = current {
            current = items.pop().unwrap_or(Json::Null);
        }
    }

    #[test]
    fn round_trips() {
        let texts = [
            "{\"a\":[1,2.5,\"x\"],\"b\":{\"c\":null},\"a\":false}",
            "[\"\\u0000\\n\",\"😀\",-1e-7,123456789012345680000]",
            "\"\"",
            "true",
        ];
        for text in texts {
            assert_eq!(parse(text).unwrap().to_text(), text);
        }
    }

    #[test]
    fn arbitrary_input_never_panics() {
        let alphabet: &[&str] = &[
            "[", "]", "{", "}", ",", ":", "\"", "\\", "u", "d8", "00", "1", "-", ".", "e", "t", "n", " ",
            "é", "\u{1}",
        ];
        let mut rng = SplitMix64::new(17);
        for _ in 0..20_000 {
            let length = rng.next_u64() % 40;
            let mut text = String::new();
            for _ in 0..length {
                text.push_str(alphabet[(rng.next_u64() % alphabet.len() as u64) as usize]);
            }
            if let Ok(value) = parse(&text) {
                assert_eq!(parse(&value.to_text()).unwrap(), value, "{text:?}");
            }
        }
    }

    #[test]
    fn spans_follow_document_order() {
        let text = " {\"a\": [1, \"x\"], \"b\": {\"c\": null}} ";
        let (value, spans) = parse_with_spans(text, MAX_DEPTH).unwrap();
        assert_eq!(value, parse(text).unwrap());
        let parts: Vec<&str> = spans.iter().map(|&(start, end)| &text[start..end]).collect();
        assert_eq!(
            parts,
            [
                "{\"a\": [1, \"x\"], \"b\": {\"c\": null}}",
                "\"a\"",
                "[1, \"x\"]",
                "1",
                "\"x\"",
                "\"b\"",
                "{\"c\": null}",
                "\"c\"",
                "null",
            ]
        );
        assert_eq!(parse_with_spans("[1,]", MAX_DEPTH).unwrap_err().offset, 3);
        assert_eq!(parse_with_spans("[[1]]", 1).unwrap_err().kind, JsonErrorKind::TooDeep);
    }

    #[test]
    fn finds_integers_beyond_two_to_the_53() {
        for text in ["9007199254740993", "[-9007199254740993]", "{\"a\": 12345678901234567890}"] {
            assert!(has_unsafe_integer(text), "{text}");
        }
        for text in [
            "9007199254740992",
            "-9007199254740992",
            "9007199254740993.0",
            "9007199254740993e0",
            "1e300",
            "\"9007199254740993\"",
            "\"\\\"9007199254740993\"",
            "[1, 2.5, -3]",
        ] {
            assert!(!has_unsafe_integer(text), "{text}");
        }
    }

    #[test]
    fn reports_line_and_column() {
        let text = "{\n  \"a\": é,\n}";
        let error = parse(text).unwrap_err();
        assert_eq!(error.kind, JsonErrorKind::UnexpectedCharacter);
        assert_eq!(line_column(text, error.offset), (2, 8));
    }

    #[test]
    fn writes_pretty_text() {
        let value = parse(r#"{"a": [1, {"b": null}], "e": {}, "f": [], "s": "x\ny", "n": 1e21}"#).unwrap();
        assert_eq!(
            value.to_pretty_text(),
            "{\n  \"a\": [\n    1,\n    {\n      \"b\": null\n    }\n  ],\n  \"e\": {},\n  \"f\": [],\n  \"s\": \"x\\ny\",\n  \"n\": 1e+21\n}\n"
        );
        assert_eq!(Json::Null.to_pretty_text(), "null\n");
        assert_eq!(Json::Array(Vec::new()).to_pretty_text(), "[]\n");
        // The pretty text is the same value, and repeating the writer gives
        // the same bytes.
        let text = value.to_pretty_text();
        assert_eq!(parse(&text).unwrap(), value);
        assert_eq!(parse(&text).unwrap().to_pretty_text(), text);
    }

    #[test]
    fn writes_deep_pretty_values_without_recursion() {
        // Indents grow with depth, so 1000 levels already make 2 MB of text;
        // the walk itself has no recursion to overflow.
        let mut value = Json::Null;
        for _ in 0..1_000 {
            value = Json::Array(vec![value]);
        }
        let text = value.to_pretty_text();
        assert!(text.starts_with("[\n  [\n    [") && text.ends_with("]\n  ]\n]\n"));
        let mut current = value;
        while let Json::Array(mut items) = current {
            current = items.pop().unwrap_or(Json::Null);
        }
    }
}
