//! `logic.functions.text` (spec 05 §15.3). Matches are grapheme aligned
//! (05 §14.7).

use std::rc::Rc;

use super::{Args, domain, kind_error};
use crate::base::json::{self, Json};
use crate::eval::env::{EvalError, EvalResult};
use crate::eval::limits::{self, COLLECTION_ENTRIES, VALUE_NESTING};
use crate::eval::ops::kind_name;
use crate::eval::text::{Aligned, color_text, grapheme_texts, is_white_space, text_of};
use crate::syntax::lexer::is_name;
use crate::syntax::parser::expr::is_builtin_type;
use crate::value::{Color, Record, Value};

/// The `parse` formats whose rules or data this engine build does not
/// carry: markdown, the locale's digits and WHATWG URL parsing.
pub(super) const UNIMPLEMENTED_FORMATS: [&str; 3] = ["markdown", "numeric", "url"];

pub(super) fn in_format(format: &str) -> String {
    format!("`parse` in the `{format}` format")
}

/// The words an expression reserves (01 §4.3 item 2).
const RESERVED: [&str; 12] =
    ["true", "false", "none", "self", "parent", "event", "and", "or", "not", "in", "match", "var"];

/// Whether `name` is a symbol (05 §2.1, 01 §4.3): a NAME starting with a
/// lowercase ASCII letter that is not reserved, a built-in type name,
/// `bind` or `_`.
pub(crate) fn is_symbol(name: &str) -> bool {
    is_name(name)
        && name.starts_with(|c: char| c.is_ascii_lowercase())
        && !RESERVED.contains(&name)
        && !is_builtin_type(name)
        && name != "bind"
}

pub(super) fn call(a: &Args<'_, '_>) -> EvalResult<Value> {
    match a.name {
        "trim" => {
            a.arity(1, 1)?;
            Ok(Value::text(a.text(0)?.trim_matches(is_white_space)))
        }
        "starts-with" | "ends-with" | "contains" => {
            a.arity(2, 2)?;
            let (t, part) = (a.text(0)?, a.text(1)?);
            if part.is_empty() {
                return Ok(Value::Boolean(true));
            }
            let aligned = Aligned::new(t);
            let found = match a.name {
                "starts-with" => t.starts_with(part) && aligned.is_boundary(part.len()),
                "ends-with" => t.ends_with(part) && aligned.is_boundary(t.len() - part.len()),
                _ => aligned.find(part, 0).is_some(),
            };
            Ok(Value::Boolean(found))
        }
        "split" => {
            a.arity(2, 2)?;
            let (t, separator) = (a.text(0)?, a.text(1)?);
            if separator.is_empty() {
                return limits::list(grapheme_texts(t));
            }
            let mut pieces = Vec::new();
            let mut start = 0;
            for (from, to) in Aligned::new(t).occurrences(separator) {
                pieces.push(Value::text(t.get(start..from).unwrap_or_default()));
                start = to;
            }
            pieces.push(Value::text(t.get(start..).unwrap_or_default()));
            limits::list(pieces)
        }
        "join" => {
            a.arity(1, 2)?;
            let separator = if a.len() == 2 { a.text(1)? } else { "" };
            let mut out = String::new();
            for (i, part) in a.list(0)?.iter().enumerate() {
                if i > 0 {
                    out.push_str(separator);
                }
                match part {
                    Value::Text(text) => out.push_str(text),
                    other => return Err(kind_error(a.name, "a list of texts", other)),
                }
                limits::check_text(&out)?;
            }
            limits::text(&out)
        }
        "replace" => {
            a.arity(3, 3)?;
            let (t, part, with) = (a.text(0)?, a.text(1)?, a.text(2)?);
            if part.is_empty() {
                return Ok(Value::Text(Rc::from(t)));
            }
            let mut out = String::with_capacity(t.len());
            let mut start = 0;
            for (from, to) in Aligned::new(t).occurrences(part) {
                out.push_str(t.get(start..from).unwrap_or_default());
                out.push_str(with);
                start = to;
                limits::check_text(&out)?;
            }
            out.push_str(t.get(start..).unwrap_or_default());
            limits::text(&out)
        }
        "fill" => {
            a.arity(2, 2)?;
            fill(a.text(0)?, a.map(1)?)
        }
        "format-json" => {
            a.arity(1, 1)?;
            let mut out = String::new();
            json::write(&to_json(a.value(0)?, 0)?, &mut out);
            limits::text(&out)
        }
        "parse" => {
            a.arity(2, 2)?;
            let t = a.text(0)?;
            match a.symbol(1)? {
                "json" => from_json_text(t),
                "hex-color" => {
                    Ok(hex_color(t.trim_matches(is_white_space)).map_or(Value::None, Value::Color))
                }
                "symbol-name" => {
                    let name = t.trim_matches(is_white_space);
                    Ok(if is_symbol(name) { Value::symbol(name) } else { Value::None })
                }
                "email" => {
                    let address = t.trim_matches(is_white_space);
                    Ok(if is_email(address) { Value::text(address) } else { Value::None })
                }
                format if UNIMPLEMENTED_FORMATS.contains(&format) => {
                    Err(EvalError::not_implemented(&in_format(format)))
                }
                other => Err(domain(format!("`parse` has no format `{other}`."))),
            }
        }
        _ => Err(EvalError::new("D2602", format!("There is no function `{}`.", a.name))),
    }
}

