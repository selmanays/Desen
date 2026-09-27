//! Runtime values (spec 05 §2).
//!
//! A `Value` is immutable and shares its parts through `Rc`. The variants here
//! are the plain document values (08 §2.2) and `Expr`, a document node
//! (05 §3.6). Later stages add the runtime-only kinds (thing references,
//! handles, sources, files, time, functions) as further variants; code that
//! must work on every value matches them with a final `_` arm.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::syntax::node::Node;
use crate::unicode::normalize::nfc;

/// An sRGB color with four 8-bit channels, not premultiplied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// A reference to a runtime thing (05 §3.6 item 2). The running package
/// owns the arena these indices point into; a stale generation is a detached
/// thing (07 §8.5). Things compare by identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ThingRef {
    pub index: u32,
    pub generation: u32,
}

/// Text keys to values in insertion order; also the representation of a
/// `map<T>` (05 §2.1).
#[derive(Clone, Default)]
pub struct Record {
    entries: Vec<(Rc<str>, Value)>,
    /// Key → position in `entries`, kept once the record is larger than
    /// `INDEXED`, so a map of n entries builds in n log n (05 §14.8).
    index: Option<BTreeMap<Rc<str>, usize>>,
}

/// Up to this many entries a scan is cheaper than an index.
const INDEXED: usize = 16;

impl Record {
    pub fn new() -> Self {
        Record { entries: Vec::new(), index: None }
    }

    fn position(&self, key: &str) -> Option<usize> {
        match &self.index {
            Some(index) => index.get(key).copied(),
            None => self.entries.iter().position(|(k, _)| &**k == key),
        }
    }

    /// Inserts or replaces; a replaced key keeps its first position.
    pub fn insert(&mut self, key: Rc<str>, value: Value) {
        if let Some(entry) = self.position(&key).and_then(|i| self.entries.get_mut(i)) {
            entry.1 = value;
            return;
        }
        if let Some(index) = &mut self.index {
            index.insert(key.clone(), self.entries.len());
        }
        self.entries.push((key, value));
        if self.index.is_none() && self.entries.len() > INDEXED {
            self.index = Some(self.entries.iter().enumerate().map(|(i, (k, _))| (k.clone(), i)).collect());
        }
    }

    pub fn get(&self, key: &str) -> Option<&Value> {
        self.position(key).and_then(|i| self.entries.get(i)).map(|(_, v)| v)
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&Rc<str>, &Value)> {
        self.entries.iter().map(|(k, v)| (k, v))
    }

    pub fn entries(&self) -> &[(Rc<str>, Value)] {
        &self.entries
    }
}

/// The entries only: the index is a cache of them.
impl std::fmt::Debug for Record {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Record").field("entries", &self.entries).finish()
    }
}

impl FromIterator<(Rc<str>, Value)> for Record {
    fn from_iter<I: IntoIterator<Item = (Rc<str>, Value)>>(iter: I) -> Self {
        let mut record = Record::new();
        for (key, value) in iter {
            record.insert(key, value);
        }
        record
    }
}

/// Records compare as maps: the same keys with equal values, in any order
/// (05 §7.2).
impl PartialEq for Record {
    fn eq(&self, other: &Self) -> bool {
        self.len() == other.len() && self.iter().all(|(k, v)| other.get(k) == Some(v))
    }
}

#[derive(Debug, Clone)]
pub enum Value {
    None,
    Boolean(bool),
    /// A finite binary64; never `-0`.
    Number(f64),
    /// `px + pct%` with `pct != 0`; a length with `pct == 0` is a `Number`.
    Length {
        px: f64,
        pct: f64,
    },
    /// `desen::Flex`: a count of `fr`.
    Flex(f64),
    /// Milliseconds.
    Duration(f64),
    /// Degrees, never wrapped.
    Angle(f64),
    Color(Color),
    /// NFC text.
    Text(Rc<str>),
    Symbol(Rc<str>),
    /// Two or more dot-joined segments.
    Path(Rc<str>),
    List(Rc<[Value]>),
    Record(Rc<Record>),
    /// A document node (08 §2.3–§2.6).
    Expr(Rc<Node>),
    /// A runtime thing. Never a document value: it has no literal form.
    Thing(ThingRef),
    /// `time`: whole milliseconds since 1970-01-01T00:00:00Z, within
    /// ±8.64e15 (05 §2.1). Never a document value.
    Time(f64),
}

fn no_negative_zero(x: f64) -> f64 {
    if x == 0.0 { 0.0 } else { x }
}

impl Value {
    /// A number; `None` for a non-finite `x` (numbers are always finite).
    pub fn number(x: f64) -> Option<Value> {
        x.is_finite().then(|| Value::Number(no_negative_zero(x)))
    }

    /// A length; a zero percentage makes it a plain number.
    pub fn length(px: f64, pct: f64) -> Option<Value> {
        if !px.is_finite() || !pct.is_finite() {
            return None;
        }
        if pct == 0.0 {
            return Some(Value::Number(no_negative_zero(px)));
        }
        Some(Value::Length { px: no_negative_zero(px), pct })
    }

    pub fn flex(fr: f64) -> Option<Value> {
        fr.is_finite().then(|| Value::Flex(no_negative_zero(fr)))
    }

    pub fn duration(ms: f64) -> Option<Value> {
        ms.is_finite().then(|| Value::Duration(no_negative_zero(ms)))
    }

    pub fn angle(deg: f64) -> Option<Value> {
        deg.is_finite().then(|| Value::Angle(no_negative_zero(deg)))
    }

    /// Text, normalized to NFC.
    pub fn text(text: &str) -> Value {
        Value::Text(Rc::from(nfc(text).as_str()))
    }

    pub fn symbol(name: &str) -> Value {
        Value::Symbol(Rc::from(name))
    }

