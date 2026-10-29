//! Typed JSON (spec 04 §10): arguments to JSON and results from JSON, by
//! their contract types, with the `fields` renames of 04 §11.3.
//!
//! A record field's JSON name comes from the key `Scope.field`: the scope
//! is the nearest named type on the way to the record (`Task.title`), or,
//! when there is none, the path from the parameter or `result` through the
//! inline records' fields (`result.meta.nextCursor`). Lists, maps,
//! optionals and unions do not add to the path. An entry's `fields` wins
//! over the global ones for the same key.

use super::expand;
use super::tree::{JsonKind, JsonNode};
use crate::base::base64;
use crate::base::json::Json;
use crate::eval::limits::{COLLECTION_ENTRIES, TEXT_CODE_POINTS, VALUE_NESTING};
use crate::eval::{color_text, hex_color, is_symbol, iso_text, parse_iso};
use crate::types::{Field, Type, TypeEnv, equivalent};
use crate::unicode::nfc;
use crate::value::{FileRef, Record, Value};

/// How many steps a value may take through names, optionals and unions
/// without going into an item: a type like `type A = A?` would never end.
const NAME_CHAIN: usize = 64;

/// What a `datapath` holds (04 §10, the `datapath` row).
const STEP: &str = "a text or a non-negative integer";

/// Where the walk is: how deep in the value (VALUE_NESTING, 07 §16), and
/// how many steps it has taken on the same value.
#[derive(Debug, Clone, Copy, Default)]
struct Depth {
    nesting: usize,
    hops: usize,
}

impl Depth {
    /// Into an item, a member or a field.
    fn item(self) -> Result<Depth, Mismatch> {
        if self.nesting >= VALUE_NESTING {
            return Err(Mismatch::new(format!("a value nested at most {VALUE_NESTING} deep")));
        }
        Ok(Depth { nesting: self.nesting + 1, hops: 0 })
    }

    /// Through a name, an optional, a union or a stream: the same value.
    fn hop(self) -> Result<Depth, Mismatch> {
        if self.hops >= NAME_CHAIN {
            return Err(Mismatch::new("a value of a type whose names come to an end"));
        }
        Ok(Depth { nesting: self.nesting, hops: self.hops + 1 })
    }
}

/// The renames in effect for one entry.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Renames<'a> {
    pub entry: &'a [(String, String)],
    pub global: &'a [(String, String)],
}

impl<'a> Renames<'a> {
    /// The JSON name of `field` of the record at `scope`.
    fn json_name<'n>(&self, scope: Option<&str>, field: &'n str) -> &'n str
    where
        'a: 'n,
    {
        let Some(scope) = scope else { return field };
        let matches = |key: &str| {
            key.strip_prefix(scope).and_then(|rest| rest.strip_prefix('.')).is_some_and(|rest| rest == field)
        };
        let find =
            |list: &'a [(String, String)]| list.iter().find(|(key, _)| matches(key)).map(|(_, v)| v.as_str());
        find(self.entry).or_else(|| find(self.global)).unwrap_or(field)
    }
}

/// The scope of a record's fields: the named type's name, or the path to
/// an inline record.
fn field_scope(scope: Option<&str>, field: &str) -> Option<String> {
    scope.map(|scope| format!("{scope}.{field}"))
}

/// Why a value and its type do not match (the `shape` kind, R7301), with
/// where in the JSON: its steps from the outside in.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Mismatch {
    /// The steps, innermost first.
    steps: Vec<String>,
    pub expected: String,
}

impl Mismatch {
    fn new(expected: impl Into<String>) -> Mismatch {
        Mismatch { steps: Vec::new(), expected: expected.into() }
    }

    fn inside(mut self, step: impl Into<String>) -> Mismatch {
        self.steps.push(step.into());
        self
    }

    /// Where the mismatch is, as a JSON Pointer.
    pub fn pointer(&self) -> String {
        let mut out = String::new();
        for step in self.steps.iter().rev() {
            out.push('/');
            out.push_str(&step.replace('~', "~0").replace('/', "~1"));
        }
        out
    }
}