/// `fill(t, values)`: `[name]` becomes `values[name]` written as in an
/// interpolation, `[[` writes `[`, and an unknown name stays as written.
fn fill(t: &str, values: &Record) -> EvalResult<Value> {
    let mut out = String::with_capacity(t.len());
    let mut rest = t;
    while let Some(open) = rest.find('[') {
        out.push_str(rest.get(..open).unwrap_or_default());
        let after = rest.get(open + 1..).unwrap_or_default();
        if let Some(tail) = after.strip_prefix('[') {
            out.push('[');
            rest = tail;
            continue;
        }
        let named = after.find(']').and_then(|close| {
            let name = after.get(..close)?;
            is_name(name).then_some((name, close))
        });
        match named {
            Some((name, close)) => {
                match values.get(name) {
                    Some(value) => out.push_str(&text_of(value)?),
                    None => {
                        out.push('[');
                        out.push_str(name);
                        out.push(']');
                    }
                }
                rest = after.get(close + 1..).unwrap_or_default();
            }
            None => {
                out.push('[');
                rest = after;
            }
        }
        limits::check_text(&out)?;
    }
    out.push_str(rest);
    limits::text(&out)
}

/// The contract JSON encoding of a runtime value (04 §10, `any` row).
fn to_json(value: &Value, depth: usize) -> EvalResult<Json> {
    if depth > VALUE_NESTING {
        return Err(limits::too_deep());
    }
    let fail = || EvalError::new("R7006", format!("A {} cannot be written as JSON.", kind_name(value)));
    Ok(match value {
        Value::None => Json::Null,
        Value::Boolean(b) => Json::Bool(*b),
        Value::Number(x) | Value::Duration(x) | Value::Angle(x) => Json::Number(*x),
        Value::Text(text) | Value::Symbol(text) | Value::Path(text) => Json::String(text.to_string()),
        Value::Color(color) => Json::String(color_text(*color)),
        Value::Time(ms) => Json::String(super::time::iso_text(*ms)),
        Value::List(items) => {
            Json::Array(items.iter().map(|item| to_json(item, depth + 1)).collect::<EvalResult<_>>()?)
        }
        Value::Record(record) => Json::Object(
            record
                .iter()
                .map(|(k, v)| Ok((k.to_string(), to_json(v, depth + 1)?)))
                .collect::<EvalResult<_>>()?,
        ),
        Value::Length { .. } | Value::Flex(_) | Value::Expr(_) | Value::Thing(_) => return Err(fail()),
    })
}

