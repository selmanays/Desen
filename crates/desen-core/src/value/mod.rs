//! Runtime values (spec 05 §2).
//!
//! A `Value` is immutable and shares its parts through `Rc`. The variants here
//! are the plain document values (08 §2.2) and `Expr`, a document node
//! (05 §3.6), and the runtime-only kinds this engine has: thing references,
//! `time`, `file`, sources and handles. Later stages add other kinds
//! (functions) as further variants; code that must work on every value
//! matches them with a final `_` arm.

use std::cell::Cell;
use std::collections::hash_map::Entry;
use std::collections::{BTreeMap, HashMap};
use std::hash::{BuildHasherDefault, DefaultHasher, Hash, Hasher};
use std::rc::Rc;

use crate::syntax::node::Node;
use crate::syntax::normal::for_each_child;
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

/// A source declaration's runtime identity (05 §3.5). Its value is read
/// from the runtime that owns the logical thing, independently of layout.
#[derive(Debug, Clone)]
pub struct SourceRef {
    pub(crate) owner: Rc<()>,
    pub(crate) thing: ThingRef,
    pub(crate) template: bool,
    pub(crate) index: usize,
    pub(crate) result: Rc<crate::types::Type>,
}

impl PartialEq for SourceRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.owner, &other.owner)
            && self.thing == other.thing
            && self.template == other.template
            && self.index == other.index
    }
}

/// A live request identity within one running package (05 section 3.5).
#[derive(Debug, Clone)]
pub struct HandleRef {
    pub(crate) owner: Rc<()>,
    pub(crate) id: u64,
    pub(crate) result: Rc<crate::types::Type>,
}

impl PartialEq for HandleRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.owner, &other.owner) && self.id == other.id
    }
}

/// A `file` (05 §3.6 item 1): bytes with a name and a MIME type, shared
/// through `Rc`. A file is a reference: two files are equal only when they
/// are the same file, so a copy of its bytes is another file.
#[derive(Clone)]
pub struct FileRef(Rc<FileData>);

struct FileData {
    name: Rc<str>,
    mime_type: Rc<str>,
    bytes: Option<Rc<Vec<u8>>>,
    size: u64,
    reference: Option<u64>,
}

impl FileRef {
    /// A new file; `mime_type` is `""` when the type is not known.
    pub fn new(name: &str, mime_type: &str, bytes: Vec<u8>) -> FileRef {
        Self::from_byte_data(name, mime_type, Rc::new(bytes))
    }

    pub(crate) fn from_byte_data(name: &str, mime_type: &str, bytes: Rc<Vec<u8>>) -> FileRef {
        FileRef(Rc::new(FileData {
            name: Rc::from(name),
            mime_type: Rc::from(mime_type),
            size: bytes.len() as u64,
            bytes: Some(bytes),
            reference: None,
        }))
    }

    /// The file's name, like `logo@2x.png`.
    pub fn name(&self) -> &str {
        &self.0.name
    }

    /// The MIME type, or `""` when it is not known.
    pub fn mime_type(&self) -> &str {
        &self.0.mime_type
    }

    /// A user-selected file retains the shell's actual metadata and optional bytes.
    pub(crate) fn from_shell(file: &desen_frame::File) -> FileRef {
        FileRef(Rc::new(FileData {
            name: Rc::from(file.name.as_str()),
            mime_type: Rc::from(file.mime_type.as_str()),
            size: file.size,
            bytes: file.bytes.clone().map(Rc::new),
            reference: Some(file.reference),
        }))
    }

    pub fn bytes(&self) -> Option<&[u8]> {
        self.0.bytes.as_deref().map(Vec::as_slice)
    }
    pub(crate) fn byte_data(&self) -> Option<Rc<Vec<u8>>> {
        self.0.bytes.clone()
    }
    pub fn size(&self) -> u64 {
        self.0.size
    }
    /// The opaque shell reference; package assets have their bytes instead.
    pub fn reference(&self) -> Option<u64> {
        self.0.reference
    }

    /// Whether both are the same file.
    pub fn ptr_eq(a: &FileRef, b: &FileRef) -> bool {
        Rc::ptr_eq(&a.0, &b.0)
    }
}

impl PartialEq for FileRef {
    fn eq(&self, other: &Self) -> bool {
        FileRef::ptr_eq(self, other)
    }
}

