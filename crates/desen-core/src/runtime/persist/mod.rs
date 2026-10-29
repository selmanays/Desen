//! Persistence (spec 04 §3): the storage address of a persisted state and
//! the blob encoding of its value.
//!
//! The blob is space-free UTF-8 JSON `{"desen":1,"v":E(v)}` (§3.5). Arrays
//! are always lists and objects are always tagged, so decoding needs no
//! type; the runtime checks the decoded value against the declared type
//! afterwards (§3.3). An `expr` node is its field map
//! (`eval::node_map`).

use std::rc::Rc;

use crate::base::json::{self, Json};
use crate::base::sha256::sha256;
use crate::eval::node_map::{node_fields, node_from_fields};
use crate::eval::ops::TIME_LIMIT;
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
    encode_with_assets(value, &|asset| {
        let reference = asset.reference();
        let nameable = match reference.split_once("::") {
            Some((alias, stem)) => {
                crate::syntax::lexer::is_name(alias) && crate::syntax::lexer::is_name(stem)
            }
            None => crate::syntax::lexer::is_name(reference),
        };
        if nameable {
            Some(crate::value::AssetReference::Name(reference.to_string()))
        } else {
            Some(crate::value::AssetReference::Exact {
                package: asset.package()?.to_string(),
                stem: asset.stem().to_string(),
            })
        }
    })
}

pub(crate) fn encode_with_assets(
    value: &Value,
    reference: &dyn Fn(&crate::value::AssetRef) -> Option<crate::value::AssetReference>,
) -> Result<String, Unstorable> {
    let v = encode_value(value, 0, reference)?;
    let blob = Json::Object(vec![("desen".to_string(), Json::Number(1.0)), ("v".to_string(), v)]);
    Ok(blob.to_text())
}

fn tagged(tag: &str, value: Json) -> Json {
    Json::Object(vec![(tag.to_string(), value)])
}

fn color_text(c: Color) -> String {
    format!("#{:02X}{:02X}{:02X}{:02X}", c.r, c.g, c.b, c.a)
}

fn encode_value(
    value: &Value,
    depth: usize,
    reference: &dyn Fn(&crate::value::AssetRef) -> Option<crate::value::AssetReference>,
) -> Result<Json, Unstorable> {
    if depth > MAX_DEPTH {
        return Err(Unstorable { kind: "too deeply nested" });
    }
    Ok(match value {
        Value::None => Json::Null,
        Value::Boolean(b) => Json::Bool(*b),
        Value::Number(x) => Json::Number(*x),
        Value::Text(t) => Json::String(t.to_string()),
        Value::List(items) => Json::Array(
            items.iter().map(|v| encode_value(v, depth + 1, reference)).collect::<Result<_, _>>()?,
        ),
        Value::Record(record) => tagged("m", encode_entries(record, depth, reference)?),
        Value::Symbol(s) => tagged("s", Json::String(s.to_string())),
        Value::Path(p) => tagged("p", Json::String(p.to_string())),
        Value::Color(c) => tagged("c", Json::String(color_text(*c))),
        Value::Length { px, pct } => tagged("l", Json::Array(vec![Json::Number(*px), Json::Number(*pct)])),
        Value::Flex(n) => tagged("fr", Json::Number(*n)),
        Value::Duration(ms) => tagged("d", Json::Number(*ms)),
        Value::Angle(deg) => tagged("a", Json::Number(*deg)),
        Value::Time(ms) => tagged("t", Json::String(time_text(*ms))),
        Value::Expr(node) => tagged("e", tagged("m", encode_entries(&node_fields(node), depth, reference)?)),
        Value::Thing(_) => return Err(Unstorable { kind: "thing" }),
        Value::File(_) => return Err(Unstorable { kind: "file" }),
        Value::Image(image) => tagged("image", Json::String(crate::base::base64::encode(image.encoded()))),
        Value::Handle(_) => return Err(Unstorable { kind: "handle" }),
        Value::Source(_) => return Err(Unstorable { kind: "source" }),
        Value::Asset(asset) => {
            let reference =
                reference(asset).ok_or(Unstorable { kind: "an asset whose owner is not loaded" })?;
            let payload = match reference {
                crate::value::AssetReference::Name(reference) => {
                    let valid = match reference.split_once("::") {
                        Some((alias, stem)) => {
                            crate::syntax::lexer::is_name(alias) && crate::syntax::lexer::is_name(stem)
                        }
                        None => crate::syntax::lexer::is_name(&reference),
                    };
                    if !valid {
                        return Err(Unstorable { kind: "an invalid asset reference" });
                    }
                    Json::String(reference)
                }
                crate::value::AssetReference::Exact { package, stem } => {
                    if !crate::syntax::lexer::is_pin(&package) || !crate::syntax::lexer::is_name(&stem) {
                        return Err(Unstorable { kind: "an invalid exact asset reference" });
                    }
                    Json::Object(vec![
                        ("package".to_string(), Json::String(package)),
                        ("stem".to_string(), Json::String(stem)),
                    ])
                }
            };
            let tag = match asset.kind() {
                crate::value::AssetKind::Image => "img",
                crate::value::AssetKind::Vector => "vec",
                crate::value::AssetKind::Font => "font",
            };
            tagged(tag, payload)
        }
    })
}

const DAY_MS: i128 = 86_400_000;

