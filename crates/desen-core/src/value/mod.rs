//! Runtime values (spec 05 §2).
//!
//! A `Value` is immutable and shares its parts through `Rc`. The variants here
//! are the plain document values (08 §2.2) and `Expr`, a document node
//! (05 §3.6), and the runtime-only kinds this engine has: thing references,
//! `time`, `file`, request handles and live source capabilities. Later
//! stages add functions as further variants; code that must work on every value
//! matches them with a final `_` arm.

mod image;
pub use image::ImageRef;

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::hash_map::Entry;
use std::collections::{BTreeSet, HashMap};
use std::hash::{BuildHasherDefault, DefaultHasher, Hash, Hasher};
use std::rc::{Rc, Weak};

use crate::base::bytes::Count;
use crate::base::hash::WordMap;
use crate::syntax::node::Node;
use crate::syntax::normal::{for_each_child, node_buffers};
use crate::types::Type;
use crate::unicode::normalize::nfc_borrowed;

/// An sRGB color with four 8-bit channels, not premultiplied.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// The real immutable declaration environment of a reference carried over
/// a program replacement. Its identity and payload remain unchanged.
struct ReferenceTypes(Rc<crate::compile::Program>);

impl std::fmt::Debug for ReferenceTypes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ReferenceTypes")
    }
}

impl ReferenceTypes {
    fn bytes(&self, seen: &mut crate::base::hash::WordSet<usize>, count: Count) -> usize {
        if count == Count::Least && Rc::strong_count(&self.0) != 1 {
            return 0;
        }
        if !seen.insert(Rc::as_ptr(&self.0) as usize) {
            return 0;
        }
        2 * std::mem::size_of::<usize>()
            + std::mem::size_of::<crate::compile::Program>()
            + self.0.heap_bytes(seen, count)
    }
}

impl SourceRef {
    fn retain_types(&self, program: &Rc<crate::compile::Program>) {
        self.0.types.get_or_init(|| ReferenceTypes(program.clone()));
    }
    pub(crate) fn result_fits(&self, expected: &Type, types: &dyn crate::types::TypeEnv) -> bool {
        let actual = Type::Source(Box::new(self.result_type().clone()));
        let expected = Type::Source(Box::new(expected.clone()));
        match self.0.types.get() {
            Some(owner) => crate::types::assignable_across(&actual, &expected, &owner.0.types, types),
            None => crate::types::assignable(&actual, &expected, types),
        }
    }
}

impl HandleRef {
    pub(crate) fn retain_types(&self, program: &Rc<crate::compile::Program>) {
        self.0.types.get_or_init(|| ReferenceTypes(program.clone()));
    }
    pub(crate) fn result_fits(&self, expected: &Type, types: &dyn crate::types::TypeEnv) -> bool {
        match self.0.types.get() {
            Some(owner) => {
                crate::types::equivalent_across(self.result_type(), expected, &owner.0.types, types)
            }
            None => crate::types::equivalent(self.result_type(), expected, types),
        }
    }
    pub(crate) fn retained_heap_bytes(
        &self,
        seen: &mut crate::base::hash::WordSet<usize>,
        count: Count,
    ) -> usize {
        if count == Count::Least && Rc::strong_count(&self.0) != 1 {
            return 0;
        }
        if !seen.insert(Rc::as_ptr(&self.0) as usize) {
            return 0;
        }
        2 * std::mem::size_of::<usize>()
            + std::mem::size_of::<HandleData>()
            + self.0.result.heap_bytes(seen, count)
            + self.0.types.get().map_or(0, |types| types.bytes(seen, count))
    }
}

impl Value {
    pub(crate) fn retain_reference_types(&self, program: &Rc<crate::compile::Program>) {
        let mut pending = vec![self];
        while let Some(value) = pending.pop() {
            match value {
                Value::Source(source) => source.retain_types(program),
                Value::Handle(handle) => handle.retain_types(program),
                Value::List(values) => pending.extend(values.iter()),
                Value::Record(values) => pending.extend(values.iter().map(|(_, value)| value)),
                Value::Expr(node) => for_each_child(node, &mut |child| child.retain_reference_types(program)),
                _ => {}
            }
        }
    }
}

/// A reference to a runtime thing (05 §3.6 item 2). The running package
/// owns the arena these indices point into; a stale generation is a detached
/// thing (07 §8.5). Things compare by identity.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ThingRef {
    pub index: u32,
    pub generation: u32,
}

/// An opaque source capability (05 §3.5, §7.2). The owner is the actual
/// runtime's registry; NodeId carries the graph's real slot generation.
/// It never embeds a snapshot of the source fields or a transport id.
#[derive(Debug, Clone)]
pub struct SourceRef(Rc<SourceData>);
#[derive(Debug)]
struct SourceData {
    owner: Rc<()>,
    node: crate::reactive::NodeId,
    result: Type,
    types: OnceCell<ReferenceTypes>,
}
impl SourceRef {
    pub(crate) fn new(owner: Rc<()>, node: crate::reactive::NodeId, result: Type) -> Self {
        Self(Rc::new(SourceData { owner, node, result, types: OnceCell::new() }))
    }
    pub fn result_type(&self) -> &Type {
        &self.0.result
    }
    pub(crate) fn node(&self) -> crate::reactive::NodeId {
        self.0.node
    }
    pub(crate) fn belongs_to(&self, owner: &Rc<()>) -> bool {
        Rc::ptr_eq(&self.0.owner, owner)
    }
}
impl PartialEq for SourceRef {
    fn eq(&self, other: &Self) -> bool {
        self.0.node == other.0.node && Rc::ptr_eq(&self.0.owner, &other.0.owner)
    }
}

/// An opaque request identity with a live state owned by its runtime.
#[derive(Debug)]
pub struct HandleRef(Rc<HandleData>);

#[derive(Debug)]
struct HandleData {
    id: u64,
    result: Type,
    released: Rc<RefCell<BTreeSet<u64>>>,
    types: OnceCell<ReferenceTypes>,
}