/// The bytes are not listed: a file is named by what it is, not by its data.
impl std::fmt::Debug for FileRef {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("File")
            .field("name", &self.name())
            .field("type", &self.mime_type())
            .field("size", &self.size())
            .finish()
    }
}

/// Text keys to values in insertion order; also the representation of a
/// `map<T>` (05 §2.1).
#[derive(Clone, Default)]
pub struct Record {
    entries: Vec<(Rc<str>, Value)>,
    /// Key → position in `entries`, kept once the record is larger than
    /// `INDEXED`, so a map of n entries builds in n log n (05 §14.8).
    index: Option<BTreeMap<Rc<str>, usize>>,
    /// How deep the record nests, once known; see `Value::nesting`.
    depth: Cell<Option<usize>>,
}

/// Up to this many entries a scan is cheaper than an index.
const INDEXED: usize = 16;

impl Record {
    pub fn new() -> Self {
        Record { entries: Vec::new(), index: None, depth: Cell::new(Some(1)) }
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
            // The replaced value may have been the deepest.
            self.depth.set(None);
            return;
        }
        if let Some(depth) = self.depth.get() {
            self.depth.set(Some(depth.max(value.nesting().saturating_add(1))));
        }
        if let Some(index) = &mut self.index {
            index.insert(key.clone(), self.entries.len());
        }
        self.entries.push((key, value));
        if self.index.is_none() && self.entries.len() > INDEXED {
            self.index = Some(self.entries.iter().enumerate().map(|(i, (k, _))| (k.clone(), i)).collect());
        }
    }

    /// 1 plus the nesting of the deepest value.
    fn nesting(&self) -> usize {
        if let Some(depth) = self.depth.get() {
            return depth;
        }
        let depth = self.entries.iter().map(|(_, v)| v.nesting()).max().unwrap_or(0).saturating_add(1);
        self.depth.set(Some(depth));
        depth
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

/// A list's items, shared through `Rc`, and how deep the list nests,
/// counted once when it is built from its items' own depths.
#[derive(Clone)]
pub struct List(Rc<Nested<Vec<Value>>>);

/// An `expr` node, shared through `Rc`, and how deep it nests, counted once
/// when it is built from its children's own depths.
#[derive(Clone)]
pub struct Expr(Rc<Nested<Node>>);

struct Nested<T> {
    value: T,
    depth: usize,
}

impl std::ops::Deref for List {
    type Target = [Value];

    fn deref(&self) -> &[Value] {
        &self.0.value
    }
}

impl std::ops::Deref for Expr {
    type Target = Node;

    fn deref(&self) -> &Node {
        &self.0.value
    }
}

impl List {
    /// Whether both are the same shared list.
    pub fn ptr_eq(a: &List, b: &List) -> bool {
        Rc::ptr_eq(&a.0, &b.0)
    }
}

impl Expr {
    /// Whether both are the same shared node.
    pub fn ptr_eq(a: &Expr, b: &Expr) -> bool {
        Rc::ptr_eq(&a.0, &b.0)
    }
}

/// A shared list equals itself without a look at its items: values never
/// hold a NaN, so every value equals itself.
impl PartialEq for List {
    fn eq(&self, other: &Self) -> bool {
        List::ptr_eq(self, other) || self.0.value == other.0.value
    }
}

impl PartialEq for Expr {
    fn eq(&self, other: &Self) -> bool {
        Expr::ptr_eq(self, other) || self.0.value == other.0.value
    }
}

impl std::fmt::Debug for List {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_list().entries(self.0.value.iter()).finish()
    }
}