/// Why an argument cannot be written as JSON.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Unwritable {
    /// The value does not match its type (`shape`, R7301).
    Shape(Mismatch),
    /// A file without a declared `file` contract type (`network`, R7303).
    File,
}

impl From<Mismatch> for Unwritable {
    fn from(mismatch: Mismatch) -> Unwritable {
        Unwritable::Shape(mismatch)
    }
}

/// Reads and writes contract values of one entry.
pub(crate) struct Codec<'a> {
    pub types: &'a dyn TypeEnv,
    pub renames: Renames<'a>,
}

/// A union's members, through names: its symbols (`None` for the open
/// `symbol` type), whether it takes `none`, and its other members.
struct Members {
    symbols: Option<Vec<std::rc::Rc<str>>>,
    has_symbols: bool,
    optional: bool,
    others: Vec<Type>,
}

impl Codec<'_> {
    fn expand(&self, ty: &Type) -> Type {
        expand(ty, self.types)
    }

    /// Whether a record field of type `ty` may be left out: its type takes
    /// `none`, also through a name (05 §3.3 items 1 and 4).
    fn optional(&self, ty: &Type) -> bool {
        self.expand(ty).is_optional()
    }

    /// Whether `ty` is `datapath`, which is `list<text | number>` (05
    /// §3.1). Its row of 04 §10 takes only strings and non-negative
    /// integers; in a contract no other list has that type, since the
    /// union `text | number` is D4004 (04 §8.2 item 5).
    fn is_datapath(&self, ty: &Type) -> bool {
        equivalent(ty, &Type::datapath(), self.types)
    }

    /// The scope a named type gives its fields: a package type's name.
    fn named_scope<'t>(ty: &'t Type, scope: Option<&'t str>) -> Option<&'t str> {
        match ty {
            Type::Named(name) if name.package.is_none() => Some(&name.name),
            Type::Named(_) => None,
            _ => scope,
        }
    }

    fn members(&self, ty: &Type) -> Members {
        let mut out =
            Members { symbols: Some(Vec::new()), has_symbols: false, optional: false, others: Vec::new() };
        let mut stack = vec![(ty.clone(), 0)];
        while let Some((ty, depth)) = stack.pop() {
            if depth > NAME_CHAIN {
                continue;
            }
            match ty {
                Type::Union(members) => stack.extend(members.iter().rev().map(|m| (m.clone(), depth + 1))),
                Type::Optional(inner) => {
                    out.optional = true;
                    stack.push((*inner, depth + 1));
                }
                Type::None => out.optional = true,
                Type::Symbols(names) => {
                    out.has_symbols = true;
                    if let Some(symbols) = &mut out.symbols {
                        symbols.extend(names.iter().cloned());
                    }
                }
                Type::Symbol => {
                    out.has_symbols = true;
                    out.symbols = None;
                }
                Type::Named(_) => match self.expand(&ty) {
                    expanded @ (Type::Union(_)
                    | Type::Optional(_)
                    | Type::None
                    | Type::Symbols(_)
                    | Type::Symbol) => stack.push((expanded, depth + 1)),
                    _ => out.others.push(ty),
                },
                other => out.others.push(other),
            }
        }
        out
    }

    // ---- JSON to values ----------------------------------------------------------------

    /// Decodes `json` as a value of `ty` (04 §10, the decoding column).
    /// `text` is the JSON's text, for number tokens; `scope` names the
    /// record fields' rename keys (`result` for a result).
    pub fn decode(
        &self,
        text: &str,
        json: &JsonNode,
        ty: &Type,
        scope: Option<&str>,
    ) -> Result<Value, Mismatch> {
        self.read(text, json, ty, scope, Depth::default())
    }

    fn read(
        &self,
        text: &str,
        json: &JsonNode,
        ty: &Type,
        scope: Option<&str>,
        at: Depth,
    ) -> Result<Value, Mismatch> {
        let expected = || Mismatch::new(format!("a `{ty}`"));
        let string = || json.as_str().ok_or_else(expected);
        Ok(match ty {
            Type::Any => self.read_any(text, json, at)?,
            Type::None => match json.kind {
                JsonKind::Null => Value::None,
                _ => return Err(expected()),
            },
            Type::Optional(inner) => match json.kind {
                JsonKind::Null => Value::None,
                _ => self.read(text, json, inner, scope, at.hop()?)?,
            },
            Type::Boolean => match json.kind {
                JsonKind::Bool(b) => Value::Boolean(b),
                _ => return Err(expected()),
            },
            Type::Number | Type::Length => Value::Number(number(text, json).ok_or_else(expected)?),
            Type::Duration => Value::Duration(number(text, json).ok_or_else(expected)?),
            Type::Angle => Value::Angle(number(text, json).ok_or_else(expected)?),
            Type::Text => Value::text(checked_text(string()?)?),
            Type::Symbol => {
                let name = string()?;
                if !is_symbol(name) {
                    return Err(expected());
                }
                Value::symbol(name)
            }
            Type::Symbols(members) => {
                let name = string()?;
                if !members.iter().any(|m| **m == *name) {
                    return Err(expected());
                }
                Value::symbol(name)
            }
            Type::Path => {
                let path = string()?;
                let names = path.split('.');
                if names.clone().count() < 2 || !names.into_iter().all(crate::syntax::lexer::is_name) {
                    return Err(expected());
                }
                Value::path(path)
            }
            Type::Time => {
                let iso = string()?;
                // A `date-time`: a date alone is not one.
                let ms = parse_iso(iso).filter(|_| iso.len() > 10).ok_or_else(expected)?;
                crate::eval::ops::time_value(ms).map_err(|_| expected())?
            }
            Type::Color => {
                let hex = string()?;
                match hex.strip_prefix('#').and_then(|_| hex_color(hex)) {
                    Some(color) => Value::Color(color),
                    None => return Err(expected()),
                }
            }
            Type::List(_) if self.is_datapath(ty) => self.read_datapath(text, json, at)?,
            Type::List(element) => {
                let items = json.items().ok_or_else(expected)?;
                if items.len() > COLLECTION_ENTRIES {
                    return Err(Mismatch::new(format!("at most {COLLECTION_ENTRIES} items")));
                }
                let mut out = Vec::with_capacity(items.len());
                let inner = at.item()?;
                for (index, item) in items.iter().enumerate() {
                    out.push(
                        self.read(text, item, element, scope, inner)
                            .map_err(|m| m.inside(index.to_string()))?,
                    );
                }
                Value::list(out)
            }
            Type::Map(element) => {
                let members = json.members().ok_or_else(expected)?;
                if members.len() > COLLECTION_ENTRIES {
                    return Err(Mismatch::new(format!("at most {COLLECTION_ENTRIES} entries")));
                }
                let mut out = Record::new();
                let inner = at.item()?;
                for member in members {
                    let key = nfc(&member.name);
                    if out.get(&key).is_some() {
                        return Err(Mismatch::new("a map whose keys differ").inside(member.name.clone()));
                    }
                    let value = self
                        .read(text, &member.value, element, scope, inner)
                        .map_err(|m| m.inside(member.name.clone()))?;
                    out.insert(key.as_str().into(), value);
                }
                Value::record(out)
            }
            Type::File => {
                let members = json.members().ok_or_else(expected)?;
                let field = |name: &str| -> Result<&str, Mismatch> {
                    let mut found = members.iter().filter(|member| member.name == name);
                    let value = found.next().and_then(|member| member.value.as_str());
                    if found.next().is_some() {
                        return Err(Mismatch::new("a unique file field").inside(name));
                    }
                    value.ok_or_else(|| Mismatch::new("a text file field").inside(name))
                };
                let name = checked_text(field("name")?)?;
                let mime_type = checked_text(field("type")?)?;
                let data = field("data")?;
                let max = super::response::RESPONSE_SIZE;
                if data.len() > max.div_ceil(3) * 4 {
                    return Err(Mismatch::new("a file no larger than 16 MiB"));
                }
                let bytes = base64::decode(data)
                    .filter(|bytes| bytes.len() <= max)
                    .ok_or_else(|| Mismatch::new("padded RFC 4648 base64 file data").inside("data"))?;
                Value::File(FileRef::new(name, mime_type, bytes))
            }
            Type::Record(fields) => self.read_record(text, json, fields, scope, at)?,
            Type::Named(_) => {
                let inner_scope = Self::named_scope(ty, scope);
                self.read(text, json, &self.expand(ty), inner_scope, at.hop()?)?
            }
            Type::Union(_) => self.read_union(text, json, ty, scope, at)?,
            Type::Stream(chunk) => self.read(text, json, chunk, scope, at.hop()?)?,
            _ => return Err(expected()),
        })
    }

    fn read_record(
        &self,
        text: &str,
        json: &JsonNode,
        fields: &[Field],
        scope: Option<&str>,
        at: Depth,
    ) -> Result<Value, Mismatch> {
        let members = json.members().ok_or_else(|| Mismatch::new("an object"))?;
        let mut out = Record::new();
        let inner = at.item()?;
        for field in fields {
            let name = self.renames.json_name(scope, &field.name);
            let mut found = members.iter().filter(|m| m.name == name);
            let first = found.next();
            if found.next().is_some() {
                return Err(Mismatch::new(format!("an object with one member `{name}`")));
            }
            let value = match first {
                Some(member) if member.value.kind != JsonKind::Null => {
                    let field_scope = field_scope(scope, &field.name);
                    self.read(text, &member.value, &field.ty, field_scope.as_deref(), inner)
                        .map_err(|m| m.inside(name))?
                }
                _ if self.optional(&field.ty) => Value::None,
                _ => return Err(Mismatch::new(format!("an object with the member `{name}`"))),
            };
            out.insert(field.name.clone(), value);
        }
        Ok(Value::record(out))
    }

    fn read_union(
        &self,
        text: &str,
        json: &JsonNode,
        ty: &Type,
        scope: Option<&str>,
        at: Depth,
    ) -> Result<Value, Mismatch> {
        let members = self.members(ty);
        let expected = || Mismatch::new(format!("a `{ty}`"));
        match (&json.kind, members.has_symbols) {
            (JsonKind::Null, _) if members.optional => return Ok(Value::None),
            (JsonKind::String(name), true) => {
                let named = match &members.symbols {
                    Some(symbols) => symbols.iter().any(|s| **s == **name),
                    None => is_symbol(name),
                };
                return if named { Ok(Value::symbol(name)) } else { Err(expected()) };
            }
            _ => {}
        }
        let next = at.hop()?;
        members
            .others
            .iter()
            .find_map(|member| self.read(text, json, member, scope, next).ok())
            .ok_or_else(expected)
    }

    /// The `datapath` row: an array of strings and non-negative integers.
    fn read_datapath(&self, text: &str, json: &JsonNode, at: Depth) -> Result<Value, Mismatch> {
        let items = json.items().ok_or_else(|| Mismatch::new("a `datapath`"))?;
        if items.len() > COLLECTION_ENTRIES {
            return Err(Mismatch::new(format!("at most {COLLECTION_ENTRIES} items")));
        }
        at.item()?;
        let mut out = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let step = match &item.kind {
                JsonKind::String(name) => checked_text(name).map(Value::text),
                JsonKind::Number(_) => number(text, item)
                    .filter(|x| is_step_number(*x))
                    .map(Value::Number)
                    .ok_or_else(|| Mismatch::new(STEP)),
                _ => Err(Mismatch::new(STEP)),
            };
            out.push(step.map_err(|m| m.inside(index.to_string()))?);
        }
        Ok(Value::list(out))
    }

    /// The `any` row: untagged, objects as maps.
    fn read_any(&self, text: &str, json: &JsonNode, at: Depth) -> Result<Value, Mismatch> {
        Ok(match &json.kind {
            JsonKind::Null => Value::None,
            JsonKind::Bool(b) => Value::Boolean(*b),
            JsonKind::Number(_) => {
                Value::Number(number(text, json).ok_or_else(|| Mismatch::new("a number"))?)
            }
            JsonKind::String(s) => Value::text(checked_text(s)?),
            JsonKind::Array(_) => self.read(text, json, &Type::list(Type::Any), None, at.hop()?)?,
            JsonKind::Object(_) => self.read(text, json, &Type::map(Type::Any), None, at.hop()?)?,
        })
    }

    // ---- Values to JSON ----------------------------------------------------------------

    /// Encodes `value` as a `ty` (04 §10, the encoding column).
    pub fn encode(&self, value: &Value, ty: &Type, scope: Option<&str>) -> Result<Json, Unwritable> {
        self.write(value, ty, scope, Depth::default())
    }

    fn write(&self, value: &Value, ty: &Type, scope: Option<&str>, at: Depth) -> Result<Json, Unwritable> {
        let expected = || Unwritable::Shape(Mismatch::new(format!("a `{ty}`")));
        Ok(match (ty, value) {
            (Type::File, Value::File(file)) => {
                let bytes = file.bytes().ok_or(Unwritable::File)?;
                if bytes.len() > super::response::RESPONSE_SIZE {
                    return Err(Unwritable::File);
                }
                Json::Object(vec![
                    ("name".into(), Json::String(file.name().into())),
                    ("type".into(), Json::String(file.mime_type().into())),
                    ("data".into(), Json::String(base64::encode(bytes))),
                ])
            }
            (Type::Any, _) => self.write_any(value, at)?,
            (Type::Optional(_) | Type::None, Value::None) => Json::Null,
            (Type::Optional(inner), _) => self.write(value, inner, scope, at.hop()?)?,
            (Type::Boolean, Value::Boolean(b)) => Json::Bool(*b),
            (Type::Number | Type::Length | Type::Angle, Value::Number(x))
            | (Type::Angle, Value::Angle(x))
            | (Type::Duration, Value::Duration(x)) => Json::Number(*x),
            (Type::Duration, Value::Number(x)) if *x == 0.0 => Json::Number(0.0),
            (Type::Text, Value::Text(t)) => Json::String(t.to_string()),
            (Type::Symbol, Value::Symbol(name)) => Json::String(name.to_string()),
            (Type::Symbols(members), Value::Symbol(name)) if members.contains(name) => {
                Json::String(name.to_string())
            }
            (Type::Path, Value::Path(path) | Value::Symbol(path)) => Json::String(path.to_string()),
            (Type::Time, Value::Time(ms)) => Json::String(time_text(*ms).ok_or_else(expected)?),
            (Type::Color, Value::Color(color)) => Json::String(color_text(*color)),
            (Type::List(_), Value::List(items)) if self.is_datapath(ty) => {
                at.item()?;
                let mut out = Vec::with_capacity(items.len());
                for (index, item) in items.iter().enumerate() {
                    out.push(match item {
                        Value::Text(t) => Json::String(t.to_string()),
                        Value::Number(x) if is_step_number(*x) => Json::Number(*x),
                        _ => return Err(Mismatch::new(STEP).inside(index.to_string()).into()),
                    });
                }
                Json::Array(out)
            }
            (Type::List(element), Value::List(items)) => {
                let mut out = Vec::with_capacity(items.len());
                let inner = at.item()?;
                for (index, item) in items.iter().enumerate() {
                    out.push(
                        self.write(item, element, scope, inner).map_err(|e| inside(e, index.to_string()))?,
                    );
                }
                Json::Array(out)
            }
            (Type::Map(element), Value::Record(map)) => {
                let mut out = Vec::with_capacity(map.len());
                let inner = at.item()?;
                for (key, item) in map.iter() {
                    out.push((
                        key.to_string(),
                        self.write(item, element, scope, inner).map_err(|e| inside(e, key.to_string()))?,
                    ));
                }
                Json::Object(out)
            }
            (Type::Record(fields), Value::Record(record)) => {
                let mut out = Vec::with_capacity(fields.len());
                let inner = at.item()?;
                for field in fields.iter() {
                    let name = self.renames.json_name(scope, &field.name);
                    match record.get(&field.name) {
                        None | Some(Value::None) if self.optional(&field.ty) => {}
                        None | Some(Value::None) => {
                            return Err(
                                Mismatch::new(format!("a record with the field `{}`", field.name)).into()
                            );
                        }
                        Some(item) => {
                            let field_scope = field_scope(scope, &field.name);
                            let json = self
                                .write(item, &field.ty, field_scope.as_deref(), inner)
                                .map_err(|e| inside(e, name.to_string()))?;
                            out.push((name.to_string(), json));
                        }
                    }
                }
                Json::Object(out)
            }
            (Type::Named(_), _) => {
                let inner_scope = Self::named_scope(ty, scope);
                self.write(value, &self.expand(ty), inner_scope, at.hop()?)?
            }
            (Type::Union(_), _) => {
                let members = self.members(ty);
                match value {
                    Value::None if members.optional => Json::Null,
                    Value::Symbol(name)
                        if members.has_symbols
                            && members.symbols.as_ref().is_none_or(|s| s.contains(name)) =>
                    {
                        Json::String(name.to_string())
                    }
                    _ => {
                        let mut file = false;
                        let next = at.hop()?;
                        let found = members.others.iter().find_map(|member| {
                            match self.write(value, member, scope, next) {
                                Ok(json) => Some(json),
                                Err(Unwritable::File) => {
                                    file = true;
                                    None
                                }
                                Err(Unwritable::Shape(_)) => None,
                            }
                        });
                        match found {
                            Some(json) => json,
                            None if file => return Err(Unwritable::File),
                            None => return Err(expected()),
                        }
                    }
                }
            }
            _ => return Err(expected()),
        })
    }

    /// The `any` row: by the value's runtime kind.
    fn write_any(&self, value: &Value, at: Depth) -> Result<Json, Unwritable> {
        let unwritable =
            |what: &str| Unwritable::Shape(Mismatch::new(format!("a value JSON can hold, not {what}")));
        Ok(match value {
            Value::None => Json::Null,
            Value::Boolean(b) => Json::Bool(*b),
            Value::Number(x) | Value::Duration(x) | Value::Angle(x) => Json::Number(*x),
            Value::Text(t) | Value::Symbol(t) | Value::Path(t) => Json::String(t.to_string()),
            Value::Color(color) => Json::String(color_text(*color)),
            Value::Time(ms) => {
                Json::String(time_text(*ms).ok_or_else(|| unwritable("a time beyond year 9999"))?)
            }
            Value::List(_) => self.write(value, &Type::list(Type::Any), None, at.hop()?)?,
            Value::Record(_) => self.write(value, &Type::map(Type::Any), None, at.hop()?)?,
            Value::Length { .. } => return Err(unwritable("a length with a percentage")),
            Value::Flex(_) => return Err(unwritable("a `desen::Flex`")),
            Value::Expr(_) => return Err(unwritable("an `expr`")),
            Value::Thing(_) => return Err(unwritable("a thing")),
            // The contract writes no files yet (docs/mvp-subset.md).
            Value::File(_) => return Err(Unwritable::File),
            Value::Image(_) => return Err(unwritable("a decoded image")),
            Value::Handle(_) => return Err(unwritable("a handle")),
            Value::Source(_) => return Err(unwritable("a source")),
            Value::Asset(asset) => return Err(unwritable(asset.kind().name())),
        })
    }
}