    pub fn path(path: &str) -> Value {
        Value::Path(Rc::from(path))
    }

    pub fn list(items: Vec<Value>) -> Value {
        Value::List(Rc::from(items))
    }

    pub fn record(record: Record) -> Value {
        Value::Record(Rc::new(record))
    }

    pub fn expr(node: Node) -> Value {
        Value::Expr(Rc::new(node))
    }

    pub fn is_none(&self) -> bool {
        matches!(self, Value::None)
    }

    pub fn as_node(&self) -> Option<&Node> {
        match self {
            Value::Expr(node) => Some(node),
            _ => None,
        }
    }

    /// True for a value made only of literals (08 §2.1): no `Expr` inside.
    pub fn is_plain(&self) -> bool {
        match self {
            Value::Expr(_) => false,
            Value::List(items) => items.iter().all(Value::is_plain),
            Value::Record(record) => record.iter().all(|(_, v)| v.is_plain()),
            _ => true,
        }
    }

    fn as_length(&self) -> Option<(f64, f64)> {
        match self {
            Value::Number(x) => Some((*x, 0.0)),
            Value::Length { px, pct } => Some((*px, *pct)),
            _ => None,
        }
    }
}

/// Deep structural equality (05 §7.2): numbers by IEEE equality, lengths by
/// component, records as maps, lists in order, `expr` values by structure.
impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::None, Value::None) => true,
            (Value::Boolean(a), Value::Boolean(b)) => a == b,
            (Value::Number(_) | Value::Length { .. }, Value::Number(_) | Value::Length { .. }) => {
                self.as_length() == other.as_length()
            }
            (Value::Flex(a), Value::Flex(b)) => a == b,
            (Value::Duration(a), Value::Duration(b)) => a == b,
            (Value::Angle(a), Value::Angle(b)) => a == b,
            (Value::Color(a), Value::Color(b)) => a == b,
            (Value::Text(a), Value::Text(b)) => a == b,
            (Value::Symbol(a), Value::Symbol(b)) => a == b,
            (Value::Path(a), Value::Path(b)) => a == b,
            (Value::List(a), Value::List(b)) => a == b,
            (Value::Record(a), Value::Record(b)) => a == b,
            (Value::Expr(a), Value::Expr(b)) => a == b,
            (Value::Thing(a), Value::Thing(b)) => a == b,
            (Value::Time(a), Value::Time(b)) => a == b,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_zero_and_lengths() {
        assert!(matches!(Value::number(-0.0), Some(Value::Number(x)) if x.is_sign_positive()));
        assert_eq!(Value::length(12.0, 0.0), Some(Value::Number(12.0)));
        assert!(matches!(Value::length(-16.0, 100.0), Some(Value::Length { .. })));
        assert_eq!(Value::number(f64::INFINITY), None);
        assert_eq!(Value::number(f64::NAN), None);
    }

    #[test]
    fn text_is_nfc() {
        assert_eq!(Value::text("e\u{301}"), Value::Text(Rc::from("\u{E9}")));
    }

    #[test]
    fn records_compare_as_maps() {
        let a: Record = [(Rc::from("x"), Value::Number(1.0)), (Rc::from("y"), Value::Boolean(true))]
            .into_iter()
            .collect();
        let b: Record = [(Rc::from("y"), Value::Boolean(true)), (Rc::from("x"), Value::Number(1.0))]
            .into_iter()
            .collect();
        assert_eq!(Value::record(a.clone()), Value::record(b));
        let c: Record = [(Rc::from("x"), Value::Number(2.0))].into_iter().collect();
        assert_ne!(Value::record(a), Value::record(c));
    }

    #[test]
    fn lists_compare_in_order_and_kinds_differ() {
        let a = Value::list(vec![Value::symbol("a"), Value::symbol("b")]);
        let b = Value::list(vec![Value::symbol("b"), Value::symbol("a")]);
        assert_ne!(a, b);
        assert_ne!(Value::symbol("a.b"), Value::path("a.b"));
        assert_ne!(Value::Number(1.0), Value::Length { px: 0.0, pct: 1.0 });
        assert_ne!(Value::Duration(1.0), Value::Number(1.0));
    }

    #[test]
    fn inserting_a_key_twice_keeps_its_place() {
        let mut record = Record::new();
        record.insert(Rc::from("a"), Value::Number(1.0));
        record.insert(Rc::from("b"), Value::Number(2.0));
        record.insert(Rc::from("a"), Value::Number(3.0));
        let keys: Vec<&str> = record.iter().map(|(k, _)| &**k).collect();
        assert_eq!(keys, ["a", "b"]);
        assert_eq!(record.get("a"), Some(&Value::Number(3.0)));
    }

    #[test]
    fn large_records_keep_their_order_and_find_their_keys() {
        let mut record = Record::new();
        for i in 0..100 {
            record.insert(Rc::from(format!("k{i}").as_str()), Value::Number(f64::from(i)));
        }
        record.insert(Rc::from("k3"), Value::Number(-1.0));
        record.insert(Rc::from("k40"), Value::Number(-2.0));
        assert_eq!(record.len(), 100);
        assert_eq!(record.get("k3"), Some(&Value::Number(-1.0)));
        assert_eq!(record.get("k40"), Some(&Value::Number(-2.0)));
        assert_eq!(record.get("k99"), Some(&Value::Number(99.0)));
        assert_eq!(record.get("k100"), None);
        let keys: Vec<&str> = record.iter().map(|(k, _)| &**k).skip(2).take(3).collect();
        assert_eq!(keys, ["k2", "k3", "k4"]);
        let reversed: Record = record.entries().iter().rev().cloned().collect();
        assert_eq!(reversed, record, "records compare as maps");
    }
}