impl HandleRef {
    #[cfg(test)]
    pub(crate) fn oracle_belongs_to(&self, released: &Rc<RefCell<BTreeSet<u64>>>) -> bool {
        Rc::ptr_eq(&self.0.released, released)
    }
    pub(crate) fn new(id: u64, result: Type, released: Rc<RefCell<BTreeSet<u64>>>) -> Self {
        Self(Rc::new(HandleData { id, result, released, types: OnceCell::new() }))
    }

    pub fn id(&self) -> u64 {
        self.0.id
    }
    pub fn result_type(&self) -> &Type {
        &self.0.result
    }
    pub(crate) fn unreferenced(&self) -> bool {
        Rc::strong_count(&self.0) == 1
    }
}

impl Clone for HandleRef {
    fn clone(&self) -> Self {
        Self(self.0.clone())
    }
}

impl Drop for HandleRef {
    fn drop(&mut self) {
        if Rc::strong_count(&self.0) == 2 {
            self.0.released.borrow_mut().insert(self.0.id);
        }
    }
}

impl PartialEq for HandleRef {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

#[derive(Debug, Clone)]
pub(crate) struct WeakFileRef(Weak<FileData>);

impl WeakFileRef {
    #[cfg(test)]
    pub(crate) fn oracle_same(&self, other: &Self) -> bool {
        std::rc::Weak::ptr_eq(&self.0, &other.0)
    }
    #[cfg(test)]
    pub(crate) fn oracle_points_to(&self, other: &FileRef) -> bool {
        self.0.as_ptr() == Rc::as_ptr(&other.0)
    }
    #[cfg(test)]
    pub(crate) fn oracle_live(&self) -> bool {
        self.0.strong_count() != 0
    }
    pub fn upgrade(&self) -> Option<FileRef> {
        self.0.upgrade().map(FileRef)
    }
}

/// A file reference (05 §3.6; 09 §5.6). Bytes are optional for a shell
/// file whose actual content remains with the host. Identity never comes
/// from copied bytes, a name or a fabricated host reference.
#[derive(Clone)]
pub struct FileRef(Rc<FileData>);

#[derive(Debug)]
struct FileData {
    name: Rc<str>,
    mime_type: Rc<str>,
    size: u64,
    bytes: Option<Vec<u8>>,
    released: Option<(u64, Rc<RefCell<BTreeSet<u64>>>)>,
}

impl Drop for FileData {
    fn drop(&mut self) {
        if let Some((id, released)) = &self.released {
            released.borrow_mut().insert(*id);
        }
    }
}

impl FileRef {
    /// A core-owned file has real bytes and no host reference.
    pub fn new(name: &str, mime_type: &str, bytes: Vec<u8>) -> FileRef {
        FileRef(Rc::new(FileData {
            name: Rc::from(nfc_borrowed(name).as_ref()),
            mime_type: Rc::from(nfc_borrowed(mime_type).as_ref()),
            size: bytes.len() as u64,
            bytes: Some(bytes),
            released: None,
        }))
    }

    /// A shell file whose actual bytes are present (the existing entry).
    pub(crate) fn from_shell(
        name: &str,
        mime_type: &str,
        bytes: Vec<u8>,
        id: u64,
        released: Rc<RefCell<BTreeSet<u64>>>,
    ) -> FileRef {
        Self::from_shell_metadata(name, mime_type, bytes.len() as u64, Some(bytes), id, released)
    }

    pub(crate) fn from_shell_metadata(
        name: &str,
        mime_type: &str,
        size: u64,
        bytes: Option<Vec<u8>>,
        id: u64,
        released: Rc<RefCell<BTreeSet<u64>>>,
    ) -> FileRef {
        FileRef(Rc::new(FileData {
            name: Rc::from(nfc_borrowed(name).as_ref()),
            mime_type: Rc::from(nfc_borrowed(mime_type).as_ref()),
            size,
            bytes,
            released: Some((id, released)),
        }))
    }

    pub fn name(&self) -> &str {
        &self.0.name
    }
    pub fn mime_type(&self) -> &str {
        &self.0.mime_type
    }
    pub fn size(&self) -> u64 {
        self.0.size
    }
    /// Actual available content. `None` never means an empty file.
    pub fn bytes(&self) -> Option<&[u8]> {
        self.0.bytes.as_deref()
    }
    /// The real opaque reference supplied by the shell, if there is one.
    pub(crate) fn shell_reference(&self) -> Option<u64> {
        self.0.released.as_ref().map(|(id, _)| *id)
    }
    pub(crate) fn downgrade(&self) -> WeakFileRef {
        WeakFileRef(Rc::downgrade(&self.0))
    }
    pub fn ptr_eq(a: &FileRef, b: &FileRef) -> bool {
        Rc::ptr_eq(&a.0, &b.0)
    }
}

impl PartialEq for FileRef {
    fn eq(&self, other: &Self) -> bool {
        FileRef::ptr_eq(self, other)
    }
}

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
    /// `INDEXED`, so a map of n entries builds in time linear in n (05 §14.8).
    index: Option<WordMap<Rc<str>, usize>>,
    /// How deep the record nests, once known; see `Value::nesting`.
    depth: Cell<Option<usize>>,
    /// Cached runtime-reference and unresolved-asset facts.
    references: Cell<Option<References>>,
}

/// Up to this many entries a scan is cheaper than an index.
const INDEXED: usize = 16;

impl Record {
    /// About how many heap bytes a record held in place holds: its entry
    /// table and index, and its keys and values as `Value::heap_bytes`
    /// counts them.
    pub(crate) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        self.entries.capacity() * std::mem::size_of::<(Rc<str>, Value)>()
            + self.index.as_ref().map_or(0, |index| {
                Count::Most.table(index.capacity(), std::mem::size_of::<(Rc<str>, usize)>())
            })
            + self
                .entries
                .iter()
                .map(|(key, value)| Value::text_bytes(key, seen) + value.heap_bytes(seen))
                .sum::<usize>()
    }
}

impl Record {
    pub fn new() -> Self {
        Self::with_capacity(0)
    }

    pub fn with_capacity(capacity: usize) -> Self {
        Record {
            entries: Vec::with_capacity(capacity),
            index: None,
            depth: Cell::new(Some(1)),
            references: Cell::new(None),
        }
    }

