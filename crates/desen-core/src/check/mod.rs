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
mod contract;
mod editor;
mod env;
mod expr;
mod formats;
mod keys;
pub(crate) mod locate;
mod members;
mod model;
mod names;
mod package;
mod sig;
mod types;
mod typing;
mod value;

#[cfg(test)]
mod tests;

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

pub use crate::eval::diagnostic_value;
#[cfg(test)]
pub(crate) use editor::EDITOR_MODELS;
pub(crate) use editor::{
    EditorContext, EditorDeclaration, EditorInvocation, EditorMember, EditorRead, EditorScope,
    editor_action_valid, editor_call_parameters, editor_call_valid, editor_emissions,
    editor_expression_result_fits, editor_expression_valid, editor_filter_type, editor_index_types,
    editor_infer, editor_interpolation_type, editor_invocations, editor_key_names, editor_lambda_names,
    editor_line_allowed, editor_local_type_allowed, editor_lvalue_type, editor_match_patterns_valid,
    editor_object_result_fits, editor_open_read_member, editor_read_members, editor_read_roots,
    editor_reads_for, editor_receiver_result_has_members, editor_reload_sources, editor_repeat_key_type,
    editor_repeat_source, editor_request_results, editor_result_fits, editor_result_fits_with_fold,
    editor_write_targets, editor_write_value_valid, with_editor_context,
};
pub use env::{PackageTypes, engine_types};
pub(crate) use members::plain_type as property_type;
pub(crate) use members::{
    constant_call_form, list_items, potential_constant_form, record_entries, valid_filter_arguments,
};
pub use package::{check_files, check_folder, package_types, type_package};
pub(crate) use package::{is_bind_target, required_engine};
pub use typing::{EachKey, Typing};
pub use value::{CheckedValue, check_value, diagnostic_json, diagnostics_value};

use crate::base::sha256::{Digest, Sha256};
use crate::diag::{Diagnostic, Location, Severity, code_info};
use crate::eval::Statics;
use crate::syntax::SpanKind;
use crate::syntax::document::{CanvasPlacement, Field, Member, Package, Thing, TypeDecl};
use crate::syntax::lines::Printed;
use crate::syntax::node::{DeclEntry, EventDecl};
use crate::types::Type;
use crate::value::Value;
use locate::TextMap;
use model::Model;
use sig::PayloadField;

/// Checks a package document (`check` of 05 §15.9 without bindings).
pub fn check_package(package: &Package) -> Vec<Diagnostic> {
    #[cfg(test)]
    CHECKS.with(|n| n.set(n.get() + 1));
    package::check(package)
}

/// How many checked documents the cache keeps, the most recent first.
const CACHE_SIZE: usize = 4;

/// A checked document: the digest of its canonical files, the document and
/// its diagnostics.
type Entry = (Digest, Package, Rc<[Diagnostic]>);

thread_local! {
    /// The last documents checked by `checked`. An entry is found by the
    /// canonical text and by the document as written, since the check
    /// reads both: two documents with the same canonical text can differ
    /// where it compares them with their normal form (D6202), and two
    /// equal documents can print differently (records compare in any
    /// order but print in theirs).
    static CACHE: RefCell<Vec<Entry>> = const { RefCell::new(Vec::new()) };
}

