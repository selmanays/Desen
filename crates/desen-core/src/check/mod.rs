//! The checker (spec 03–06, 10): every rule a package document or a single
//! value can break without running.
//!
//! `check_package` checks a parsed package and returns its sorted
//! diagnostics, located on the canonical text of each file (10 §2.2).
//! `check_files` is `parse-package` followed by `check`, for a package's
//! bytes (what the engine's `load` needs); `check_folder` also takes a
//! folder's entries that are not regular files (what `desen check` needs).
//! `check_value` is `check-value(key, source)` of 05 §15.9: one value of a
//! key, checked without a package, so names are `any`; `CheckedValue::
//! to_value` is the `{ value, diagnostics }` record the language sees.
//! `package_types` gives a package's named types for the runtime's casts.
//! `checked` is `check_package` through a small cache of the last
//! documents checked on this thread, for callers that check the same
//! document again (the editor after every command, 08 §8.1 item 3, and the
//! canvas).
//!
//! The checker works on the normal form N(d) of the document (08 §5): it
//! reports D6202 where the document differs from it and checks N(d), whose
//! canonical text the printer gives with the span of every node. Nodes are
//! found in that text by address (`syntax::span_addr`), so the checked
//! document is never cloned after printing.
//!
//! A node that cannot be resolved or typed (an unknown name, path, type or
//! function, a hole, a path of the wrong class) has type `any`, so no
//! consequence of an error is reported twice (10 §2.5 item 4). Such an
//! `any` is told from one of the language's own by `Checker::unresolved`:
//! no diagnostic is reported for being `any` (D2507, D2302) when that `any`
//! may stand for such a node, or for a name `check-value` does not resolve.

mod actions;
mod calls;
mod constant;
pub(crate) use constant::Budget as ConstantBudget;
mod context;
mod contract;
mod env;
mod expr;
mod formats;
mod keys;
pub(crate) mod locate;
mod lvalues;
mod members;
mod model;
mod names;
pub(crate) mod operators;
mod package;
mod pagination;
mod patterns;
pub(crate) mod query;
#[cfg(test)]
pub(crate) mod sig;
#[cfg(not(test))]
mod sig;
mod token_parts;
pub(crate) mod tokens;
mod types;
mod typing;
mod value;
mod variables;

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

pub use crate::eval::diagnostic_value;
pub use context::Context;
pub(crate) use context::{document_context, remember_folder};
pub use env::{PackageTypes, engine_types};
pub(crate) use formats::Range;
pub(crate) use keys::{KeyForm, classify};
pub(crate) use members::{is_constant, payload_of};
pub(crate) use members::{list_items, record_entries};
pub(crate) use members::{persistence_key_ok, plain_type};
pub(crate) use model::{Model, unprinted_file_docs};
pub use package::required_engine;
pub(crate) use package::type_package_in;
pub use package::{check_files, check_folder, check_runtime_folder, package_types, type_package};
pub(crate) use types::screen_size_type;
pub use typing::{EachKey, Typing};
pub use value::{CheckedValue, check_value, diagnostic_json, diagnostics_value};
pub(crate) use variables::parameter_range;

use crate::base::sha256::{Digest, Sha256, sha256};
use crate::diag::{Diagnostic, Location, Severity, code_info};
use crate::eval::Statics;
use crate::syntax::SpanKind;
use crate::syntax::document::{CanvasPlacement, Field, Member, Package, Thing, TypeDecl};
use crate::syntax::lines::Printed;
use crate::syntax::node::{DeclEntry, EventDecl};
use crate::types::Type;
use crate::value::{Record, Value};
use locate::TextMap;
use sig::PayloadField;

/// Checks a package document (`check` of 05 §15.9 without bindings).
pub fn check_package(package: &Package) -> Vec<Diagnostic> {
    #[cfg(test)]
    CHECKS.with(|n| n.set(n.get() + 1));
    package::check(package)
}

/// How many checked documents the cache keeps, the most recent first.
const CACHE_SIZE: usize = 4;

/// A checked document, its canonical cost, the record orders that
/// document equality does not compare, and its prepared files, which the
/// next check of an edited document reuses where a file is unchanged.
struct Entry {
    canonical: Canonical,
    document: Package,
    records: Vec<Rc<Record>>,
    checked: Rc<Checked>,
    kept: package::Kept,
    context: Context,
}