    fn position(&self, key: &str) -> Option<usize> {
        #[cfg(test)]
        RECORD_LOOKUPS.with(|lookups| lookups.set(lookups.get() + 1));
        match &self.index {
            Some(index) => index.get(key).copied(),
            None => self.entries.iter().position(|(k, _)| &**k == key),
        }
    }

    /// Inserts or replaces; a replaced key keeps its first position.
    pub fn insert(&mut self, key: Rc<str>, value: Value) {
        self.references.set(None);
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
        #[cfg(test)]
        if !self.entries.is_empty() && self.entries.len() == self.entries.capacity() {
            RECORD_GROWTHS.with(|growths| growths.set(growths.get() + 1));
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
        let iter = iter.into_iter();
        let mut record = Record::with_capacity(iter.size_hint().0);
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
        if self.len() != other.len() {
            return false;
        }
        // Records built alike keep their keys in the same order: those
        // compare in place, and the rest by lookup.
        let mut aligned = 0;
        for ((key, value), (other_key, other_value)) in self.entries.iter().zip(&other.entries) {
            if !Rc::ptr_eq(key, other_key) && key != other_key {
                break;
            }
            if value != other_value {
                return false;
            }
            aligned += 1;
        }
        self.entries.iter().skip(aligned).all(|(k, v)| other.get(k) == Some(v))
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
    references: Cell<Option<References>>,
}

#[cfg(test)]
thread_local! {
    static REFERENCE_SCANS: Cell<usize> = const { Cell::new(0) };
    pub(crate) static RECORD_GROWTHS: Cell<usize> = const { Cell::new(0) };
    pub(crate) static RECORD_LOOKUPS: Cell<usize> = const { Cell::new(0) };
}

/// An unresolved asset is also runtime-dependent until its lexical owner
/// binds it. Three states retain both facts in the old one-byte cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
enum References {
    None,
    Runtime,
    PendingAsset,
}
impl References {
    fn join(self, other: Self) -> Self {
        match (self, other) {
            (Self::PendingAsset, _) | (_, Self::PendingAsset) => Self::PendingAsset,
            (Self::Runtime, _) | (_, Self::Runtime) => Self::Runtime,
            _ => Self::None,
        }
    }
}
const _: () = assert!(std::mem::size_of::<Option<References>>() == std::mem::size_of::<Option<bool>>());

fn joined_references<'a>(values: impl IntoIterator<Item = &'a Value>) -> References {
    let mut found = References::None;
    for value in values {
        found = found.join(value.reference_facts());
        if found == References::PendingAsset {
            break;
        }
    }
    found
}

fn cached_references(cache: &Cell<Option<References>>, find: impl FnOnce() -> References) -> References {
    if let Some(found) = cache.get() {
        return found;
    }
    #[cfg(test)]
    REFERENCE_SCANS.with(|scans| scans.set(scans.get() + 1));
    let found = find();
    cache.set(Some(found));
    found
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

/// Runtime asset kind; symbols remain a different value kind (05 §5.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AssetKind {
    Image,
    Vector,
    Font,
}
impl AssetKind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Vector => "vector",
            Self::Font => "font",
        }
    }
    pub fn ty(self) -> Type {
        match self {
            Self::Image => Type::Image,
            Self::Vector => Type::Vector,
            Self::Font => Type::Font,
        }
    }
}

/// A persistence reference: legacy source spelling when it identifies the
/// owner, otherwise the already-loaded exact package pin and stem.
#[derive(Debug, Clone)]
pub(crate) enum AssetReference {
    Name(String),
    Exact { package: String, stem: String },
}

/// Immutable package+stem provenance. A decoded persistence reference is
/// explicitly unbound until its actual receiving lexical package resolves it.
#[derive(Debug, Clone)]
pub struct AssetRef(Rc<AssetData>);
#[derive(Debug)]
struct AssetData {
    kind: AssetKind,
    bound: bool,
    package: Option<Rc<str>>,
    stem: Rc<str>,
    reference: Rc<str>,
}
impl AssetRef {
    pub(crate) fn bound(kind: AssetKind, package: Rc<str>, stem: &str, reference: &str) -> Self {
        Self(Rc::new(AssetData {
            kind,
            bound: true,
            package: Some(package),
            stem: Rc::from(stem),
            reference: Rc::from(reference),
        }))
    }
    pub(crate) fn pending(kind: AssetKind, reference: &str) -> Self {
        let stem = reference.split_once("::").map_or(reference, |(_, stem)| stem);
        Self(Rc::new(AssetData {
            kind,
            bound: false,
            package: None,
            stem: Rc::from(stem),
            reference: Rc::from(reference),
        }))
    }
    pub(crate) fn pending_exact(kind: AssetKind, package: &str, stem: &str) -> Self {
        Self(Rc::new(AssetData {
            kind,
            bound: false,
            package: Some(Rc::from(package)),
            stem: Rc::from(stem),
            reference: Rc::from(""),
        }))
    }
    pub fn is_bound(&self) -> bool {
        self.0.bound
    }
    pub fn kind(&self) -> AssetKind {
        self.0.kind
    }
    pub fn package(&self) -> Option<&str> {
        self.0.package.as_deref()
    }
    pub fn stem(&self) -> &str {
        &self.0.stem
    }
    pub fn reference(&self) -> &str {
        &self.0.reference
    }
    pub(crate) fn bytes(&self, seen: &mut crate::base::hash::WordSet<usize>, count: Count) -> usize {
        let Some(head) = count.shared(
            Rc::as_ptr(&self.0) as usize,
            Rc::strong_count(&self.0),
            2 * std::mem::size_of::<usize>() + std::mem::size_of::<AssetData>(),
            seen,
        ) else {
            return 0;
        };
        head + self.0.package.as_ref().map_or(0, |p| count.text(p, seen))
            + count.text(&self.0.stem, seen)
            + count.text(&self.0.reference, seen)
    }
}
impl PartialEq for AssetRef {
    fn eq(&self, other: &Self) -> bool {
        self.kind() == other.kind()
            && self.is_bound() == other.is_bound()
            && match (self.package(), other.package()) {
                (Some(a), Some(b)) => a == b && self.stem() == other.stem(),
                (None, None) => self.reference() == other.reference(),
                _ => false,
            }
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
    /// A real asset reference, never a package-carrying symbol.
    Asset(AssetRef),
    /// Two or more dot-joined segments.
    Path(Rc<str>),
    List(List),
    Record(Rc<Record>),
    /// A document node (08 §2.3–§2.6).
    Expr(Expr),
    /// A runtime thing. Never a document value: it has no literal form.
    Thing(ThingRef),
    /// `time`: whole milliseconds since 1970-01-01T00:00:00Z, within
    /// ±8.64e15 (05 §2.1). Never a document value.
    Time(f64),
    /// A `file`, compared by identity (05 §3.6 item 1). Never a document
    /// value: it has no literal form.
    File(FileRef),
    /// An immutable validated PNG/JPEG value, compared by original content.
    Image(ImageRef),
    /// A live request, compared by identity (05 §3.5).
    Handle(HandleRef),
    /// A live source; identity is independent of its changing payload.
    Source(SourceRef),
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
        Value::Text(Rc::from(nfc_borrowed(text).as_ref()))
    }