#[cfg(test)]
thread_local! {
    /// How many times `check_package` ran on this thread.
    pub(crate) static CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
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
pub(crate) fn checked(package: &Package) -> (Rc<[Diagnostic]>, Option<u64>) {
    match crate::syntax::lines::print_package(package) {
        Some(printed) => {
            let bytes = printed.files.iter().map(|(_, text)| text.len() as u64).sum();
            (checked_printed(package, &printed), Some(bytes))
        }
        None => (check_package(package).into(), None),
    }
}

/// `checked` of a document whose canonical text is `printed`.
pub(crate) fn checked_printed(package: &Package, printed: &Printed) -> Rc<[Diagnostic]> {
    let mut hash = Sha256::new();
    for (path, text) in &printed.files {
        for part in [path.as_bytes(), &[0], text.as_bytes(), &[0]] {
            hash.update(part);
        }
    }
    let digest = hash.finish();
    let found = CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        let at = cache.iter().position(|(d, document, _)| *d == digest && document == package)?;
        let entry = cache.remove(at);
        let found = entry.2.clone();
        cache.insert(0, entry);
        Some(found)
    });
    if let Some(found) = found {
        return found;
    }
    let diagnostics: Rc<[Diagnostic]> = check_package(package).into();
    CACHE.with(|cache| {
        let mut cache = cache.borrow_mut();
        cache.insert(0, (digest, package.clone(), diagnostics.clone()));
        cache.truncate(CACHE_SIZE);
    });
    diagnostics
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
    /// The current line.
    Line,
    /// A location found earlier.
    Here(Location),
}

/// The type `event` has at a position (05 §6.7).
#[derive(Debug, Clone)]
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
#[derive(Debug, Clone, Default)]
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
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Slot {
    /// `stop` is allowed: a handler key of a bubbling event.
    pub stop: bool,
    /// `prevent` is allowed: a handler key of an event with built-ins.
    pub prevent: bool,
    /// Inside a deferred body (`after`, `every`, `debounce`, `throttle`).
    pub deferred: bool,
}

/// The context of one expression.
#[derive(Debug, Clone)]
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

/// The private result choices of one completion attempt.
#[derive(Default)]
pub(crate) struct CompletionResults {
    /// Keep each node alive while its address identifies a private choice.
    pub chosen: BTreeMap<usize, (Value, Type)>,
    pub pending: Option<(usize, Value, Vec<Type>)>,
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
    /// Result probes constrain unresolved arithmetic operands by the
    /// surrounding expected type; ordinary source diagnostics do not.
    pub completion_probe: bool,
    /// A private result-type local has no constant value to evaluate.
    pub constant_result_probe: bool,
    /// A kind-only probe cannot establish the fields of an unknown type.
    pub result_kind_probe: bool,
    pub result_kind_conflict: bool,
    /// Representation facts of private result locals; never source values.
    pub result_text_domains: Vec<(Rc<str>, crate::value::TextDomain)>,
    pub result_unfoldable_names: Vec<Rc<str>>,
    /// Typed private locals whose future values may be constant.
    pub result_foldable_names: Vec<Rc<str>>,
    /// Possible partial results replayed through the ordinary expression walk.
    pub completion_results: Option<CompletionResults>,
    /// Incomplete private calls have no value for constant evaluation.
    /// Keep their nodes alive; the boolean records a possible constant form.
    pub deferred_calls: Vec<(Value, bool)>,
    /// What `typing` records for the runtime, when it is the walk.
    pub typing: Option<Typing>,
    /// The facts the evaluator takes from the walk's types
    /// (`eval::statics`), for the runtime and the checker's own constant
    /// calls.
    pub statics: Statics,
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
            decl_types: BTreeMap::new(),
            each_types: BTreeMap::new(),
            cycles: std::collections::BTreeSet::new(),
            loose: model.is_none(),
            depth: 0,
            unresolved: 0,
            completion_probe: false,
            constant_result_probe: false,
            result_kind_probe: false,
            result_kind_conflict: false,
            result_text_domains: Vec::new(),
            result_unfoldable_names: Vec::new(),
            result_foldable_names: Vec::new(),
            completion_results: None,
            deferred_calls: Vec::new(),
            typing: None,
            statics: Statics::default(),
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

pub(crate) use calls::CallParameters;
pub(crate) use sig::SigType;

pub(crate) use names::scalar_literal_type;

/// The schema signature shared by checking and system request execution.
pub(crate) fn request_signature(path: &str) -> Option<sig::Overload> {
    crate::schema::request(path)?.ty.and_then(sig::signatures)?.pop()
}