impl std::fmt::Debug for Expr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.0.value.fmt(f)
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
    List(List),
    Record(Rc<Record>),
    /// A document node (08 §2.3–§2.6).
    Expr(Expr),
    /// A runtime thing. Never a document value: it has no literal form.
    Thing(ThingRef),
    /// A live source reference; it has no document literal form.
    Source(SourceRef),
    Handle(HandleRef),
    /// `time`: whole milliseconds since 1970-01-01T00:00:00Z, within
    /// ±8.64e15 (05 §2.1). Never a document value.
    Time(f64),
    /// A `file`, compared by identity (05 §3.6 item 1). Never a document
    /// value: it has no literal form.
    File(FileRef),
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
        let depth = items.iter().map(Value::nesting).max().unwrap_or(0).saturating_add(1);
        Value::List(List(Rc::new(Nested { value: items, depth })))
    }

    pub fn record(record: Record) -> Value {
        Value::Record(Rc::new(record))
    }

    pub fn expr(node: Node) -> Value {
        let mut deepest = 0;
        for_each_child(&node, &mut |child| deepest = deepest.max(child.nesting()));
        Value::Expr(Expr(Rc::new(Nested { value: node, depth: deepest.saturating_add(1) })))
    }

    /// How deep the value nests (07 §16 VALUE_NESTING): 0 for a scalar, 1 for
    /// a flat list, record or `expr` node. Containers know their depth, so
    /// this does not walk the value.
    pub fn nesting(&self) -> usize {
        match self {
            Value::List(list) => list.0.depth,
            Value::Record(record) => record.nesting(),
            Value::Expr(expr) => expr.0.depth,
            _ => 0,
        }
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

    /// Feeds `state` a hash that agrees with `==` (05 §7.2): equal values
    /// hash equally. A number hashes as the length it equals, a record's
    /// entries in any order, and an `expr` node only as one, so `==` tells
    /// nodes apart.
    pub fn hash_deep<H: Hasher>(&self, state: &mut H) {
        match self {
            Value::None => state.write_u8(0),
            Value::Boolean(b) => {
                state.write_u8(1);
                b.hash(state);
            }
            Value::Number(x) => {
                state.write_u8(2);
                hash_number(*x, state);
                hash_number(0.0, state);
            }
            Value::Length { px, pct } => {
                state.write_u8(2);
                hash_number(*px, state);
                hash_number(*pct, state);
            }
            Value::Flex(x) => {
                state.write_u8(3);
                hash_number(*x, state);
            }
            Value::Duration(x) => {
                state.write_u8(4);
                hash_number(*x, state);
            }
            Value::Angle(x) => {
                state.write_u8(5);
                hash_number(*x, state);
            }
            Value::Color(c) => {
                state.write_u8(6);
                c.hash(state);
            }
            Value::Text(text) => {
                state.write_u8(7);
                text.hash(state);
            }
            Value::Symbol(name) => {
                state.write_u8(8);
                name.hash(state);
            }
            Value::Path(path) => {
                state.write_u8(9);
                path.hash(state);
            }
            Value::List(items) => {
                state.write_u8(10);
                state.write_usize(items.len());
                for item in items.iter() {
                    item.hash_deep(state);
                }
            }
            Value::Record(record) => {
                state.write_u8(11);
                state.write_usize(record.len());
                // A sum does not depend on the order of its terms.
                let mut sum: u64 = 0;
                for (key, value) in record.iter() {
                    let mut entry = DefaultHasher::new();
                    key.hash(&mut entry);
                    value.hash_deep(&mut entry);
                    sum = sum.wrapping_add(entry.finish());
                }
                state.write_u64(sum);
            }
            Value::Expr(_) => state.write_u8(12),
            Value::Thing(r) => {
                state.write_u8(13);
                r.hash(state);
            }
            Value::Time(ms) => {
                state.write_u8(14);
                hash_number(*ms, state);
            }
            // Files compare by identity; like `expr` nodes they hash only as
            // their kind, so the hash stays deterministic.
            Value::File(_) => state.write_u8(15),
            Value::Handle(handle) => {
                17u8.hash(state);
                handle.id.hash(state);
            }
            Value::Source(source) => {
                state.write_u8(16);
                source.thing.hash(state);
                source.template.hash(state);
                source.index.hash(state);
            }
        }
    }
}

/// `0` and `-0` are equal, so they hash the same.
fn hash_number<H: Hasher>(x: f64, state: &mut H) {
    state.write_u64(if x == 0.0 { 0 } else { x.to_bits() });
}

/// A value as a map key, hashed and compared by deep equality (05 §7.2).
/// Values never hold a NaN, so every key equals itself. The cached depth
/// of a record is its only inner mutability, and neither `==` nor the hash
/// reads it.
#[derive(Debug, Clone)]
struct DeepKey(Value);

impl PartialEq for DeepKey {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}

impl Eq for DeepKey {}

impl Hash for DeepKey {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash_deep(state);
    }
}