    pub fn symbol(name: &str) -> Value {
        Value::Symbol(Rc::from(name))
    }

    pub fn path(path: &str) -> Value {
        Value::Path(Rc::from(path))
    }

    pub fn list(items: Vec<Value>) -> Value {
        let depth = items.iter().map(Value::nesting).max().unwrap_or(0).saturating_add(1);
        Value::List(List(Rc::new(Nested { value: items, depth, references: Cell::new(None) })))
    }

    pub fn record(record: Record) -> Value {
        Value::Record(Rc::new(record))
    }

    pub fn expr(node: Node) -> Value {
        let mut deepest = 0;
        for_each_child(&node, &mut |child| {
            deepest = deepest.max(child.nesting());
        });
        Value::Expr(Expr(Rc::new(Nested {
            value: node,
            depth: deepest.saturating_add(1),
            references: Cell::new(None),
        })))
    }

    /// Whether retaining this value can retain a runtime reference. Each
    /// immutable aggregate shares the observation with pending-asset casts.
    pub(crate) fn has_runtime_references(&self) -> bool {
        self.reference_facts() != References::None
    }

    /// Only an unresolved asset needs lexical binding during an `any`
    /// conversion. Files, things, sources and handles retain their custody
    /// without repeatedly visiting all of an otherwise unchanged aggregate.
    pub(crate) fn has_pending_assets(&self) -> bool {
        self.reference_facts() == References::PendingAsset
    }

    fn reference_facts(&self) -> References {
        match self {
            Value::Thing(_) | Value::File(_) | Value::Image(_) | Value::Handle(_) | Value::Source(_) => {
                References::Runtime
            }
            Value::Asset(asset) if !asset.is_bound() => References::PendingAsset,
            Value::Record(record) => cached_references(&record.references, || {
                joined_references(record.iter().map(|(_, value)| value))
            }),
            Value::List(list) => cached_references(&list.0.references, || joined_references(list.iter())),
            Value::Expr(expr) => cached_references(&expr.0.references, || {
                let mut found = References::None;
                for_each_child(expr, &mut |child| {
                    if found != References::PendingAsset {
                        found = found.join(child.reference_facts());
                    }
                });
                found
            }),
            _ => References::None,
        }
    }

    /// The nesting depth when already known, without walking the value.
    /// Replacing a record entry clears its cached depth.
    pub(crate) fn cached_nesting(&self) -> Option<usize> {
        match self {
            Value::List(list) => Some(list.0.depth),
            Value::Record(record) => record.depth.get(),
            Value::Expr(expr) => Some(expr.0.depth),
            _ => Some(0),
        }
    }

    /// The bytes of the value's own allocation, its lists' and records'
    /// buffers included; a record's index as `count` bounds a hash table.
    pub(crate) fn own_bytes(&self, count: Count) -> usize {
        const RC: usize = 2 * std::mem::size_of::<usize>();
        match self {
            Value::List(list) => {
                RC + std::mem::size_of::<Nested<Vec<Value>>>()
                    + list.0.value.capacity() * std::mem::size_of::<Value>()
            }
            Value::Record(record) => {
                RC + std::mem::size_of::<Record>()
                    + record.entries.capacity() * std::mem::size_of::<(Rc<str>, Value)>()
                    + record.index.as_ref().map_or(0, |index| {
                        count.table(index.capacity(), std::mem::size_of::<(Rc<str>, usize)>())
                    })
            }
            _ => 0,
        }
    }

    /// About how many heap bytes a shared text holds, if `seen` has not
    /// counted it yet.
    pub(crate) fn text_bytes(text: &Rc<str>, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        if seen.insert(text.as_ptr() as usize) { crate::base::bytes::text(text.len()) } else { 0 }
    }

    /// Adds to `out` the request ids of the handles the value holds. Each
    /// shared part is walked once across the calls that share `seen`, and
    /// only a part that can hold a runtime reference is walked at all.
    pub(crate) fn handle_ids(&self, seen: &mut crate::base::hash::WordSet<usize>, out: &mut Vec<u64>) {
        let mut stack = vec![self];
        while let Some(value) = stack.pop() {
            if !value.has_runtime_references() {
                continue;
            }
            match value {
                Value::Handle(handle) => out.push(handle.id()),
                Value::List(list) => {
                    if seen.insert(Rc::as_ptr(&list.0) as *const u8 as usize) {
                        stack.extend(list.0.value.iter());
                    }
                }
                Value::Record(record) => {
                    if seen.insert(Rc::as_ptr(record) as *const u8 as usize) {
                        stack.extend(record.entries.iter().map(|(_, value)| value));
                    }
                }
                Value::Expr(expr) => {
                    if seen.insert(Rc::as_ptr(&expr.0) as *const u8 as usize) {
                        for_each_child(expr, &mut |child| child.handle_ids(seen, out));
                    }
                }
                _ => {}
            }
        }
    }

    /// About how many heap bytes the value holds, each shared part counted
    /// once across the calls that share `seen`: what keeping it costs.
    pub(crate) fn heap_bytes(&self, seen: &mut crate::base::hash::WordSet<usize>) -> usize {
        self.bytes(seen, Count::Most)
    }