/// The canonical files' hash before final padding (`canonical_hash`), and
/// their byte cost.
struct Canonical {
    digest: Digest,
    prefix: Sha256,
    bytes: u64,
}

/// A complete check; typing belongs to these exact immutable nodes.
pub(crate) struct Checked {
    pub diagnostics: Rc<[Diagnostic]>,
    pub normal: Package,
    pub typing: Typing,
}

/// An existing check and its canonical prefix, ready to append vendored files.
pub(crate) struct PreparedCheck {
    pub checked: Rc<Checked>,
    pub prefix: Sha256,
    pub bytes: u64,
}

thread_local! {
    /// The last documents checked by `checked`. The written document and
    /// its record orders find an entry before printing; callers with
    /// canonical text use its digest and the written document. D6202
    /// reads the written form, and record order affects printed locations.
    static CACHE: RefCell<Vec<Rc<Entry>>> = const { RefCell::new(Vec::new()) };
}

#[cfg(test)]
thread_local! {
    /// How many times `check_package` ran on this thread.
    pub(crate) static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many cache lookups needed canonical printing.
    pub(crate) static CACHE_PRINTS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many files a check normalized, marked and printed.
    pub(crate) static PREPARED_FILES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// Whether every check that reuses an earlier one is also made whole
    /// and compared with it.
    pub(crate) static VERIFY_CHECKS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    /// How many checks that reused an earlier one were compared.
    pub(crate) static VERIFIED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many files' trees a check walked.
    pub(crate) static WALKED_FILES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    /// How many bytes of canonical text checks hashed.
    pub(crate) static HASHED_TEXT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The digest of a canonical text.
pub(crate) fn text_digest(text: &str) -> Digest {
    #[cfg(test)]
    HASHED_TEXT.with(|n| n.set(n.get() + text.len()));
    sha256(text.as_bytes())
}

/// Empties this thread's cache of checked documents.
#[cfg(test)]
pub(crate) fn clear_cache() {
    CACHE.with(|cache| cache.borrow_mut().clear());
}

/// `check_package(package)`, from the cache when this thread checked the
/// same document among the last ones, and the bytes of the document's
/// canonical text. A document with a node that has no normal form has no
/// canonical text to find it by: it is checked again and has no bytes.
#[cfg(test)]
pub(crate) fn checked(package: &Package) -> (Rc<[Diagnostic]>, Option<u64>) {
    checked_with(package, &Context::default())
}

pub(crate) fn checked_with(package: &Package, context: &Context) -> (Rc<[Diagnostic]>, Option<u64>) {
    if let Some(found) = prepared_check_with(package, context) {
        return (found.checked.diagnostics.clone(), Some(found.bytes));
    }
    #[cfg(test)]
    CACHE_PRINTS.with(|n| n.set(n.get() + 1));
    #[cfg(test)]
    CHECKS.with(|n| n.set(n.get() + 1));
    let base = latest();
    let base = base.as_deref().map(|entry| package::Base { document: &entry.document, kept: &entry.kept });
    let (((diagnostics, normal, typing), canonical), kept) = package::check_canonical(package, base, context);
    #[cfg(test)]
    verify(package, context, base.is_some(), (&diagnostics, &normal, &typing), canonical.as_ref());
    let checked = Rc::new(Checked { diagnostics: diagnostics.into(), normal, typing });
    let bytes = canonical.map(|canonical| {
        let bytes = canonical.bytes;
        remember(package, canonical, checked.clone(), kept, context);
        bytes
    });
    (checked.diagnostics.clone(), bytes)
}

/// A focused binding walk never reuses a walk that did not collect bindings.
/// Its normal form owns the exact occurrences recorded in its typing table.
pub(crate) fn binding_snapshot(package: &Package, context: &Context) -> Checked {
    let (diagnostics, normal, typing) = package::binding_check(package, context);
    Checked { diagnostics: diagnostics.into(), normal, typing }
}

/// The most recently checked document.
fn latest() -> Option<Rc<Entry>> {
    CACHE.with(|cache| cache.borrow().first().cloned())
}

/// A check that reused an earlier one gives what a whole check gives:
/// diagnostics, normal form, canonical text and static facts.
#[cfg(test)]
fn verify(
    package: &Package,
    context: &Context,
    reused: bool,
    typed: (&[Diagnostic], &Package, &Typing),
    canonical: Option<&Canonical>,
) {
    if !reused || !VERIFY_CHECKS.with(std::cell::Cell::get) {
        return;
    }
    // The whole check counts nothing: counters tell what the check itself did.
    let counters = (
        PREPARED_FILES.with(std::cell::Cell::get),
        WALKED_FILES.with(std::cell::Cell::get),
        HASHED_TEXT.with(std::cell::Cell::get),
        crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get),
    );
    let (((diagnostics, normal, typing), whole), _) = package::check_canonical(package, None, context);
    PREPARED_FILES.with(|n| n.set(counters.0));
    WALKED_FILES.with(|n| n.set(counters.1));
    HASHED_TEXT.with(|n| n.set(counters.2));
    crate::syntax::printer::FILE_PRINTS.with(|n| n.set(counters.3));
    assert_eq!(typed.0, &diagnostics[..], "the diagnostics differ from a whole check");
    assert!(typed.1 == &normal, "the normal form differs from a whole check");
    if canonical.is_some() {
        assert_eq!(
            canonical.map(|c| (c.digest, c.bytes)),
            whole.as_ref().map(|c| (c.digest, c.bytes)),
            "the canonical text differs from a whole check"
        );
    }
    if let Err(why) = typed.2.same_occurrences(typed.1, &typing, &normal) {
        panic!("the static facts differ from a whole check: {why}");
    }
    VERIFIED.with(|n| n.set(n.get() + 1));
}