/// Values to `T` by deep equality (05 §7.2), found in expected O(1) time.
/// It has no iteration, as a hash map's order is not fixed
/// (docs/engineering.md); its hasher's keys are fixed, so it needs no
/// randomness from the platform.
#[derive(Debug)]
pub struct DeepMap<T>(HashMap<DeepKey, T, BuildHasherDefault<DefaultHasher>>);

impl<T> DeepMap<T> {
    pub fn with_capacity(capacity: usize) -> Self {
        DeepMap(HashMap::with_capacity_and_hasher(capacity, BuildHasherDefault::default()))
    }

    /// What a value deeply equal to `key` maps to.
    pub fn get(&self, key: &Value) -> Option<&T> {
        self.0.get(&DeepKey(key.clone()))
    }

    /// Maps `key` to `value` unless a deeply equal key is mapped already;
    /// whether it was not.
    pub fn insert_first(&mut self, key: Value, value: T) -> bool {
        match self.0.entry(DeepKey(key)) {
            Entry::Occupied(_) => false,
            Entry::Vacant(entry) => {
                entry.insert(value);
                true
            }
        }
    }
}

impl<T> Default for DeepMap<T> {
    fn default() -> Self {
        DeepMap::with_capacity(0)
    }
}

/// Deep structural equality (05 §7.2): numbers by IEEE equality, lengths by
/// component, records as maps, lists in order, `expr` values by structure.
/// A shared text, list, record or node equals itself at once.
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
            (Value::Text(a), Value::Text(b)) => Rc::ptr_eq(a, b) || a == b,
            (Value::Symbol(a), Value::Symbol(b)) => a == b,
            (Value::Path(a), Value::Path(b)) => a == b,
            (Value::List(a), Value::List(b)) => a == b,
            (Value::Record(a), Value::Record(b)) => Rc::ptr_eq(a, b) || a == b,
            (Value::Expr(a), Value::Expr(b)) => a == b,
            (Value::Thing(a), Value::Thing(b)) => a == b,
            (Value::Time(a), Value::Time(b)) => a == b,
            (Value::File(a), Value::File(b)) => a == b,
            (Value::Source(a), Value::Source(b)) => a == b,
            (Value::Handle(a), Value::Handle(b)) => a == b,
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

    fn deep_hash(value: &Value) -> u64 {
        let mut state = DefaultHasher::new();
        value.hash_deep(&mut state);
        state.finish()
    }

    fn record_of(entries: &[(&str, Value)]) -> Value {
        Value::record(entries.iter().map(|(k, v)| (Rc::from(*k), v.clone())).collect())
    }

    /// Pairs that `==` finds equal, though they are built apart or differ in
    /// representation.
    fn equal_pairs() -> Vec<(Value, Value)> {
        let wide: Vec<(String, Value)> =
            (0..40).map(|i| (format!("k{i}"), Value::Number(f64::from(i)))).collect();
        let forward: Record = wide.iter().map(|(k, v)| (Rc::from(k.as_str()), v.clone())).collect();
        let backward: Record = wide.iter().rev().map(|(k, v)| (Rc::from(k.as_str()), v.clone())).collect();
        let node = |name: &str| Value::expr(Node::Var { name: Rc::from(name) });
        vec![
            (Value::Number(0.0), Value::Number(-0.0)),
            (Value::Number(3.0), Value::Length { px: 3.0, pct: 0.0 }),
            (Value::Length { px: 0.0, pct: 50.0 }, Value::Length { px: -0.0, pct: 50.0 }),
            (Value::Duration(-0.0), Value::Duration(0.0)),
            (Value::text("e\u{301}"), Value::Text(Rc::from("\u{E9}"))),
            (
                record_of(&[("id", Value::text("a")), ("n", Value::Number(1.0))]),
                record_of(&[("n", Value::Number(1.0)), ("id", Value::text("a"))]),
            ),
            (Value::record(forward), Value::record(backward)),
            (
                Value::list(vec![record_of(&[("x", Value::list(vec![Value::symbol("s")]))]), Value::None]),
                Value::list(vec![record_of(&[("x", Value::list(vec![Value::symbol("s")]))]), Value::None]),
            ),
            (node("a"), node("a")),
            (
                Value::Thing(ThingRef { index: 2, generation: 1 }),
                Value::Thing(ThingRef { index: 2, generation: 1 }),
            ),
        ]
    }

    #[test]
    fn equal_values_hash_equally() {
        for (a, b) in equal_pairs() {
            assert_eq!(a, b);
            assert_eq!(deep_hash(&a), deep_hash(&b), "{a:?} and {b:?}");
        }
    }

    #[test]
    fn values_of_other_kinds_or_contents_hash_apart() {
        let distinct = [
            Value::None,
            Value::Boolean(false),
            Value::Number(1.0),
            Value::Length { px: 1.0, pct: 1.0 },
            Value::Flex(1.0),
            Value::Duration(1.0),
            Value::Angle(1.0),
            Value::Time(1.0),
            Value::text("a"),
            Value::symbol("a"),
            Value::path("a.b"),
            Value::list(vec![Value::text("a"), Value::text("b")]),
            Value::list(vec![Value::text("b"), Value::text("a")]),
            record_of(&[("a", Value::text("b"))]),
            record_of(&[("b", Value::text("a"))]),
        ];
        for (i, a) in distinct.iter().enumerate() {
            for b in &distinct[i + 1..] {
                assert_ne!(a, b);
                assert_ne!(deep_hash(a), deep_hash(b), "{a:?} and {b:?}");
            }
        }
    }

    #[test]
    fn shared_parts_equal_themselves() {
        let list =
            Value::list((0..1000).map(|i| record_of(&[("id", Value::Number(f64::from(i)))])).collect());
        assert_eq!(list, list.clone());
        let Value::List(items) = &list else { unreachable!() };
        assert_eq!(list, Value::list(items.to_vec()), "a new list of the same items");
        let mut changed = items.to_vec();
        changed[999] = record_of(&[("id", Value::Number(-1.0))]);
        assert_ne!(list, Value::list(changed));
        // A NaN is never a value; here it shows that a shared part is not
        // looked into, while a copy of it is.
        let odd = |v: Value| [Value::list(vec![v.clone()]), record_of(&[("x", v)])];
        for (shared, copy) in odd(Value::Number(f64::NAN)).into_iter().zip(odd(Value::Number(f64::NAN))) {
            assert_eq!(shared, shared.clone());
            assert_ne!(shared, copy);
        }
    }

    #[test]
    fn files_are_equal_only_to_themselves() {
        let file = FileRef::new("logo.png", "image/png", vec![1, 2, 3]);
        let copy = FileRef::new("logo.png", "image/png", vec![1, 2, 3]);
        let shared = Value::File(file.clone());
        assert_eq!(shared, Value::File(file.clone()));
        assert_eq!(deep_hash(&shared), deep_hash(&Value::File(file.clone())));
        assert_ne!(shared, Value::File(copy), "the same bytes are another file");
        assert_ne!(shared, Value::text("logo.png"));
        assert_eq!(
            (file.name(), file.mime_type(), file.bytes()),
            ("logo.png", "image/png", Some(&[1, 2, 3][..]))
        );
        assert_eq!(shared.nesting(), 0);
    }

    #[test]
    fn deep_maps_find_values_by_deep_equality() {
        let mut map = DeepMap::default();
        for (i, (a, _)) in equal_pairs().into_iter().enumerate() {
            assert!(map.insert_first(a, i));
        }
        for (i, (_, b)) in equal_pairs().into_iter().enumerate() {
            assert_eq!(map.get(&b), Some(&i));
            assert!(!map.insert_first(b, usize::MAX), "the first value stays");
            assert_eq!(map.get(&equal_pairs()[i].0), Some(&i));
        }
        assert_eq!(map.get(&Value::text("absent")), None);
    }
}

/// A proven representation of a function's text, used only as a checker fact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextDomain {
    Json,
    DesenSource,
}

/// A schema input facet; it neither changes the text type nor authors a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextFormat {
    IsoTime,
    ExpressionOp,
    Json,
    HexColor,
    Email,
    SymbolName,
}

impl TextFormat {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        match name.trim() {
            "iso-time" => Some(Self::IsoTime),
            "expression-op" => Some(Self::ExpressionOp),
            "json" => Some(Self::Json),
            "hex-color" => Some(Self::HexColor),
            "email" => Some(Self::Email),
            "symbol-name" => Some(Self::SymbolName),
            _ => None,
        }
    }
}