    /// The heap bytes the value holds, each shared part once across the
    /// calls that share `seen`, its hash tables bounded as `count` says.
    pub(crate) fn bytes(&self, seen: &mut crate::base::hash::WordSet<usize>, count: Count) -> usize {
        if count == Count::Least {
            // As least, only what nothing else holds.
            return self.sole_bytes();
        }
        const RC: usize = 2 * std::mem::size_of::<usize>();
        let mut total = 0;
        let mut stack = vec![self];
        let text = Value::text_bytes;
        while let Some(value) = stack.pop() {
            match value {
                Value::Text(t) | Value::Symbol(t) | Value::Path(t) => total += text(t, seen),
                Value::List(list) => {
                    if seen.insert(Rc::as_ptr(&list.0) as *const u8 as usize) {
                        total += value.own_bytes(count);
                        stack.extend(list.0.value.iter());
                    }
                }
                Value::Record(record) => {
                    if seen.insert(Rc::as_ptr(record) as *const u8 as usize) {
                        total += value.own_bytes(count);
                        for (key, value) in record.entries.iter() {
                            total += text(key, seen);
                            stack.push(value);
                        }
                    }
                }
                Value::Expr(expr) => {
                    if seen.insert(Rc::as_ptr(&expr.0) as *const u8 as usize) {
                        // A child sits in the node or in one of its buffers,
                        // which `node_buffers` counts.
                        total += RC
                            + std::mem::size_of::<Nested<Node>>()
                            + node_buffers(expr, &mut |name| Value::text_bytes(name, seen));
                        for_each_child(expr, &mut |child| total += child.bytes(seen, count));
                    }
                }
                Value::Source(source) => {
                    if seen.insert(Rc::as_ptr(&source.0) as usize) {
                        total += RC
                            + std::mem::size_of::<SourceData>()
                            + source.0.result.heap_bytes(seen, count)
                            + source.0.types.get().map_or(0, |types| types.bytes(seen, count));
                        if seen.insert(Rc::as_ptr(&source.0.owner) as usize) {
                            total += RC;
                        }
                    }
                }
                Value::Asset(asset) => {
                    if seen.insert(Rc::as_ptr(&asset.0) as usize) {
                        total += RC + std::mem::size_of::<AssetData>();
                        total += asset.0.package.as_ref().map_or(0, |p| text(p, seen));
                        total += text(&asset.0.stem, seen) + text(&asset.0.reference, seen);
                    }
                }
                Value::Image(image) => {
                    total += image.heap_bytes(count, seen);
                }
                Value::File(file) => {
                    if seen.insert(Rc::as_ptr(&file.0) as *const u8 as usize) {
                        total += RC
                            + std::mem::size_of::<FileData>()
                            + file.0.bytes.as_ref().map_or(0, Vec::capacity);
                        total += text(&file.0.name, seen) + text(&file.0.mime_type, seen);
                    }
                }
                _ => {}
            }
        }
        total
    }

    /// About how many heap bytes only this value holds, as `heap_bytes`
    /// counts them: its own allocation when nothing else holds it, and
    /// below it every allocation that only such allocations hold. That is
    /// what letting it go frees; what anything else also holds is left out.
    pub(crate) fn sole_bytes(&self) -> usize {
        const RC: usize = 2 * std::mem::size_of::<usize>();
        let text = |t: &Rc<str>| if Rc::strong_count(t) == 1 { crate::base::bytes::text(t.len()) } else { 0 };
        let mut total = 0;
        let mut stack = vec![self];
        while let Some(value) = stack.pop() {
            match value {
                Value::Text(t) | Value::Symbol(t) | Value::Path(t) => total += text(t),
                Value::List(list) if Rc::strong_count(&list.0) == 1 => {
                    total += value.own_bytes(Count::Least);
                    stack.extend(list.0.value.iter());
                }
                Value::Record(record) if Rc::strong_count(record) == 1 => {
                    total += value.own_bytes(Count::Least);
                    for (key, value) in record.entries.iter() {
                        total += text(key);
                        stack.push(value);
                    }
                }
                Value::Expr(expr) if Rc::strong_count(&expr.0) == 1 => {
                    total +=
                        RC + std::mem::size_of::<Nested<Node>>() + node_buffers(expr, &mut |name| text(name));
                    for_each_child(expr, &mut |child| total += child.sole_bytes());
                }
                Value::Source(source) if Rc::strong_count(&source.0) == 1 => {
                    let mut seen = crate::base::hash::WordSet::default();
                    total += RC
                        + std::mem::size_of::<SourceData>()
                        + source.0.result.heap_bytes(&mut seen, Count::Least)
                        + source.0.types.get().map_or(0, |types| types.bytes(&mut seen, Count::Least));
                    if Rc::strong_count(&source.0.owner) == 1 {
                        total += RC;
                    }
                }
                Value::Asset(asset) if Rc::strong_count(&asset.0) == 1 => {
                    total += RC + std::mem::size_of::<AssetData>();
                    total += asset.0.package.as_ref().map_or(0, text);
                    total += text(&asset.0.stem) + text(&asset.0.reference);
                }
                Value::Image(image) => {
                    total += image.sole_bytes();
                }
                Value::File(file) if Rc::strong_count(&file.0) == 1 => {
                    total +=
                        RC + std::mem::size_of::<FileData>() + file.0.bytes.as_ref().map_or(0, Vec::capacity);
                    total += text(&file.0.name) + text(&file.0.mime_type);
                }
                _ => {}
            }
        }
        total
    }

    /// The address of the value's own allocation; `None` for a value that
    /// has none.
    pub(crate) fn allocation(&self) -> Option<usize> {
        match self {
            Value::Text(t) | Value::Symbol(t) | Value::Path(t) => Some(t.as_ptr() as usize),
            Value::List(list) => Some(Rc::as_ptr(&list.0) as *const u8 as usize),
            Value::Record(record) => Some(Rc::as_ptr(record) as *const u8 as usize),
            Value::Expr(expr) => Some(Rc::as_ptr(&expr.0) as *const u8 as usize),
            Value::Asset(asset) => Some(Rc::as_ptr(&asset.0) as usize),
            Value::File(file) => Some(Rc::as_ptr(&file.0) as *const u8 as usize),
            Value::Image(image) => Some(image.allocation()),
            Value::Source(source) => Some(Rc::as_ptr(&source.0) as usize),
            _ => None,
        }
    }

