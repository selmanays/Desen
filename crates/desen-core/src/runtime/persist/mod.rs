//! Persistence (spec 04 §3): the storage address of a persisted state and
//! the blob encoding of its value.
//!
//! The blob is space-free UTF-8 JSON `{"desen":1,"v":E(v)}` (§3.5). Arrays
//! are always lists and objects are always tagged, so decoding needs no
//! type; the runtime checks the decoded value against the declared type
//! afterwards (§3.3).

pub mod nodes;

use std::rc::Rc;

use crate::base::json::{self, Json};
use crate::base::sha256::sha256;
use crate::value::{Color, Record, Value};

/// PERSISTENCE_QUOTA (07 §16): bytes per package per device.
pub const QUOTA: usize = 1_048_576;

/// Bytes an entry counts toward the quota besides its blob (the address).
pub const ADDRESS_BYTES: usize = 32;

const MAX_DEPTH: usize = json::MAX_DEPTH;

/// The 32-byte address (§3.2 item 3):
/// `SHA-256(owner "/" name 0x00 key 0x00 chain₁ 0x00 chain₂ …)`. Each chain
/// element is preceded by one 0x00, so a state outside any `each` hashes
/// `owner "/" name 0x00 key` with no trailing separator.
pub fn address(owner: &str, name: &str, key: &str, chain: &[String]) -> [u8; 32] {
    let mut bytes = Vec::with_capacity(owner.len() + name.len() + key.len() + 2);
    bytes.extend_from_slice(owner.as_bytes());
    bytes.push(b'/');
    bytes.extend_from_slice(name.as_bytes());
    bytes.push(0);
    bytes.extend_from_slice(key.as_bytes());
    for element in chain {
        bytes.push(0);
        bytes.extend_from_slice(element.as_bytes());
    }
    sha256(&bytes)
}

/// Why a value cannot be stored (R7014).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unstorable {
    /// The kind of value that has no encoding.
    pub kind: &'static str,
}

/// Encodes a value as a blob.
pub fn encode(value: &Value) -> Result<String, Unstorable> {
    let v = encode_value(value, 0)?;
    let blob = Json::Object(vec![("desen".to_string(), Json::Number(1.0)), ("v".to_string(), v)]);
    Ok(blob.to_text())
}

fn tagged(tag: &str, value: Json) -> Json {
    Json::Object(vec![(tag.to_string(), value)])
}

fn color_text(c: Color) -> String {
    format!("#{:02X}{:02X}{:02X}{:02X}", c.r, c.g, c.b, c.a)
}

fn encode_value(value: &Value, depth: usize) -> Result<Json, Unstorable> {
    if depth > MAX_DEPTH {
        return Err(Unstorable { kind: "too deeply nested" });
    }
    Ok(match value {
        Value::None => Json::Null,
        Value::Boolean(b) => Json::Bool(*b),
        Value::Number(x) => Json::Number(*x),
        Value::Text(t) => Json::String(t.to_string()),
        Value::List(items) => {
            Json::Array(items.iter().map(|v| encode_value(v, depth + 1)).collect::<Result<_, _>>()?)
        }
        Value::Record(record) => tagged("m", encode_entries(record, depth)?),
        Value::Symbol(s) => tagged("s", Json::String(s.to_string())),
        Value::Path(p) => tagged("p", Json::String(p.to_string())),
        Value::Color(c) => tagged("c", Json::String(color_text(*c))),
        Value::Length { px, pct } => tagged("l", Json::Array(vec![Json::Number(*px), Json::Number(*pct)])),
        Value::Flex(n) => tagged("fr", Json::Number(*n)),
        Value::Duration(ms) => tagged("d", Json::Number(*ms)),
        Value::Angle(deg) => tagged("a", Json::Number(*deg)),
        Value::Expr(node) => tagged("e", tagged("m", encode_entries(&nodes::to_record(node), depth)?)),
        Value::Thing(_) => return Err(Unstorable { kind: "thing" }),
    })
}

fn encode_entries(record: &Record, depth: usize) -> Result<Json, Unstorable> {
    let mut pairs = Vec::with_capacity(record.len());
    for (key, value) in record.iter() {
        pairs.push(Json::Array(vec![Json::String(key.to_string()), encode_value(value, depth + 1)?]));
    }
    Ok(Json::Array(pairs))
}

/// Decodes a blob; `None` when it is not a blob of this encoding.
pub fn decode(bytes: &[u8]) -> Option<Value> {
    let json = json::parse_bytes(bytes).ok()?;
    let Json::Object(members) = &json else { return None };
    if members.len() != 2 || json.get("desen") != Some(&Json::Number(1.0)) {
        return None;
    }
    decode_value(json.get("v")?, 0)
}

fn decode_value(json: &Json, depth: usize) -> Option<Value> {
    if depth > MAX_DEPTH {
        return None;
    }
    Some(match json {
        Json::Null => Value::None,
        Json::Bool(b) => Value::Boolean(*b),
        Json::Number(x) => Value::number(*x)?,
        Json::String(s) => Value::text(s),
        Json::Array(items) => {
            Value::list(items.iter().map(|v| decode_value(v, depth + 1)).collect::<Option<Vec<_>>>()?)
        }
        Json::Object(members) => {
            let [(tag, inner)] = members.as_slice() else { return None };
            decode_tagged(tag, inner, depth)?
        }
    })
}

fn string(json: &Json) -> Option<&str> {
    match json {
        Json::String(s) => Some(s),
        _ => None,
    }
}

fn number(json: &Json) -> Option<f64> {
    match json {
        Json::Number(x) => Some(*x),
        _ => None,
    }
}

fn decode_tagged(tag: &str, inner: &Json, depth: usize) -> Option<Value> {
    Some(match tag {
        "m" => Value::record(decode_entries(inner, depth)?),
        "s" => Value::symbol(string(inner)?),
        "p" => Value::path(string(inner)?),
        "c" => Value::Color(parse_color(string(inner)?)?),
        "l" => match inner {
            Json::Array(parts) => match parts.as_slice() {
                [px, pct] => Value::length(number(px)?, number(pct)?)?,
                _ => return None,
            },
            _ => return None,
        },
        "fr" => Value::flex(number(inner)?)?,
        "d" => Value::duration(number(inner)?)?,
        "a" => Value::angle(number(inner)?)?,
        "e" => {
            let Json::Object(members) = inner else { return None };
            let [(m, entries)] = members.as_slice() else { return None };
            if m != "m" {
                return None;
            }
            Value::expr(nodes::from_record(&decode_entries(entries, depth)?)?)
        }
        _ => return None,
    })
}

fn decode_entries(json: &Json, depth: usize) -> Option<Record> {
    let Json::Array(pairs) = json else { return None };
    let mut record = Record::new();
    for pair in pairs {
        let Json::Array(parts) = pair else { return None };
        let [key, value] = parts.as_slice() else { return None };
        let key: Rc<str> = Rc::from(crate::unicode::normalize::nfc(string(key)?).as_str());
        record.insert(key, decode_value(value, depth + 1)?);
    }
    Some(record)
}

fn parse_color(text: &str) -> Option<Color> {
    let hex = text.strip_prefix('#')?;
    if hex.len() != 8 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let channel = |i: usize| u8::from_str_radix(hex.get(i..i + 2)?, 16).ok();
    Some(Color { r: channel(0)?, g: channel(2)?, b: channel(4)?, a: channel(6)? })
}

#[cfg(test)]
mod tests;