/// `parse(t, json)`: RFC 8259 text read as `any`; repeated keys, integer
/// tokens beyond ±2^53 and nesting deeper than 256 give `none`.
fn from_json_text(t: &str) -> EvalResult<Value> {
    let Ok(parsed) = json::parse_with_depth(t, VALUE_NESTING) else {
        return Ok(Value::None);
    };
    if has_huge_integer(t) {
        return Ok(Value::None);
    }
    Ok(from_json(&parsed)?.unwrap_or(Value::None))
}

/// `Ok(None)` for a repeated object key anywhere.
fn from_json(value: &Json) -> EvalResult<Option<Value>> {
    Ok(Some(match value {
        Json::Null => Value::None,
        Json::Bool(b) => Value::Boolean(*b),
        Json::Number(x) => Value::number(*x).unwrap_or(Value::None),
        Json::String(text) => Value::text(text),
        Json::Array(items) => {
            if items.len() > COLLECTION_ENTRIES {
                return Err(limits::too_many_entries());
            }
            let mut out = Vec::with_capacity(items.len());
            for item in items {
                let Some(item) = from_json(item)? else { return Ok(None) };
                out.push(item);
            }
            Value::list(out)
        }
        Json::Object(members) => {
            if members.len() > COLLECTION_ENTRIES {
                return Err(limits::too_many_entries());
            }
            let mut out = Record::new();
            for (key, item) in members {
                let key = crate::unicode::nfc(key);
                if out.get(&key).is_some() {
                    return Ok(None);
                }
                let Some(item) = from_json(item)? else { return Ok(None) };
                out.insert(Rc::from(key.as_str()), item);
            }
            Value::record(out)
        }
    }))
}

/// Whether valid JSON text holds an integer token (no fraction, no
/// exponent) whose magnitude is beyond 2^53.
fn has_huge_integer(text: &str) -> bool {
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

/// `#` and 3, 4, 6 or 8 hex digits in either case (05 §15.3).
pub(crate) fn hex_color(text: &str) -> Option<Color> {
    let digits = text.strip_prefix('#').unwrap_or(text);
    let nibbles: Vec<u8> =
        digits.chars().map(|c| c.to_digit(16).and_then(|d| u8::try_from(d).ok())).collect::<Option<_>>()?;
    let pair = |i: usize| Some(nibbles.get(i)? * 16 + nibbles.get(i + 1)?);
    let short = |i: usize| Some(nibbles.get(i)? * 17);
    Some(match nibbles.len() {
        3 => Color { r: short(0)?, g: short(1)?, b: short(2)?, a: 255 },
        4 => Color { r: short(0)?, g: short(1)?, b: short(2)?, a: short(3)? },
        6 => Color { r: pair(0)?, g: pair(2)?, b: pair(4)?, a: 255 },
        8 => Color { r: pair(0)?, g: pair(2)?, b: pair(4)?, a: pair(6)? },
        _ => return None,
    })
}

/// The WHATWG HTML "valid e-mail address" production.
fn is_email(text: &str) -> bool {
    let Some((local, domain)) = text.split_once('@') else { return false };
    let local_ok = !local.is_empty()
        && local.chars().all(|c| c.is_ascii_alphanumeric() || ".!#$%&'*+/=?^_`{|}~-".contains(c));
    let label_ok = |label: &str| {
        let bytes = label.as_bytes();
        (1..=63).contains(&bytes.len())
            && bytes.iter().all(|b| b.is_ascii_alphanumeric() || *b == b'-')
            && bytes.first().is_some_and(u8::is_ascii_alphanumeric)
            && bytes.last().is_some_and(u8::is_ascii_alphanumeric)
    };
    local_ok && domain.split('.').all(label_ok)
}