    /// How many holders its own allocation has; 1 for a value without one.
    pub(crate) fn holders(&self) -> usize {
        match self {
            Value::Text(t) | Value::Symbol(t) | Value::Path(t) => Rc::strong_count(t),
            Value::List(list) => Rc::strong_count(&list.0),
            Value::Record(record) => Rc::strong_count(record),
            Value::Expr(expr) => Rc::strong_count(&expr.0),
            Value::Asset(asset) => Rc::strong_count(&asset.0),
            Value::File(file) => Rc::strong_count(&file.0),
            Value::Image(image) => image.holders(),
            Value::Source(source) => Rc::strong_count(&source.0),
            _ => 1,
        }
    }

    /// Whether nothing but this value holds its own allocation.
    pub(crate) fn held_once(&self) -> bool {
        match self {
            Value::Text(t) | Value::Symbol(t) | Value::Path(t) => Rc::strong_count(t) == 1,
            Value::List(list) => Rc::strong_count(&list.0) == 1,
            Value::Record(record) => Rc::strong_count(record) == 1,
            Value::Expr(expr) => Rc::strong_count(&expr.0) == 1,
            Value::Asset(asset) => Rc::strong_count(&asset.0) == 1,
            Value::File(file) => Rc::strong_count(&file.0) == 1,
            Value::Image(image) => image.holders() == 1,
            Value::Source(source) => Rc::strong_count(&source.0) == 1,
            _ => true,
        }
    }

    /// Equal (05 §7.2) and in the same order everywhere: language equality
    /// ignores map order, but text, diagnostics and returned authored values
    /// keep it. Only such a value can stand in for another.
    pub fn same(&self, other: &Value) -> bool {
        self == other && same_order(self, other)
    }

    /// How deep the value nests (07 §16 VALUE_NESTING): 0 for a scalar, 1 for
    /// a flat list, record or `expr` node. Lists and nodes keep their depth;
    /// a record counts it once until an entry is replaced.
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
            Value::Asset(asset) => {
                state.write_u8(19);
                asset.kind().hash(state);
                asset.is_bound().hash(state);
                match asset.package() {
                    Some(package) => {
                        state.write_u8(1);
                        package.hash(state);
                        asset.stem().hash(state);
                    }
                    None => {
                        state.write_u8(0);
                        asset.reference().hash(state);
                    }
                }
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
            Value::Image(image) => {
                state.write_u8(18);
                image.content_key().hash(state);
            }
            Value::Handle(_) => state.write_u8(16),
            Value::Source(source) => {
                state.write_u8(17);
                source.node().hash(state);
            }
        }
    }
}

/// `0` and `-0` are equal, so they hash the same.
fn hash_number<H: Hasher>(x: f64, state: &mut H) {
    state.write_u64(if x == 0.0 { 0 } else { x.to_bits() });
}

/// A value as a map key, hashed and compared by deep equality (05 §7.2).
/// Values never hold a NaN, so every key equals itself. Cached aggregate
/// depth/reference flags and runtime reference release queues are mutable,
/// but neither `==` nor the hash reads them. Shared payloads and retained
/// runtime reference identities remain immutable.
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