fn inside(error: Unwritable, step: String) -> Unwritable {
    match error {
        Unwritable::Shape(mismatch) => Unwritable::Shape(mismatch.inside(step)),
        Unwritable::File => Unwritable::File,
    }
}

/// A JSON number as a number: not an integer token beyond ±2^53.
fn number(text: &str, json: &JsonNode) -> Option<f64> {
    match json.kind {
        JsonKind::Number(x) if !json.is_unsafe_integer(text) => Some(x),
        _ => None,
    }
}

/// A number step of a `datapath`: a non-negative integer.
fn is_step_number(x: f64) -> bool {
    x >= 0.0 && x.fract() == 0.0
}

/// A decoded text within TEXT_CODE_POINTS.
fn checked_text(text: &str) -> Result<&str, Mismatch> {
    if text.len() > TEXT_CODE_POINTS && text.chars().count() > TEXT_CODE_POINTS {
        return Err(Mismatch::new(format!("a text of at most {TEXT_CODE_POINTS} code points")));
    }
    Ok(text)
}

/// `YYYY-MM-DDTHH:MM:SS.sssZ` (04 §10): only years 0000–9999 have it.
fn time_text(ms: f64) -> Option<String> {
    let iso = iso_text(ms);
    (iso.len() == 24).then_some(iso)
}