/// Reuses only a complete check of the same written document and record order.
pub(crate) fn prepared_check(package: &Package) -> Option<PreparedCheck> {
    prepared_check_with(package, &Context::default())
}

/// Recheck diagnostics when only context changed, retaining the host's
/// already prepared canonical sources. No context's diagnostics are reused
/// as another's, and the canvas does not print those sources twice.
pub(crate) fn prepared_context(package: &Package, context: &Context) -> Option<PreparedCheck> {
    if let Some(found) = prepared_check_with(package, context) {
        return Some(found);
    }
    let records = package::record_order(package);
    if CACHE.with(|cache| {
        cache.borrow().iter().any(|entry| {
            &entry.document == package
                && records.len() == entry.records.len()
                && records
                    .iter()
                    .zip(&entry.records)
                    .all(|(a, b)| Rc::ptr_eq(a, b) || a.iter().map(|(k, _)| k).eq(b.iter().map(|(k, _)| k)))
        })
    }) {
        checked_with(package, context);
        return prepared_check_with(package, context);
    }
    None
}

pub(crate) fn prepared_check_with(package: &Package, context: &Context) -> Option<PreparedCheck> {
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let mut records = None;
        let at = cache.iter().position(|entry| {
            if &entry.document != package || &entry.context != context {
                return false;
            }
            let records = records.get_or_insert_with(|| package::record_order(package));
            records.len() == entry.records.len()
                && records
                    .iter()
                    .zip(&entry.records)
                    .all(|(a, b)| Rc::ptr_eq(a, b) || a.iter().map(|(k, _)| k).eq(b.iter().map(|(k, _)| k)))
        })?;
        let entry = cache.remove(at);
        let found = PreparedCheck {
            checked: entry.checked.clone(),
            prefix: entry.canonical.prefix.clone(),
            bytes: entry.canonical.bytes,
        };
        cache.insert(0, entry);
        Some(found)
    })
}

#[cfg(test)]
pub(crate) fn checked_typed(package: &Package, printed: &Printed) -> Rc<Checked> {
    checked_typed_with(package, printed, &Context::default())
}

pub(crate) fn checked_typed_with(package: &Package, printed: &Printed, context: &Context) -> Rc<Checked> {
    let canonical = canonical_key(
        printed.files.iter().map(|(path, text)| (path.as_str(), text_digest(text), text.len())),
    );
    let found = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let at = cache.iter().position(|entry| {
            entry.canonical.digest == canonical.digest
                && &entry.document == package
                && &entry.context == context
        })?;
        let entry = cache.remove(at);
        let found = entry.checked.clone();
        cache.insert(0, entry);
        Some(found)
    });
    if let Some(found) = found {
        return found;
    }
    #[cfg(test)]
    CHECKS.with(|n| n.set(n.get() + 1));
    let base = latest();
    let base = base.as_deref().map(|entry| package::Base { document: &entry.document, kept: &entry.kept });
    let ((diagnostics, normal, typing), kept) = package::check_typed(package, base, context);
    #[cfg(test)]
    verify(package, context, base.is_some(), (&diagnostics, &normal, &typing), None);
    let checked = Rc::new(Checked { diagnostics: diagnostics.into(), normal, typing });
    remember(package, canonical, checked.clone(), kept, context);
    checked
}