/// For two equal values: whether they keep their entries in the same
/// order. Structural equality already matched every expression's non-value
/// fields; only the ordering equality does not preserve is visited.
pub(crate) fn same_order(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Record(a), Value::Record(b)) => {
            Rc::ptr_eq(a, b)
                || (a.len() == b.len()
                    && a.iter().zip(b.iter()).all(|((ak, av), (bk, bv))| ak == bk && same_order(av, bv)))
        }
        (Value::List(a), Value::List(b)) => {
            List::ptr_eq(a, b)
                || (a.len() == b.len() && a.iter().zip(b.iter()).all(|(a, b)| same_order(a, b)))
        }
        (Value::Expr(a), Value::Expr(b)) => {
            if Expr::ptr_eq(a, b) {
                return true;
            }
            let mut children = Vec::new();
            for_each_child(a, &mut |child| children.push(child.clone()));
            let mut at = 0;
            let mut same = true;
            for_each_child(b, &mut |child| {
                same &= children.get(at).is_some_and(|a| same_order(a, child));
                at += 1;
            });
            same && at == children.len()
        }
        (Value::File(a), Value::File(b)) => {
            a == b
                && a.name() == b.name()
                && a.mime_type() == b.mime_type()
                && a.size() == b.size()
                && a.bytes() == b.bytes()
        }
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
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
            (Value::Asset(a), Value::Asset(b)) => a == b,
            (Value::Path(a), Value::Path(b)) => a == b,
            (Value::List(a), Value::List(b)) => a == b,
            (Value::Record(a), Value::Record(b)) => Rc::ptr_eq(a, b) || a == b,
            (Value::Expr(a), Value::Expr(b)) => a == b,
            (Value::Thing(a), Value::Thing(b)) => a == b,
            (Value::Time(a), Value::Time(b)) => a == b,
            (Value::File(a), Value::File(b)) => a == b,
            (Value::Image(a), Value::Image(b)) => a == b,
            (Value::Handle(a), Value::Handle(b)) => a == b,
            (Value::Source(a), Value::Source(b)) => a == b,
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// An expression node counts its own allocation once, the values it
    /// holds in place inside it, its lists at their capacity and its names:
    /// what letting it go frees, and no more.
    #[test]
    fn an_expression_weighs_what_it_holds() {
        const RC: usize = 2 * std::mem::size_of::<usize>();
        let node = RC + std::mem::size_of::<Nested<Node>>();
        let sum = crate::syntax::parse_expr("1 + 2").unwrap();
        assert_eq!(sum.sole_bytes(), node, "operands held in place were counted again");
        assert_eq!(sum.heap_bytes(&mut crate::base::hash::WordSet::default()), node);
        let call = crate::syntax::parse_expr("max(1, 2)").unwrap();
        let Value::Expr(expr) = &call else { panic!("{call:?}") };
        let Node::Call { function, args } = &**expr else { panic!("{call:?}") };
        let name = crate::base::bytes::text(function.len());
        let expected = node + args.capacity() * std::mem::size_of::<Value>() + name;
        assert_eq!(call.heap_bytes(&mut crate::base::hash::WordSet::default()), expected);
        assert_eq!(call.sole_bytes(), expected);
        let shared = function.clone();
        assert_eq!(call.sole_bytes(), expected - name, "a name held elsewhere was counted");
        drop(shared);
        let again = call.clone();
        assert_eq!(call.sole_bytes(), 0, "a node held twice is held alone by neither");
        drop(again);
        // An operand's own allocation counts once, beside the list it is in.
        let call = crate::syntax::parse_expr("max(\"abcd\", 2)").unwrap();
        let Value::Expr(expr) = &call else { panic!("{call:?}") };
        let Node::Call { args, .. } = &**expr else { panic!("{call:?}") };
        let expected =
            node + args.capacity() * std::mem::size_of::<Value>() + name + crate::base::bytes::text(4);
        assert_eq!(call.heap_bytes(&mut crate::base::hash::WordSet::default()), expected);
        assert_eq!(call.sole_bytes(), expected);
    }

    /// What only a value holds: a text another holder shares is left out.
    #[test]
    fn sole_bytes_leave_out_what_others_hold() {
        let text = Value::text("held");
        let list = Value::list(vec![text.clone()]);
        let own = list.own_bytes(Count::Most);
        assert_eq!(list.sole_bytes(), own, "the text the test also holds was counted");
        drop(text);
        assert_eq!(list.sole_bytes(), own + crate::base::bytes::text(4));
        let again = list.clone();
        assert_eq!(list.sole_bytes(), 0, "a list held twice is held alone by neither");
        drop(again);
    }

    #[test]
    fn records_built_alike_compare_without_lookups() {
        let record = |pairs: &[(&str, f64)]| {
            let mut r = Record::new();
            for (k, v) in pairs {
                r.insert(Rc::from(*k), Value::Number(*v));
            }
            r
        };
        // The map meaning: same keys, each with an equal value.
        let as_map =
            |r: &Record| r.iter().map(|(k, v)| (k.to_string(), v.clone())).collect::<BTreeMap<_, _>>();
        let keys: Vec<String> = (0..40).map(|i| format!("k{i}")).collect();
        let pairs = |order: &[usize], bump: Option<usize>| -> Vec<(&str, f64)> {
            order.iter().map(|&i| (keys[i].as_str(), if Some(i) == bump { 99.0 } else { i as f64 })).collect()
        };
        let forward: Vec<usize> = (0..40).collect();
        let mut reversed = forward.clone();
        reversed.reverse();
        let mut swapped = forward.clone();
        swapped.swap(3, 30);
        let cases = [
            (pairs(&forward, None), pairs(&forward, None)),
            (pairs(&forward, None), pairs(&reversed, None)),
            (pairs(&forward, None), pairs(&swapped, None)),
            (pairs(&forward, None), pairs(&forward, Some(39))),
            (pairs(&forward, None), pairs(&swapped, Some(3))),
            (pairs(&forward, None), pairs(&forward[..39], None)),
            (pairs(&forward[..5], None), pairs(&[0, 1, 2, 3, 9], None)),
            (pairs(&forward[..3], None), pairs(&[0, 2, 1], None)),
        ];
        for (a, b) in &cases {
            let (a, b) = (record(a), record(b));
            assert_eq!(a == b, as_map(&a) == as_map(&b));
            assert_eq!(b == a, as_map(&a) == as_map(&b));
        }
        let (a, b) = (record(&pairs(&forward, None)), record(&pairs(&forward, None)));
        RECORD_LOOKUPS.with(|lookups| lookups.set(0));
        assert!(a == b);
        assert_eq!(RECORD_LOOKUPS.with(|lookups| lookups.get()), 0, "keys in the same order were looked up");
    }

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
    fn nfc_text_avoids_temporary_copies() {
        use crate::unicode::normalize::{NFC_FAST_COPY_BYTES, is_nfc, nfc};

        fn check(input: &str, expected: &str) -> usize {
            NFC_FAST_COPY_BYTES.with(|bytes| bytes.set(0));
            let Value::Text(text) = Value::text(input) else { panic!("text value") };
            let copied = NFC_FAST_COPY_BYTES.with(|bytes| bytes.replace(0));
            assert_eq!(text.as_bytes(), expected.as_bytes(), "{input:?}");
            let owned: String = nfc(input);
            assert_eq!(owned.as_bytes(), expected.as_bytes(), "owned {input:?}");
            assert!(is_nfc(&text), "NFC {input:?}");
            copied
        }

        let mut copied = 0;
        for (input, expected) in [
            ("", ""),
            ("a\0b\r\nc", "a\0b\r\nc"),
            ("caf\u{E9}", "caf\u{E9}"),
            ("e\u{301}", "\u{E9}"),
            ("\u{212B}", "\u{C5}"),
            ("s\u{307}\u{323}", "\u{1E69}"),
            ("\u{AC01}", "\u{AC01}"),
            ("\u{1100}\u{1161}\u{11A8}", "\u{AC01}"),
            ("\u{958}", "\u{915}\u{93C}"),
            ("\u{915}\u{93C}", "\u{915}\u{93C}"),
            ("\u{300}a", "\u{300}a"),
            ("\u{1F469}\u{200D}\u{1F4BB}", "\u{1F469}\u{200D}\u{1F4BB}"),
            ("\u{10FFFF}", "\u{10FFFF}"),
        ] {
            copied += check(input, expected);
        }
        for cp in 0..0x300 {
            let input = format!("left{}right", char::from_u32(cp).unwrap());
            copied += check(&input, &input);
        }
        for entry in crate::schema::entries() {
            for input in [entry.path, entry.default, entry.options, entry.since, entry.meaning] {
                copied += check(input, &nfc(input));
            }
            for input in [entry.ty, entry.shorthand, entry.range, entry.key, entry.payload, entry.syntax]
                .into_iter()
                .flatten()
            {
                copied += check(input, &nfc(input));
            }
        }
        let value = {
            let input = String::from("borrowed input owns its stored text");
            NFC_FAST_COPY_BYTES.with(|bytes| bytes.set(0));
            let value = Value::text(&input);
            copied += NFC_FAST_COPY_BYTES.with(|bytes| bytes.replace(0));
            value
        };
        let Value::Text(text) = value else { panic!("owned text") };
        assert_eq!(text.as_bytes(), b"borrowed input owns its stored text");
        assert_eq!(copied, 0, "temporary NFC String copies in Value::text");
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
        assert!(!Value::record(Record::default()).has_runtime_references());
        let released = Rc::new(RefCell::new(BTreeSet::new()));
        let file = Value::File(FileRef::from_shell("x", "", vec![], 7, released.clone()));
        let handle = Value::Handle(HandleRef::new(8, Type::Any, released.clone()));
        let thing = Value::Thing(ThingRef { index: 0, generation: 0 });
        for reference in [file, handle, thing] {
            record.insert(Rc::from("a"), reference.clone());
            assert!(Value::record(record.clone()).has_runtime_references());
            assert!(Value::list(vec![Value::record(record.clone())]).has_runtime_references());
            let collected: Record = record.iter().map(|(k, v)| (k.clone(), v.clone())).collect();
            assert!(Value::record(collected).has_runtime_references());
            for position in 0..3 {
                let mut parts = [Value::None, Value::None, Value::None];
                parts[position] = reference.clone();
                let [test, then, otherwise] = parts;
                assert!(Value::expr(Node::Cond { test, then, otherwise }).has_runtime_references());
            }
            assert!(
                Value::expr(Node::Index { target: Value::None, index: reference }).has_runtime_references()
            );
            record.insert(Rc::from("a"), Value::Number(3.0));
            assert!(!Value::record(record.clone()).has_runtime_references());
        }
        assert_eq!(*released.borrow(), BTreeSet::from([7, 8]));
        assert!(!Value::expr(Node::List { items: vec![Value::None] }).has_runtime_references());
        REFERENCE_SCANS.with(|scans| scans.set(0));
        let nested = Value::list(vec![Value::expr(Node::List { items: vec![Value::None] })]);
        let mut record: Record = [(Rc::from("nested"), nested)].into_iter().collect();
        assert_eq!(REFERENCE_SCANS.with(Cell::get), 0, "construction does no reference scans");
        let shared = Value::record(record.clone());
        for _ in 0..32 {
            assert!(!shared.clone().has_runtime_references());
        }
        assert_eq!(REFERENCE_SCANS.with(Cell::get), 3, "each aggregate is visited once");
        // A record clone preserves its known result; replacing an entry
        // invalidates only the clone, while shared children keep theirs.
        let Value::Record(original) = shared else { unreachable!() };
        record = (*original).clone();
        assert!(!Value::record(record.clone()).has_runtime_references());
        assert_eq!(REFERENCE_SCANS.with(Cell::get), 3);
        record.insert(Rc::from("extra"), Value::Thing(ThingRef { index: 1, generation: 0 }));
        assert!(Value::record(record.clone()).has_runtime_references());
        assert_eq!(REFERENCE_SCANS.with(Cell::get), 4);
        record.insert(Rc::from("extra"), Value::None);
        assert!(!Value::record(record).has_runtime_references());
        assert_eq!(REFERENCE_SCANS.with(Cell::get), 5);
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
    #[test]
    fn any_conversion_does_not_rewalk_unchanged_file_aggregates() {
        use crate::types::{NamedType, Type, TypeEnv, TypeName};
        use crate::value::{FileRef, List, Record, Value};
        use std::cell::Cell;
        use std::rc::Rc;

        struct Types {
            queries: Cell<usize>,
        }
        impl TypeEnv for Types {
            fn named(&self, _: &TypeName) -> Option<&NamedType> {
                None
            }
            fn has_asset_context(&self) -> bool {
                self.queries.set(self.queries.get() + 1);
                true
            }
        }
        let types = Types { queries: Cell::new(0) };
        let file = FileRef::new("source.txt", "text/plain", b"actual immutable source".to_vec());
        let mut measurements = Vec::new();
        for count in [1, 64, 4096] {
            let original = Value::list(
                (0..count)
                    .map(|index| {
                        Value::record(
                            [
                                (Rc::from("file"), Value::File(file.clone())),
                                (Rc::from("index"), Value::Number(index as f64)),
                            ]
                            .into_iter()
                            .collect::<Record>(),
                        )
                    })
                    .collect(),
            );
            // Warm the actual immutable aggregate metadata once. The later
            // query count observes the real public boundary method, not a
            // producer counter, time limit or guessed work estimate.
            let warmed = crate::eval::convert(original.clone(), &Type::Any, &types).unwrap();
            let Value::List(items) = &original else { panic!("actual list") };
            let Value::List(warm) = warmed else { panic!("same native list") };
            assert!(List::ptr_eq(items, &warm));
            types.queries.set(0);
            for _ in 0..4 {
                let converted = crate::eval::convert(original.clone(), &Type::Any, &types).unwrap();
                let Value::List(converted) = converted else { panic!("same native list") };
                assert!(
                    List::ptr_eq(items, &converted),
                    "an identity conversion must retain the immutable list"
                );
                for index in [0, count - 1] {
                    let (Value::Record(original), Value::Record(after)) = (&items[index], &converted[index])
                    else {
                        panic!("actual records")
                    };
                    assert!(Rc::ptr_eq(original, after), "records must retain their native allocation");
                    let Some(Value::File(held)) = after.get("file") else { panic!("actual file reference") };
                    assert!(FileRef::ptr_eq(&file, held), "conversion must retain file custody");
                }
            }
            measurements.push((count, types.queries.get()));
        }
        assert!(
            measurements.iter().all(|(_, queries)| *queries <= 4),
            "after warmup ordinary file aggregates may query lexical context at most once per conversion, independent of member count: {measurements:?}"
        );
        assert_eq!(file.bytes(), Some(&b"actual immutable source"[..]));
    }
}