/// The years of the ECMAScript time range, ±8.64e15 ms around 1970
/// (05 §2.1): -271821-04-20 to +275760-09-13.
const MIN_YEAR: i128 = -271_821;
const MAX_YEAR: i128 = 275_760;

/// Days since 1970-01-01 as a proleptic Gregorian date (H. Hinnant's
/// `civil_from_days`).
fn civil_from_days(days: i128) -> (i128, i128, i128) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i128::from(month <= 2);
    (year, month, day)
}

fn days_from_civil(year: i128, month: i128, day: i128) -> i128 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = year.div_euclid(400);
    let yoe = year.rem_euclid(400);
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

/// `YYYY-MM-DDTHH:MM:SS.sssZ` in UTC (04 §3.5); years outside 0–9999 in
/// the ECMAScript expanded form `±YYYYYY`.
fn time_text(ms: f64) -> String {
    let ms = ms as i128;
    let (year, month, day) = civil_from_days(ms.div_euclid(DAY_MS));
    let in_day = ms.rem_euclid(DAY_MS);
    let year = match year {
        0..=9999 => format!("{year:04}"),
        y if y < 0 => format!("-{:06}", -y),
        y => format!("+{y:06}"),
    };
    format!(
        "{year}-{month:02}-{day:02}T{:02}:{:02}:{:02}.{:03}Z",
        in_day / 3_600_000,
        in_day / 60_000 % 60,
        in_day / 1000 % 60,
        in_day % 1000
    )
}

/// Reads the text `time_text` writes.
fn parse_time(text: &str) -> Option<f64> {
    let (sign, rest) = match text.as_bytes().first()? {
        b'+' => (1, text.get(1..)?),
        b'-' => (-1, text.get(1..)?),
        _ => (1, text),
    };
    let (date, clock) = rest.strip_suffix('Z')?.split_once('T')?;
    let mut date_parts = date.rsplitn(3, '-');
    let day: i128 = date_parts.next()?.parse().ok()?;
    let month: i128 = date_parts.next()?.parse().ok()?;
    let year: i128 = sign * date_parts.next()?.parse::<i128>().ok()?;
    let (hms, milli) = clock.split_once('.')?;
    let mut hms = hms.split(':');
    let hour: i128 = hms.next()?.parse().ok()?;
    let minute: i128 = hms.next()?.parse().ok()?;
    let second: i128 = hms.next()?.parse().ok()?;
    let milli: i128 = milli.parse().ok()?;
    // Every field is bounded before any arithmetic: a blob is untrusted.
    if !(MIN_YEAR..=MAX_YEAR).contains(&year)
        || !(1..=12).contains(&month)
        || !(1..=31).contains(&day)
        || !(0..=23).contains(&hour)
        || !(0..=59).contains(&minute)
        || !(0..=59).contains(&second)
        || !(0..=999).contains(&milli)
    {
        return None;
    }
    let ms = days_from_civil(year, month, day) * DAY_MS + ((hour * 60 + minute) * 60 + second) * 1000 + milli;
    if ms.abs() > TIME_LIMIT as i128 {
        return None;
    }
    let text_again = time_text(ms as f64);
    (text_again == text).then_some(ms as f64)
}

fn encode_entries(
    record: &Record,
    depth: usize,
    reference: &dyn Fn(&crate::value::AssetRef) -> Option<crate::value::AssetReference>,
) -> Result<Json, Unstorable> {
    let mut pairs = Vec::with_capacity(record.len());
    for (key, value) in record.iter() {
        pairs.push(Json::Array(vec![
            Json::String(key.to_string()),
            encode_value(value, depth + 1, reference)?,
        ]));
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
        "image" => {
            let encoded = string(inner)?;
            if encoded.len() > crate::raster::MAX_ENCODED_BYTES.div_ceil(3) * 4 {
                return None;
            }
            Value::Image(crate::value::ImageRef::from_encoded(crate::base::base64::decode(encoded)?).ok()?)
        }
        "img" | "vec" | "font" => {
            let kind = match tag {
                "img" => crate::value::AssetKind::Image,
                "vec" => crate::value::AssetKind::Vector,
                _ => crate::value::AssetKind::Font,
            };
            match inner {
                Json::String(reference) => {
                    let valid = match reference.split_once("::") {
                        Some((alias, stem)) => {
                            crate::syntax::lexer::is_name(alias) && crate::syntax::lexer::is_name(stem)
                        }
                        None => crate::syntax::lexer::is_name(reference),
                    };
                    if !valid {
                        return None;
                    }
                    Value::Asset(crate::value::AssetRef::pending(kind, reference))
                }
                Json::Object(fields) if fields.len() == 2 => {
                    let package = string(inner.get("package")?)?;
                    let stem = string(inner.get("stem")?)?;
                    if !crate::syntax::lexer::is_pin(package) || !crate::syntax::lexer::is_name(stem) {
                        return None;
                    }
                    Value::Asset(crate::value::AssetRef::pending_exact(kind, package, stem))
                }
                _ => return None,
            }
        }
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
        "t" => Value::Time(parse_time(string(inner)?)?),
        "e" => {
            let Json::Object(members) = inner else { return None };
            let [(m, entries)] = members.as_slice() else { return None };
            if m != "m" {
                return None;
            }
            let fields = decode_entries(entries, depth)?;
            let op = match fields.get("op") {
                Some(Value::Text(op)) => op.clone(),
                _ => return None,
            };
            Value::expr(node_from_fields(&op, &fields).ok()?)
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