/// Where a diagnostic points.
#[derive(Clone, Copy)]
pub(crate) enum At<'x> {
    Value(&'x Value),
    Key(&'x Member),
    Thing(&'x Thing),
    Entry(&'x DeclEntry),
    Event(&'x EventDecl),
    TypeDecl(&'x TypeDecl),
    Field(&'x Field),
    Placement(&'x CanvasPlacement),
    Axis(&'x crate::syntax::document::Axis),
    VarEntry(&'x crate::syntax::document::VarEntry),
    Scope(&'x crate::syntax::document::Scope),
    /// The current line.
    Line,
    /// A location found earlier.
    Here(Location),
}

/// The type `event` has at a position (05 §6.7).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum EventTy {
    /// There is no payload: reading `event` is D2309.
    Missing,
    /// `check-value` does not resolve `event`.
    Any,
    /// An ontology event's payload.
    Fields(Rc<[(Rc<str>, PayloadField)]>),
    /// A custom event's record or `logic.when(e, changes)`'s record.
    Record(Type),
}

/// A narrowing fact about a path (05 §8.5).
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Narrow {
    /// The path is not `none`.
    Present,
    /// A type test narrowed the path to this type.
    To(Type),
}

pub(crate) type Facts = Rc<BTreeMap<String, Narrow>>;

/// A statically known line site: a thing of a checked tree.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Site {
    pub tree: usize,
    pub thing: u32,
}

/// Limits on what a value may read (D3004, D3113).
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct Limits {
    /// `existence.mounted` or an instance argument of this thing: its own
    /// `state.local`, `state.derived` and `data.binding` cannot be read.
    pub own: Option<(Site, &'static str)>,
    /// In `existence.mounted`: `self` and `@name` of the thing itself or a
    /// descendant cannot be read either.
    pub mounted: bool,
    /// A `state.local` default: later entries of the same value.
    pub later: Option<(Site, Rc<[Rc<str>]>)>,
    /// The aliases of this thing's `structure.each` are not visible (its
    /// own source).
    pub hide_each: Option<Site>,
    /// The leaf this property line assigns: reading it through `self` is a
    /// cycle (D2503).
    pub own_leaf: Option<&'static str>,
}

/// What an action slot may hold here (06 §2.1, §4.6).
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(crate) struct Slot {
    /// `stop` is allowed: a handler key of a bubbling event.
    pub stop: bool,
    /// `prevent` is allowed: a handler key of an event with built-ins.
    pub prevent: bool,
    /// Inside a deferred body (`after`, `every`, `debounce`, `throttle`).
    pub deferred: bool,
}

/// The context of one expression.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Cx {
    pub site: Option<Site>,
    pub event: EventTy,
    pub facts: Facts,
    /// A reactive position (05 §13.2): `uid()` and `now()` are D2508.
    pub reactive: bool,
    pub limits: Limits,
}

impl Cx {
    pub fn new(site: Option<Site>, event: EventTy) -> Self {
        Cx { site, event, facts: Rc::new(BTreeMap::new()), reactive: false, limits: Limits::default() }
    }

    pub fn reactive(mut self, reactive: bool) -> Self {
        self.reactive = reactive;
        self
    }

    pub fn with_facts(&self, facts: &[(String, Narrow)]) -> Cx {
        if facts.is_empty() {
            return self.clone();
        }
        let mut map = (*self.facts).clone();
        for (path, narrow) in facts {
            add_fact(&mut map, path, narrow.clone());
        }
        Cx { facts: Rc::new(map), ..self.clone() }
    }
}

/// Adds a fact and the presence of every prefix of its path (05 §8.5 item 2).
pub(crate) fn add_fact(map: &mut BTreeMap<String, Narrow>, path: &str, narrow: Narrow) {
    let mut end = path.len();
    let mut first = true;
    loop {
        let prefix = path.get(..end).unwrap_or(path);
        if first {
            map.insert(prefix.to_string(), narrow.clone());
            first = false;
        } else {
            map.entry(prefix.to_string()).or_insert(Narrow::Present);
        }
        match prefix.rfind('.') {
            Some(dot) => end = dot,
            None => break,
        }
    }
}

/// A name bound inside a value: a lambda parameter, a `let` or an action
/// `each` alias (05 §6.1 items 1–2).
#[derive(Debug, Clone)]
pub(crate) struct Local {
    pub name: Rc<str>,
    pub ty: Type,
    pub kind: LocalKind,
    pub read: bool,
    /// Where a `let` is written, for D2105.
    pub at: Option<Location>,
    /// Its type was computed with an unresolved node (`Checker::unresolved`).
    pub unresolved: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LocalKind {
    Lambda,
    Let,
    Each,
}

/// The state of a lazily computed declaration or alias type.
#[derive(Debug, Clone)]
pub(crate) enum Lazy {
    Computing,
    /// The type, and whether it was computed with an unresolved node
    /// (`Checker::unresolved`).
    Done(Type, bool),
}

/// The checker of one package or one value.
pub(crate) struct Checker<'a> {
    pub model: Option<&'a Model<'a>>,
    pub types: &'a PackageTypes,
    pub out: Vec<Diagnostic>,
    /// Diagnostics are dropped while positive (types computed on demand).
    pub quiet: u32,
    pub file: String,
    pub text: &'a TextMap,
    pub identity: Option<String>,
    /// The location of the current line, for nodes without a span.
    pub line: Option<Location>,
    /// When set, every location is this one (a `check-value` source that
    /// is not its canonical text).
    pub whole: Option<Location>,
    pub locals: Vec<Local>,
    pub token_modes: BTreeMap<String, String>,
    pub decl_types: BTreeMap<(Site, usize), Lazy>,
    pub each_types: BTreeMap<Site, Lazy>,
    /// Declarations found in a dependency cycle (D2503).
    pub cycles: std::collections::BTreeSet<(Site, usize)>,
    /// `check-value`: names are not resolved.
    pub loose: bool,
    /// Nesting depth of the walk, to stay far from the stack's end.
    pub depth: u32,
    /// How many unresolved nodes the walk has met: a node an error is
    /// reported for (it has no type of its own), a name `check-value` does
    /// not resolve (05 §15.9) and a name assumed to exist (10 §2.5 item 4).
    /// An `any` whose check advanced it may stand for such a node.
    pub unresolved: u64,
    /// What `typing` records for the runtime, when it is the walk.
    pub typing: Option<Typing>,
    /// A focused semantic edit may request the bindings of these exact nodes.
    pub collect_bindings: bool,
    /// One requested expression occurrence, only during an editor query.
    pub probe: Option<Box<query::Probe>>,
    /// Exact holes of one immutable editor shadow expression. Normal checks
    /// have no tolerance; overload trials retain it but suppress captures.
    pub construction_holes: Option<BTreeMap<usize, Option<Type>>>,
    /// The facts the evaluator takes from the walk's types
    /// (`eval::statics`), for the runtime and the checker's own constant
    /// calls.
    pub statics: Statics,
    /// While one file's trees are walked: what the walk records, in order,
    /// so that a later check can record it again without the walk.
    pub writes: Option<Vec<typing::Write>>,
    /// The facts as every write sets them directly, apart from the journal
    /// and its replay: what a whole check's `statics` must hold.
    #[cfg(test)]
    pub direct: Statics,
}

/// Values nest at most 128 deep (01 §2); this leaves room for the walk.
pub(crate) const MAX_DEPTH: u32 = 400;

impl<'a> Checker<'a> {
    pub fn new(model: Option<&'a Model<'a>>, types: &'a PackageTypes, text: &'a TextMap) -> Self {
        Checker {
            model,
            types,
            out: Vec::new(),
            quiet: 0,
            file: String::new(),
            text,
            identity: None,
            line: None,
            whole: None,
            locals: Vec::new(),
            token_modes: BTreeMap::new(),
            decl_types: BTreeMap::new(),
            each_types: BTreeMap::new(),
            cycles: std::collections::BTreeSet::new(),
            loose: model.is_none(),
            depth: 0,
            unresolved: 0,
            typing: None,
            collect_bindings: false,
            probe: None,
            construction_holes: None,
            statics: Statics::default(),
            writes: None,
            #[cfg(test)]
            direct: Statics::default(),
        }
    }

    pub fn locate(&self, at: At<'_>) -> Option<Location> {
        if let Some(whole) = self.whole {
            return Some(whole);
        }
        let found = match at {
            At::Value(v) => self.text.find(SpanKind::Value, v),
            At::Key(m) => self.text.find(SpanKind::Key, m),
            At::Thing(t) => self.text.find(SpanKind::Thing, t),
            At::Entry(e) => self.text.find(SpanKind::Entry, e),
            At::Event(e) => self.text.find(SpanKind::Event, e),
            At::TypeDecl(d) => self.text.find(SpanKind::TypeDecl, d),
            At::Field(f) => self.text.find(SpanKind::Field, f),
            At::Placement(p) => self.text.find(SpanKind::CanvasPlacement, p),
            At::Axis(a) => self.text.find(SpanKind::Axis, a),
            At::VarEntry(e) => self.text.find(SpanKind::VarEntry, e),
            At::Scope(s) => self.text.find(SpanKind::Scope, s),
            At::Line => None,
            At::Here(location) => Some(location),
        };
        found.or(self.line)
    }

    /// Reports a diagnostic at `at`, with the current file and identity.
    /// An error counts as an unresolved node even where it is dropped.
    pub fn report(&mut self, code: &'static str, message: impl Into<String>, at: At<'_>) {
        if code_info(code).is_none_or(|info| info.severity == Severity::Error) {
            self.note_unresolved();
        }
        if self.quiet > 0 {
            return;
        }
        let mut d = Diagnostic::new(code, message).in_file(self.file.clone());
        if let Some(location) = self.locate(at) {
            d = d.at(location);
        }
        if let Some(identity) = &self.identity {
            d = d.with_identity(identity.clone());
        }
        self.out.push(d);
    }

    /// Reports with an explicit identity.
    pub fn report_id(&mut self, code: &'static str, message: impl Into<String>, at: At<'_>, identity: &str) {
        let saved = self.identity.replace(identity.to_string());
        self.report(code, message, at);
        self.identity = saved;
    }

    pub fn push_local(&mut self, name: Rc<str>, ty: Type, kind: LocalKind, unresolved: bool) {
        self.locals.push(Local { name, ty, kind, read: false, at: None, unresolved });
    }

    /// Notes an unresolved node (`unresolved`).
    pub fn note_unresolved(&mut self) {
        self.unresolved = self.unresolved.saturating_add(1);
    }

    /// Checks `value` with no expected type. The flag says its type is an
    /// `any` that may stand for an unresolved node, not one of its own.
    pub fn operand(&mut self, value: &Value, cx: &Cx) -> (Type, bool) {
        let before = self.unresolved;
        let ty = self.expr(value, None, cx);
        let unresolved = ty == Type::Any && self.unresolved != before;
        (ty, unresolved)
    }
}

fn canonical_key<'a>(files: impl Iterator<Item = (&'a str, Digest, usize)>) -> Canonical {
    let (hash, bytes) = canonical_hash(files);
    Canonical { digest: hash.clone().finish(), prefix: hash, bytes }
}

/// The hash of a package's canonical files before final padding, and their
/// byte cost, from each file's path, the digest of its text and the text's
/// length: a check that printed one file again hashes only that file's
/// text.
pub(crate) fn canonical_hash<'a>(files: impl Iterator<Item = (&'a str, Digest, usize)>) -> (Sha256, u64) {
    let mut hash = Sha256::new();
    let mut bytes = 0;
    for (path, digest, length) in files {
        for part in [path.as_bytes(), &[0], &digest, &[0]] {
            hash.update(part);
        }
        bytes += length as u64;
    }
    (hash, bytes)
}

fn remember(
    package: &Package,
    canonical: Canonical,
    checked: Rc<Checked>,
    kept: package::Kept,
    context: &Context,
) {
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.insert(
            0,
            Rc::new(Entry {
                canonical,
                document: package.clone(),
                records: package::record_order(package),
                checked,
                kept,
                context: context.clone(),
            }),
        );
        cache.truncate(CACHE_SIZE);
    });
}
