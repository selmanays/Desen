//! The program: a package document lowered into immutable definitions the
//! runtime instantiates (spec 03, 04 §1, 06 §3, 07).
//!
//! Every thing of every screen and template file becomes a `Def` with its
//! lexical parent and children, its role, its argument lines and its lines
//! sorted by what the runtime does with them: leaf-affecting property lines
//! with the leaves they cover (schema/00 §7), handler lines with their keys
//! parsed (06 §3), declarations (04 §1.2) and the `structure.*` lines. Static
//! name resolution that the runtime needs (custom event declarations,
//! 06 §4.8; `@name`, 05 §6.3) is computed here once and cached. What
//! depends on static types (the default `structure.each` keys, 03 §8.3, and
//! the facts the evaluator takes about expression nodes, `eval::statics`)
//! comes from the checker's typing of the package (`check::type_package`);
//! a `logic.when` key runs the checker's parse of its condition, so the
//! facts about its nodes are found.
//!
//! The program trusts a package that `check` accepted: where a rule is a
//! check error, lowering keeps going with the most neutral reading instead of
//! failing (for example an unknown key is simply not a leaf-affecting line).
//! A package that uses a construct this engine build does not implement is
//! not lowered at all (`support`).
//!
//! Each def also knows which leaves its things can take a value for other
//! than the schema default, and from which lines (`leaves`): a thing reads
//! every other leaf as its default for its whole life.

#[cfg(test)]
thread_local! {
    static RUNTIME_CODE_WORK: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) };
}

#[cfg(test)]
pub(crate) fn take_runtime_code_work() -> (usize, usize) {
    RUNTIME_CODE_WORK.with(|work| work.replace((0, 0)))
}

mod assets;
pub(crate) use assets::package_name;
pub mod faulty;
mod leaves;
mod library;
mod names;
mod support;
mod types;

use std::collections::BTreeMap;
use std::mem::size_of;
use std::rc::Rc;

#[cfg(test)]
thread_local! { static FILE_CODE_WORK: std::cell::Cell<(usize, usize)> = const { std::cell::Cell::new((0, 0)) }; }
#[cfg(test)]
pub(crate) fn take_file_code_work() -> (usize, usize) {
    FILE_CODE_WORK.with(|work| work.replace((0, 0)))
}

use crate::base::bytes::Count;
use crate::base::hash::{WordMap, WordSet};
use crate::check::{EachKey, Typing, list_items, record_entries};
use crate::diag::Diagnostic;
use crate::eval::{NodeStatics, Statics};
use crate::schema::{self, Class, Leaf};
use crate::syntax::document::{Package, ThingId, ThingTree};
use crate::syntax::node::{DeclEntry, Node};
use crate::types::lower::{NameContext, lower, lower_param};
use crate::types::{Type, TypeEnv};
use crate::value::Value;

pub use leaves::{LeafSources, Source, spread_reaches};
pub use library::CodeLines;
pub use names::NamePath;
pub use types::ProgramTypes;
pub(crate) use types::{named_type as dependency_named_type, qualify as qualify_type};

/// A definition: one `thing` of one file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DefId(pub u32);

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FileId(pub u32);

/// A custom event declaration (06 §4.8 item 2).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EventId(pub u32);

/// One of the two layers of an instance root (03 §3.2); every other thing
/// has only its own layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum LayerKind {
    /// The template root's lines, in the template's scope.
    Template,
    /// The thing's own lines (an instance's lines, in the host's scope).
    Own,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Ordinary,
    Screen,
    Template,
}

#[derive(Debug, Clone)]
pub struct FileDef {
    /// The canonical source page; independent definitions share this path.
    pub path: Rc<str>,
    pub kind: FileKind,
    pub root: DefId,
    /// The dependency whose vendored template this is, by its alias path
    /// (`ui`, or `ui/icons` for `ui`'s own dependency); `None` for the
    /// package's own files.
    pub package: Option<Rc<str>>,
}

/// Where one covered leaf takes its value from a line's value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Target {
    /// A leaf or mode group.
    pub leaf: Leaf,
    /// For a composite line, the record field that carries the leaf's value.
    pub field: Option<&'static str>,
}

/// A property line that assigns leaves: a leaf, mode group, alias, or a group
/// with a shorthand or a composite (schema/00 §3.1, §7).
#[derive(Debug, Clone)]
pub struct PropLine {
    pub key: Rc<str>,
    pub value: Value,
    /// The leaves the line assigns through its shorthand (or itself).
    pub whole: Vec<Leaf>,
    /// For a composite group, the leaves each record field assigns.
    pub composite: Vec<Target>,
    /// schema/00 §7.4: the number of leaves the line assigns.
    pub coverage: u32,
}

impl PropLine {
    /// Whether the line can assign `leaf`.
    pub fn covers(&self, leaf: Leaf) -> bool {
        self.whole.contains(&leaf) || self.composite.iter().any(|t| t.leaf == leaf)
    }
}

/// What a handler key selects (06 §3.1).
#[derive(Debug, Clone, PartialEq)]
pub enum HandlerKind {
    /// An ontology event with its filter arguments, defaults filled in, in
    /// the order of the entry's `arguments`.
    Event { path: &'static str, filters: Vec<(Rc<str>, Value)> },
    /// `events.on.N`, resolved to its declaration.
    On { name: Rc<str>, event: Option<EventId> },
    /// `events.capture.E`.
    Capture(CaptureTarget),
    /// `events.listen.T.E`: T by name, resolved like `@T` from the line.
    Listen { thing: Rc<str>, target: CaptureTarget },
    /// `logic.when(c)` and `logic.when(e, changes)`.
    When { test: Value, changes: bool },
    /// `network.stream($h)` and `network.response($h)` (06 §3.6). They
    Handle { path: &'static str, name: Rc<str> },
}

#[derive(Debug, Clone, PartialEq)]
pub enum CaptureTarget {
    Event { path: &'static str, filters: Vec<(Rc<str>, Value)> },
    Custom { name: Rc<str>, event: Option<EventId> },
}

#[derive(Debug, Clone)]
pub struct HandlerLine {
    /// The canonical key text.
    pub key: Rc<str>,
    pub value: Value,
    pub kind: HandlerKind,
}

#[derive(Debug, Clone)]
pub struct ParamDecl {
    pub name: Rc<str>,
    pub ty: Type,
    pub bind: bool,
    pub default: Option<Value>,
    /// The parameter's `range` (04 §1.2): only clamping forms (D3017).
    pub(crate) range: Option<crate::runtime::Range>,
}

#[derive(Debug, Clone)]
pub struct LocalDecl {
    pub name: Rc<str>,
    /// The written type, or the type of a scalar literal default (04 §2.1).
    pub ty: Type,
    pub default: Option<Value>,
    /// The `state.persistence` key naming this entry, if any.
    pub persist: Option<Rc<str>>,
}

#[derive(Debug, Clone)]
pub struct DerivedDecl {
    pub name: Rc<str>,
    pub ty: Option<Type>,
    pub value: Value,
}

/// A `data.binding` entry (04 §5.1): `$name = member(arg: e, …)`. Only the
/// canvas reads it (`Program::for_canvas`); a running package that
/// declares one is refused (`support`).
#[derive(Debug, Clone)]
pub struct SourceDecl {
    pub name: Rc<str>,
    /// The contract data member; `None` when the entry is not a member call.
    pub member: Option<Rc<str>>,
    pub args: Vec<(Rc<str>, Value)>,
    /// The entry holds a hole: a source that is `empty` and never loads
    /// (08 §11.1 item 4).
    pub unloaded: bool,
}

/// A contract data member (04 §8.3): its parameters and result type.
#[derive(Debug, Clone)]
pub struct DataMember {
    pub params: Vec<(Rc<str>, Type)>,
    pub result: Type,
}

/// The lines of one layer (06 §1): a template root's lines, or a thing's own.
#[derive(Debug, Clone, Default)]
pub struct Layer {
    /// Leaf-affecting property lines in canonical key order.
    pub props: CodeLines,
    /// The `structure.spread` line's value.
    pub spread: Option<Value>,
    /// The `existence.mounted` line's value.
    pub mounted: Option<Value>,
    /// Handler lines in canonical key order.
    pub handlers: Vec<HandlerLine>,
    pub params: Vec<ParamDecl>,
    pub locals: Vec<LocalDecl>,
    /// The local states sharing this layer's history stack (04 §4).
    pub history: Option<Vec<Rc<str>>>,
    pub derived: Vec<DerivedDecl>,
    /// `data.binding` entries, in entry order.
    pub sources: Vec<SourceDecl>,
    pub events: Vec<EventId>,
    /// Each declared name's first declaration, in the order a lookup tries
    /// them; built once the program's layers are final.
    names: WordMap<Rc<str>, Declared>,
}

#[cfg(test)]
std::thread_local! {
    static DECLARATIONS_VISITED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Where a layer declares a name: an index into that list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Declared {
    Param(usize),
    Local(usize),
    Derived(usize),
    Source(usize),
}

impl Layer {
    pub fn has_declarations(&self) -> bool {
        !self.params.is_empty()
            || !self.locals.is_empty()
            || !self.derived.is_empty()
            || !self.sources.is_empty()
    }

    /// The first declaration of `name`: a parameter before a local state,
    /// a derived state and a data source, each list in order.
    pub fn declared(&self, name: &str) -> Option<Declared> {
        #[cfg(test)]
        DECLARATIONS_VISITED.with(|visited| visited.set(visited.get() + 1));
        self.names.get(name).copied()
    }

    /// How many declarations lookups visited since the last call.
    #[cfg(test)]
    pub(crate) fn take_declarations_visited() -> usize {
        DECLARATIONS_VISITED.with(|visited| visited.replace(0))
    }

    fn index_names(&mut self) {
        let mut names = WordMap::default();
        let params = self.params.iter().map(|d| &d.name).enumerate().map(|(i, n)| (n, Declared::Param(i)));
        let locals = self.locals.iter().map(|d| &d.name).enumerate().map(|(i, n)| (n, Declared::Local(i)));
        let derived =
            self.derived.iter().map(|d| &d.name).enumerate().map(|(i, n)| (n, Declared::Derived(i)));
        let sources = self.sources.iter().map(|d| &d.name).enumerate().map(|(i, n)| (n, Declared::Source(i)));
        for (name, declared) in params.chain(locals).chain(derived).chain(sources) {
            names.entry(name.clone()).or_insert(declared);
        }
        self.names = names;
    }
}

/// How `structure.each` keys items when no `key` is written (03 §8.3),
/// from the static element type the checker gives the source.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DefaultKey {
    /// The `key f` field of a named element type.
    Field(Rc<str>),
    /// The item itself (scalars and symbols), or the map key for a map.
    Item,
    /// The static element type gives no default key (an `any` source, or
    /// a check error): each item is keyed by what it holds at runtime.
    Dynamic,
}

/// A `structure.each` line (03 §8).
#[derive(Debug, Clone)]
pub struct Repeat {
    pub source: Value,
    pub item: Rc<str>,
    pub index: Option<Rc<str>>,
    pub key: Option<Value>,
    pub default_key: DefaultKey,
    /// The source is an lvalue path (`$x`, `$x.f`…) that a key rename can
    /// follow (07 §9 item 5).
    pub source_path: Option<Vec<Rc<str>>>,
}

#[derive(Debug, Clone)]
pub struct Def {
    pub id: DefId,
    pub file: FileId,
    pub name: Rc<str>,
    pub parent: Option<DefId>,
    pub children: Vec<DefId>,
    /// The thing's path inside its file: `card/header/title`.
    pub path: Rc<str>,
    /// The template name written in `structure.instance`.
    pub instance: Option<Rc<str>>,
    /// The template root this thing instantiates.
    pub instance_of: Option<DefId>,
    /// `structure.template: true` on a template file's root.
    pub template_root: bool,
    /// Argument lines, by parameter name.
    pub arguments: Vec<(Rc<str>, Value)>,
    pub layer: Layer,
    pub repeat: Option<Repeat>,
    /// `structure.slot` / `structure.slot.placeholder`.
    pub placeholder: Option<Rc<str>>,
    /// `structure.slot.fill`.
    pub fill: Option<Rc<str>>,
    /// A root's `structure.example` (03 §6), in the order written; only
    /// the canvas reads them.
    pub examples: Vec<Example>,
    /// The leaves its things take a value for from a line, a spread or the
    /// engine, with its layer and its template root's.
    pub leaves: LeafSources,
}

/// One of a root's examples (03 §6, 08 §9.2 `desen::Example`). The record
/// form is one example without a name whose arguments are the record.
#[derive(Debug, Clone)]
pub struct Example {
    pub name: Option<Rc<str>>,
    pub arguments: Option<Value>,
    pub states: Option<Value>,
    pub forced: Option<Value>,
}

/// The examples a `structure.example` value holds: none for an empty list.
/// The checker has typed the line; a line it found an error in never
/// reaches here (08 §11.1 item 1).
fn examples(value: &Value) -> Vec<Example> {
    let Some(items) = list_items(value) else {
        return vec![Example { name: None, arguments: Some(value.clone()), states: None, forced: None }];
    };
    items
        .iter()
        .filter_map(record_entries)
        .map(|fields| {
            let get = |name: &str| fields.iter().find(|(k, _)| &**k == name).map(|(_, v)| v.clone());
            Example {
                name: match get("name") {
                    Some(Value::Symbol(name)) => Some(name),
                    _ => None,
                },
                arguments: get("arguments"),
                states: get("states"),
                forced: get("forced"),
            }
        })
        .collect()
}

#[derive(Debug, Clone)]
pub struct EventDecl {
    pub def: DefId,
    pub name: Rc<str>,
    pub payload: Option<Type>,
}

/// A variable collection (04 §7).
#[derive(Debug, Clone)]
pub struct VariableCollection {
    pub ty: Type,
    pub axis: Option<(Rc<str>, Vec<Rc<str>>)>,
    /// Entry name → its single value, or its per-mode values.
    pub entries: BTreeMap<Rc<str>, VariableValue>,
}

#[derive(Debug, Clone)]
pub enum VariableValue {
    Single(Value),
    Modes(Vec<(Rc<str>, Value)>),
}

#[derive(Debug)]
pub struct Program {
    pub owner: Rc<str>,
    pub name: Rc<str>,
    pub files: Vec<FileDef>,
    pub defs: Vec<Def>,
    pub events: Vec<EventDecl>,
    pub types: ProgramTypes,
    assets: assets::Bindings,
    pub entry: Option<DefId>,
    /// Every independent page root, by its canonical source identity.
    pub roots: BTreeMap<Rc<str>, DefId>,
    pub screens: BTreeMap<Rc<str>, DefId>,
    pub templates: BTreeMap<Rc<str>, DefId>,
    pub variables: BTreeMap<Rc<str>, VariableCollection>,
    /// Each dependency's own collections, by alias path (04 §7.1 item 2).
    pub vendored_variables: BTreeMap<Rc<str>, BTreeMap<Rc<str>, VariableCollection>>,
    /// The contract's data members, by name.
    pub data: BTreeMap<Rc<str>, DataMember>,
    /// Each sample's options, by member name (04 §9).
    pub samples: BTreeMap<Rc<str>, Vec<(Rc<str>, Value)>>,
    /// Some line is an `events.listen.*` key.
    pub listens: bool,
    fragments: BTreeMap<Rc<str>, Rc<library::Code>>,
    uncached_expression_types: BTreeMap<Rc<str>, ProgramTypes>,
    names: names::NameCache,
    /// The checker's facts about the package's expression nodes.
    statics: Statics,
}

/// About how many heap bytes a shared text holds, if `seen` has not
/// counted it yet.
fn text_bytes(text: &Rc<str>, seen: &mut WordSet<usize>, count: Count) -> usize {
    count.text(text, seen)
}

fn optional_text_bytes(text: &Option<Rc<str>>, seen: &mut WordSet<usize>, count: Count) -> usize {
    text.as_ref().map_or(0, |text| text_bytes(text, seen, count))
}

fn optional_value_bytes(value: &Option<Value>, seen: &mut WordSet<usize>, count: Count) -> usize {
    value.as_ref().map_or(0, |value| value.bytes(seen, count))
}

/// A list of named values: its buffer, names and values.
fn entries_bytes(entries: &Vec<(Rc<str>, Value)>, seen: &mut WordSet<usize>, count: Count) -> usize {
    entries.capacity() * size_of::<(Rc<str>, Value)>()
        + entries
            .iter()
            .map(|(name, value)| text_bytes(name, seen, count) + value.bytes(seen, count))
            .sum::<usize>()
}

impl VariableCollection {
    fn heap_bytes(&self, seen: &mut WordSet<usize>, count: Count) -> usize {
        let VariableCollection { ty, axis, entries } = self;
        let mut total = ty.heap_bytes(seen, count);
        if let Some((name, modes)) = axis {
            total += text_bytes(name, seen, count) + modes.capacity() * size_of::<Rc<str>>();
            for mode in modes {
                total += text_bytes(mode, seen, count);
            }
        }
        total += count.map(entries.len(), size_of::<Rc<str>>(), size_of::<VariableValue>());
        for (name, value) in entries {
            total += text_bytes(name, seen, count);
            total += match value {
                VariableValue::Single(value) => value.bytes(seen, count),
                VariableValue::Modes(modes) => entries_bytes(modes, seen, count),
            };
        }
        total
    }
}

impl Def {
    fn heap_bytes(&self, seen: &mut WordSet<usize>, count: Count) -> usize {
        let Def {
            id: _,
            file: _,
            name,
            parent: _,
            children,
            path,
            instance,
            instance_of: _,
            template_root: _,
            arguments,
            layer,
            repeat,
            placeholder,
            fill,
            examples,
            leaves,
        } = self;
        let mut total = text_bytes(name, seen, count)
            + text_bytes(path, seen, count)
            + optional_text_bytes(instance, seen, count)
            + optional_text_bytes(placeholder, seen, count)
            + optional_text_bytes(fill, seen, count)
            + children.capacity() * size_of::<DefId>()
            + entries_bytes(arguments, seen, count)
            + layer.heap_bytes(seen, count)
            + examples.capacity() * size_of::<Example>()
            + leaves.heap_bytes(seen, count);
        if let Some(Repeat { source, item, index, key, default_key, source_path }) = repeat {
            total += source.bytes(seen, count)
                + text_bytes(item, seen, count)
                + optional_text_bytes(index, seen, count)
                + optional_value_bytes(key, seen, count);
            if let DefaultKey::Field(field) = default_key {
                total += text_bytes(field, seen, count);
            }
            if let Some(path) = source_path {
                total += path.capacity() * size_of::<Rc<str>>();
                for step in path {
                    total += text_bytes(step, seen, count);
                }
            }
        }
        for Example { name, arguments, states, forced } in examples {
            total += optional_text_bytes(name, seen, count)
                + optional_value_bytes(arguments, seen, count)
                + optional_value_bytes(states, seen, count)
                + optional_value_bytes(forced, seen, count);
        }
        total
    }
}

impl Layer {
    fn heap_bytes(&self, seen: &mut WordSet<usize>, count: Count) -> usize {
        let Layer {
            props,
            spread,
            mounted,
            handlers,
            params,
            locals,
            history,
            derived,
            sources,
            events,
            names,
        } = self;
        let mut total = props.heap_bytes(seen, count)
            + handlers.capacity() * size_of::<HandlerLine>()
            + params.capacity() * size_of::<ParamDecl>()
            + locals.capacity() * size_of::<LocalDecl>()
            + derived.capacity() * size_of::<DerivedDecl>()
            + sources.capacity() * size_of::<SourceDecl>()
            + events.capacity() * size_of::<EventId>()
            + count.table(names.capacity(), size_of::<(Rc<str>, Declared)>())
            + optional_value_bytes(spread, seen, count)
            + optional_value_bytes(mounted, seen, count);
        for HandlerLine { key, value, kind } in handlers {
            total += text_bytes(key, seen, count) + value.bytes(seen, count) + kind.heap_bytes(seen, count);
        }
        for ParamDecl { name, ty, bind: _, default, range: _ } in params {
            total += text_bytes(name, seen, count)
                + ty.heap_bytes(seen, count)
                + optional_value_bytes(default, seen, count);
        }
        for LocalDecl { name, ty, default, persist } in locals {
            total += text_bytes(name, seen, count)
                + ty.heap_bytes(seen, count)
                + optional_value_bytes(default, seen, count)
                + optional_text_bytes(persist, seen, count);
        }
        if let Some(names) = history {
            total += names.capacity() * size_of::<Rc<str>>();
            for name in names {
                total += text_bytes(name, seen, count);
            }
        }
        for DerivedDecl { name, ty, value } in derived {
            total += text_bytes(name, seen, count)
                + ty.as_ref().map_or(0, |ty| ty.heap_bytes(seen, count))
                + value.bytes(seen, count);
        }
        for SourceDecl { name, member, args, unloaded: _ } in sources {
            total += text_bytes(name, seen, count)
                + optional_text_bytes(member, seen, count)
                + entries_bytes(args, seen, count);
        }
        for name in names.keys() {
            total += text_bytes(name, seen, count);
        }
        total
    }
}

impl HandlerKind {
    fn heap_bytes(&self, seen: &mut WordSet<usize>, count: Count) -> usize {
        match self {
            HandlerKind::Event { path: _, filters } => entries_bytes(filters, seen, count),
            HandlerKind::On { name, event: _ } => text_bytes(name, seen, count),
            HandlerKind::Capture(target) => target.heap_bytes(seen, count),
            HandlerKind::Listen { thing, target } => {
                text_bytes(thing, seen, count) + target.heap_bytes(seen, count)
            }
            HandlerKind::When { test, changes: _ } => test.bytes(seen, count),
            HandlerKind::Handle { path: _, name } => text_bytes(name, seen, count),
        }
    }
}

impl CaptureTarget {
    fn heap_bytes(&self, seen: &mut WordSet<usize>, count: Count) -> usize {
        match self {
            CaptureTarget::Event { path: _, filters } => entries_bytes(filters, seen, count),
            CaptureTarget::Custom { name, event: _ } => text_bytes(name, seen, count),
        }
    }
}

/// Why a package cannot run at all.
#[derive(Debug, Clone, PartialEq)]
pub enum CompileError {
    /// The manifest's `entry` does not name a screen (D6106 is the check).
    NoEntry,
    /// The package uses constructs this engine build does not implement:
    /// an R7403 at each use.
    Unimplemented(Vec<Diagnostic>),
}

impl Program {
    /// Lowers a package document. A construct this engine build does not
    /// implement or a missing entry screen stops it.
    pub fn new(package: &Package) -> Result<Program, CompileError> {
        let typing = crate::check::type_package(package);
        let unimplemented = support::unimplemented_with_statics(package, Some(typing.statics()));
        if !unimplemented.is_empty() {
            return Err(CompileError::Unimplemented(unimplemented));
        }
        let mut program = Program::lower(package, &[]);
        if program.entry.is_none() {
            return Err(CompileError::NoEntry);
        }
        program.finish_typed(typing, &[]);
        Ok(program)
    }

    /// Lowers the folders validated by the engine loader. The same native
    /// dependency lowering is used for canvas and running programs.
    pub(crate) fn with_dependencies(
        package: &Package,
        dependencies: &[(String, Package)],
        context: &crate::check::Context,
    ) -> Result<Program, CompileError> {
        Self::with_source_entry(package, dependencies, context, None)
    }

    pub(crate) fn with_source_entry(
        package: &Package,
        dependencies: &[(String, Package)],
        context: &crate::check::Context,
        entry: Option<&str>,
    ) -> Result<Program, CompileError> {
        let typing = crate::check::type_package_in(package, context);
        let mut unsupported = support::unimplemented_resolved(package, Some(typing.statics()), true);
        for (alias, dependency) in dependencies {
            let statics = context.at_path(alias).map_or_else(
                || crate::check::type_package(dependency),
                |context| crate::check::type_package_in(dependency, context),
            );
            unsupported.extend(
                support::unimplemented_resolved(dependency, Some(statics.statics()), true).into_iter().map(
                    |mut diagnostic| {
                        let prefix = folder(alias);
                        if !diagnostic.file.is_empty() {
                            diagnostic.file = format!("{prefix}{}", diagnostic.file);
                        }
                        diagnostic.identity =
                            diagnostic.identity.map(|identity| format!("{prefix}{identity}"));
                        diagnostic
                    },
                ),
            );
        }
        crate::diag::sort_and_dedup(&mut unsupported);
        if !unsupported.is_empty() {
            return Err(CompileError::Unimplemented(unsupported));
        }
        let mut program = Program::lower_in(package, dependencies, Some(context));
        if let Some(entry) = entry {
            program.entry = program.screens.get(entry).or_else(|| program.templates.get(entry)).copied();
        }
        if program.entry.is_none() {
            return Err(CompileError::NoEntry);
        }
        program.finish_typed_in(typing, dependencies, Some(context));
        Ok(program)
    }

    /// Shared native faulty-document compilation for a live source.
    /// The mutable runtime decides behavior; this program has no canvas mode.
    pub(crate) fn for_document_source(
        package: &Package,
        dependencies: &[(String, Package)],
        context: &crate::check::Context,
        entry: Option<&str>,
        diagnostics: &[Diagnostic],
    ) -> Result<Program, CompileError> {
        let sanitized = faulty::sanitize(package, diagnostics);
        let mut program = Program::lower_in(&sanitized, dependencies, Some(context));
        program.finish_typed_in(
            crate::check::type_package_in(&sanitized, context),
            dependencies,
            Some(context),
        );
        program.empty_broken_instances();
        if let Some(entry) = entry {
            program.entry = program.screens.get(entry).or_else(|| program.templates.get(entry)).copied();
        }
        if program.entry.is_none() {
            return Err(CompileError::NoEntry);
        }
        Ok(program)
    }

    /// Lowers a package document for the canvas (08 §9.1): whatever this
    /// engine build does not run, since the canvas runs no handler, and
    /// without an entry screen. `package` is compiled as 08 §11.1 says
    /// (`faulty`): an instance whose template is not found, or that lacks a
    /// required argument whose type has no zero value, is an empty thing.
    /// Instances open the templates of the package and of its dependencies,
    /// given with their documents by alias path: `ui`, and `ui/icons` for a
    /// dependency of `ui` (08 §9.1 item 2, 02 §6.2 item 1).
    pub fn for_canvas(package: &Package, dependencies: &[(String, Package)]) -> Program {
        let mut program = Program::lower(package, dependencies);
        program.finish(package, dependencies);
        program.empty_broken_instances();
        program
    }

    pub(crate) fn for_canvas_in(
        package: &Package,
        dependencies: &[(String, Package)],
        context: &crate::check::Context,
    ) -> Program {
        let mut program = Program::lower_in(package, dependencies, Some(context));
        program.finish_typed_in(crate::check::type_package_in(package, context), dependencies, Some(context));
        program.empty_broken_instances();
        program
    }

    /// Compiles the exact nodes of a successful check using its static facts.
    pub(crate) fn for_checked_canvas(
        checked: &crate::check::Checked,
        dependencies: &[(String, Package)],
        context: &crate::check::Context,
    ) -> Program {
        let mut program = Program::lower_in(&checked.normal, dependencies, Some(context));
        program.finish_typed_in(checked.typing.clone(), dependencies, Some(context));
        program.empty_broken_instances();
        program
    }

    /// The program of a package's files: definitions, names and types.
    fn lower(package: &Package, dependencies: &[(String, Package)]) -> Program {
        Self::lower_in(package, dependencies, None)
    }

    fn lower_in(
        package: &Package,
        dependencies: &[(String, Package)],
        context: Option<&crate::check::Context>,
    ) -> Program {
        let mut types = ProgramTypes::new(package);
        let mut builder = Builder {
            files: Vec::new(),
            defs: Vec::new(),
            events: Vec::new(),
            package: None,
            origins: Vec::new(),
        };
        let mut screens = BTreeMap::new();
        let mut templates = BTreeMap::new();
        let mut roots = BTreeMap::new();
        for (path, tree) in package.source_trees() {
            let Some(thing) = tree.root() else { continue };
            let kind = if path.starts_with("templates/") { FileKind::Template } else { root_kind(tree) };
            let root = builder.file(&path, kind, tree);
            roots.insert(Rc::from(format!("{path}#{}", thing.name)), root);
            match kind {
                FileKind::Screen => {
                    screens.insert(Rc::from(thing.name.as_str()), root);
                }
                FileKind::Template => {
                    templates.insert(Rc::from(thing.name.as_str()), root);
                }
                FileKind::Ordinary => {}
            }
        }
        // A dependency's templates are `alias::name` (02 §6.3); their names
        // and types are the dependency's own.
        let mut vendored_variables = BTreeMap::new();
        let mut fragments = BTreeMap::new();
        let mut uncached_expression_types = BTreeMap::new();
        for (alias, dependency) in dependencies {
            let alias: Rc<str> = Rc::from(alias.as_str());
            if let Some((digest, source_context)) =
                context.and_then(|context| Some((context.source_digest(&alias)?, context.at_path(&alias)?)))
            {
                let code = library::acquire(dependency, digest, source_context, || {
                    ProgramTypes::for_source(dependency, dependencies, &alias)
                });
                for (name, root) in code.bind(&mut builder, &alias) {
                    templates.insert(Rc::from(format!("{alias}::{name}")), root);
                }
                types.add_dependency(&alias, dependency);
                vendored_variables.insert(alias.clone(), code.variables.clone());
                fragments.insert(alias, code);
                continue;
            }
            uncached_expression_types
                .insert(alias.clone(), ProgramTypes::for_source(dependency, dependencies, &alias));
            builder.package = Some(alias.clone());
            let first = builder.defs.len();
            for (template, tree) in dependency.templates() {
                let Some(thing) = tree.root() else { continue };
                let name = &thing.name;
                let path = format!("{}templates/{template}.dsn", folder(&alias));
                let root = builder.file(&path, FileKind::Template, tree);
                templates.insert(Rc::from(format!("{alias}::{name}").as_str()), root);
            }
            for def in builder.defs.iter_mut().skip(first) {
                types::qualify_layer(&mut def.layer, &alias);
            }
            types.add_dependency(&alias, dependency);
            vendored_variables.insert(alias, variables(dependency));
        }
        for (alias, collections) in &mut vendored_variables {
            for collection in collections.values_mut() {
                collection.ty = types::qualify(&collection.ty, alias);
            }
        }
        let Builder { files, mut defs, events, origins, .. } = builder;
        for def in &mut defs {
            let package = files.get(def.file.0 as usize).and_then(|f| f.package.clone());
            def.instance_of = def.instance.as_ref().and_then(|name| {
                // In a dependency's file a bare name is its own template and
                // `a::x` its own dependency's.
                let key = match &package {
                    Some(scope) if name.contains("::") => Rc::from(format!("{scope}/{name}").as_str()),
                    Some(scope) => Rc::from(format!("{scope}::{name}").as_str()),
                    None => name.clone(),
                };
                templates.get(&key).copied()
            });
        }
        #[cfg(test)]
        RUNTIME_CODE_WORK.with(|work| {
            let (compilations, definitions) = work.get();
            work.set((compilations + 1, definitions + defs.len()));
        });
        let sources: Vec<LeafSources> = defs
            .iter()
            .map(|def| {
                let template = def.instance_of.and_then(|t| defs.get(t.0 as usize)).map(|t| &t.layer);
                let origin = origins.get(def.id.0 as usize).copied().flatten();
                let inherited =
                    def.instance_of.and_then(|template| origins.get(template.0 as usize).copied().flatten());
                let code = files
                    .get(def.file.0 as usize)
                    .and_then(|file| file.package.as_ref())
                    .and_then(|alias| fragments.get(alias));
                match (origin, code) {
                    (Some((_, index)), Some(code)) if template.is_none() || inherited.is_some() => {
                        code.sources(index, inherited, &def.layer, template)
                    }
                    _ => LeafSources::new(&def.layer, template),
                }
            })
            .collect();
        for (def, leaves) in defs.iter_mut().zip(sources) {
            def.leaves = leaves;
        }
        let entry =
            package.manifest.options.iter().find(|(k, _)| k == "entry").and_then(|(_, m)| match &m.value {
                Value::Symbol(name) | Value::Text(name) => screens.get(name).copied(),
                _ => None,
            });
        let listens = defs
            .iter()
            .any(|d| d.layer.handlers.iter().any(|h| matches!(h.kind, HandlerKind::Listen { .. })));
        Program {
            owner: Rc::from(package.manifest.owner.as_str()),
            name: Rc::from(package.manifest.name.as_str()),
            files,
            defs,
            events,
            types,
            assets: assets::Bindings::new(package, dependencies, context),
            entry,
            roots,
            screens,
            templates,
            variables: variables(package),
            vendored_variables,
            data: data_members(package),
            samples: samples(package),
            listens,
            fragments,
            uncached_expression_types,
            names: names::NameCache::default(),
            statics: Statics::default(),
        }
    }

    /// Expression syntax and cached static facts use names relative to
    /// their actual defining file. Bound cell/argument conversions keep
    /// using the Program's separately qualified global types.
    pub(crate) fn asset_types(&self, definition: Option<DefId>) -> assets::AssetTypes<'_> {
        let scope = definition
            .and_then(|def| self.def(def))
            .and_then(|def| self.file(def.file))
            .and_then(|file| file.package.as_deref())
            .unwrap_or("");
        assets::AssetTypes { types: &self.types, bindings: &self.assets, scope }
    }

    pub(crate) fn persistent_asset_reference(
        &self,
        asset: &crate::value::AssetRef,
    ) -> Option<crate::value::AssetReference> {
        self.assets.persistent_reference(asset)
    }

    pub(crate) fn qualified_asset(
        &self,
        definition: Option<DefId>,
        reference: &str,
    ) -> Option<crate::value::AssetRef> {
        let scope = definition
            .and_then(|def| self.def(def))
            .and_then(|def| self.file(def.file))
            .and_then(|file| file.package.as_deref())
            .unwrap_or("");
        self.assets.qualified(scope, reference)
    }

    pub(crate) fn expression_types(&self, definition: DefId) -> &dyn crate::types::TypeEnv {
        let source = self
            .def(definition)
            .and_then(|def| self.files.get(def.file.0 as usize))
            .and_then(|file| file.package.as_ref());
        if let Some(source) = source {
            if let Some(code) = self.fragments.get(source) {
                return &code.expression_types;
            }
            if let Some(types) = self.uncached_expression_types.get(source) {
                return types;
            }
        }
        &self.types
    }

    /// Static name resolution and what depends on the checker's typing:
    /// the package's own, and each dependency's for its templates.
    fn finish(&mut self, package: &Package, dependencies: &[(String, Package)]) {
        self.finish_typed(crate::check::type_package(package), dependencies);
    }

    fn finish_typed(&mut self, typing: crate::check::Typing, dependencies: &[(String, Package)]) {
        self.finish_typed_in(typing, dependencies, None);
    }

    fn finish_typed_in(
        &mut self,
        typing: crate::check::Typing,
        dependencies: &[(String, Package)],
        context: Option<&crate::check::Context>,
    ) {
        for def in &mut self.defs {
            def.layer.index_names();
        }
        self.names = names::NameCache::build(self);
        self.resolve_events();
        self.resolve_parameter_types(&typing, None);
        self.resolve_default_keys(&typing, None);
        self.resolve_conditions(&typing, None);
        let mut statics = typing.into_statics();
        for (alias, dependency) in dependencies {
            let typing =
                self.fragments.get(alias.as_str()).map(|code| code.typing.clone()).unwrap_or_else(|| {
                    context.and_then(|context| context.at_path(alias)).map_or_else(
                        || crate::check::type_package(dependency),
                        |context| crate::check::type_package_in(dependency, context),
                    )
                });
            self.resolve_parameter_types(&typing, Some(alias));
            self.resolve_default_keys(&typing, Some(alias));
            self.resolve_conditions(&typing, Some(alias));
            statics.extend(typing.into_statics());
        }
        self.statics = statics;
    }

    /// About how many heap bytes the program holds, each shared part once
    /// across the calls that share `seen`: every field, so a new one is
    /// not left out unweighed.
    pub(crate) fn heap_bytes(&self, seen: &mut WordSet<usize>, count: Count) -> usize {
        let Program {
            owner,
            name,
            files,
            defs,
            events,
            types,
            assets,
            entry: _,
            roots,
            screens,
            templates,
            variables,
            vendored_variables,
            data,
            samples,
            listens: _,
            fragments,
            uncached_expression_types,
            names,
            statics,
        } = self;
        let key = size_of::<Rc<str>>();
        let mut total = text_bytes(owner, seen, count)
            + text_bytes(name, seen, count)
            + files.capacity() * size_of::<FileDef>()
            + defs.capacity() * size_of::<Def>()
            + events.capacity() * size_of::<EventDecl>()
            + types.heap_bytes(seen, count)
            + assets.heap_bytes(seen, count)
            + names.heap_bytes(seen, count)
            + statics.heap_bytes(seen, count);
        for file in files {
            total += text_bytes(&file.path, seen, count) + optional_text_bytes(&file.package, seen, count);
        }
        for event in events {
            total += text_bytes(&event.name, seen, count)
                + event.payload.as_ref().map_or(0, |ty| ty.heap_bytes(seen, count));
        }
        for map in [roots, screens, templates] {
            total += count.map(map.len(), key, size_of::<DefId>());
            for key in map.keys() {
                total += text_bytes(key, seen, count);
            }
        }
        total += count.map(uncached_expression_types.len(), key, size_of::<ProgramTypes>());
        for (alias, types) in uncached_expression_types {
            total += text_bytes(alias, seen, count) + types.heap_bytes(seen, count);
        }
        total += count.map(fragments.len(), key, size_of::<Rc<library::Code>>());
        for (alias, code) in fragments {
            total += text_bytes(alias, seen, count) + library::Code::heap_bytes(code, seen, count);
        }
        total += count.map(variables.len(), key, size_of::<VariableCollection>());
        for (name, collection) in variables {
            total += text_bytes(name, seen, count) + collection.heap_bytes(seen, count);
        }
        total += count.map(vendored_variables.len(), key, size_of::<BTreeMap<Rc<str>, VariableCollection>>());
        for (alias, collections) in vendored_variables {
            total += text_bytes(alias, seen, count)
                + count.map(collections.len(), key, size_of::<VariableCollection>());
            for (name, collection) in collections {
                total += text_bytes(name, seen, count) + collection.heap_bytes(seen, count);
            }
        }
        total += count.map(data.len(), key, size_of::<DataMember>());
        for (name, member) in data {
            total += text_bytes(name, seen, count)
                + member.params.capacity() * size_of::<(Rc<str>, Type)>()
                + member.result.heap_bytes(seen, count);
            for (param, ty) in &member.params {
                total += text_bytes(param, seen, count) + ty.heap_bytes(seen, count);
            }
        }
        total += count.map(samples.len(), key, size_of::<Vec<(Rc<str>, Value)>>());
        for (name, options) in samples {
            total += text_bytes(name, seen, count) + entries_bytes(options, seen, count);
        }
        for def in defs {
            total += def.heap_bytes(seen, count);
        }
        total
    }

    /// The mode axes the package's and its dependencies' collections
    /// declare (04 §7.3 item 2).
    pub fn axes(&self) -> Vec<Rc<str>> {
        let mut axes: Vec<Rc<str>> = Vec::new();
        let all = self.variables.values().chain(self.vendored_variables.values().flat_map(|c| c.values()));
        for axis in all.filter_map(|c| c.axis.as_ref().map(|(axis, _)| axis.clone())) {
            if !axes.contains(&axis) {
                axes.push(axis);
            }
        }
        axes
    }

    /// The collections a def's `var()`s read: its package's own (04 §7.1
    /// item 2).
    pub fn variables_of(&self, def: DefId) -> &BTreeMap<Rc<str>, VariableCollection> {
        let package = self.def(def).and_then(|d| self.file(d.file)).and_then(|f| f.package.as_ref());
        match package.and_then(|alias| self.vendored_variables.get(alias)) {
            Some(collections) => collections,
            None => &self.variables,
        }
    }

    /// The document identity of the thing that defines a def (08 §6.1): a
    /// vendored file has only its path.
    pub fn source_identity(&self, id: DefId) -> String {
        match self.def(id).and_then(|d| self.file(d.file)) {
            Some(file) if file.package.is_some() => file.path.to_string(),
            _ => self.identity(id),
        }
    }

    /// The path the checker's typing of a def's own package knows its file
    /// by: a dependency's files are inside its folder.
    fn typing_identity(&self, def: &Def, package: Option<&str>) -> Option<String> {
        let file = self.file(def.file)?;
        if file.package.as_deref() != package {
            return None;
        }
        let path = match package {
            Some(scope) => file.path.strip_prefix(&folder(scope))?.to_string(),
            None => file.path.to_string(),
        };
        Some(format!("{path}#{}", def.path))
    }

    /// 08 §11.1 items 5 and 7: an instance whose template is not found, or
    /// that has no argument, no default and no zero value for a required
    /// parameter, is an empty thing: no lines and no children.
    fn empty_broken_instances(&mut self) {
        let mut broken = Vec::new();
        for def in &self.defs {
            if def.instance.is_none() {
                continue;
            }
            let missing = match def.instance_of.and_then(|t| self.def(t)) {
                None => true,
                Some(template) => template.layer.params.iter().any(|param| {
                    !param.ty.is_optional()
                        && param.default.is_none()
                        && !def.arguments.iter().any(|(name, _)| *name == param.name)
                        && crate::types::zero_value(&param.ty, &self.types).is_none()
                }),
            };
            if missing {
                broken.push(def.id);
            }
        }
        for id in broken {
            if let Some(def) = self.defs.get_mut(id.0 as usize) {
                def.instance_of = None;
                def.arguments.clear();
                def.layer = Layer::default();
                def.children.clear();
                def.repeat = None;
                def.leaves = LeafSources::default();
            }
        }
    }

    pub fn def(&self, id: DefId) -> Option<&Def> {
        self.defs.get(id.0 as usize)
    }

    pub fn file(&self, id: FileId) -> Option<&FileDef> {
        self.files.get(id.0 as usize)
    }

    pub fn event(&self, id: EventId) -> Option<&EventDecl> {
        self.events.get(id.0 as usize)
    }

    /// The template root a def instantiates, if it is an instance.
    pub fn template_of(&self, id: DefId) -> Option<&Def> {
        self.def(id).and_then(|d| d.instance_of).and_then(|t| self.def(t))
    }

    /// The file path of a def.
    pub fn file_path(&self, id: DefId) -> Rc<str> {
        self.def(id).and_then(|d| self.file(d.file)).map(|f| f.path.clone()).unwrap_or_else(|| Rc::from(""))
    }

    /// The document identity of a def: `pages/drafts.dsn#drafts/save`
    /// (08 §6.1).
    pub fn identity(&self, id: DefId) -> String {
        match self.def(id) {
            Some(def) => format!("{}#{}", self.file_path(id), def.path),
            None => String::new(),
        }
    }

    /// Execution identities follow definitions, not their authoring page.
    /// Moving a screen between pages leaves its mounted state addressable.
    pub fn runtime_identity(&self, id: DefId) -> String {
        let Some(def) = self.def(id) else { return String::new() };
        let Some(file) = self.file(def.file) else { return String::new() };
        let Some(root) = self.def(file.root) else { return String::new() };
        let category = match file.kind {
            FileKind::Screen => "screens",
            FileKind::Template => "templates",
            FileKind::Ordinary => return self.identity(id),
        };
        format!("{category}/{}.dsn#{}", root.name, def.path)
    }

    /// Resolves `@name` from a line whose site is `site` (05 §6.3).
    pub fn resolve_name(&self, site: DefId, name: &str) -> Option<NamePath> {
        self.names.resolve(self, site, name)
    }

    /// What the checker's static types say about an expression node of
    /// the package (`eval::statics`).
    pub fn statics(&self, node: &Node) -> Option<&NodeStatics> {
        self.statics.get(node)
    }

    pub fn type_env(&self) -> &dyn TypeEnv {
        &self.types
    }

    /// 06 §4.8 resolution for every `events.on.N` and `events.capture.N`.
    fn resolve_events(&mut self) {
        let mut updates = Vec::new();
        for def in &self.defs {
            for (i, line) in def.layer.handlers.iter().enumerate() {
                let resolved = match &line.kind {
                    HandlerKind::On { name, .. } => Some(self.resolve_event(def.id, name, true)),
                    HandlerKind::Capture(CaptureTarget::Custom { name, .. }) => {
                        Some(self.resolve_event(def.id, name, true))
                    }
                    HandlerKind::Listen { thing, target: CaptureTarget::Custom { name, .. } } => self
                        .names
                        .resolve(self, def.id, thing)
                        .map(|path| self.resolve_event(path.target, name, true)),
                    _ => None,
                };
                if let Some(event) = resolved {
                    updates.push((def.id, i, event));
                }
            }
        }
        for (def, i, event) in updates {
            let Some(line) = self.defs.get_mut(def.0 as usize).and_then(|d| d.layer.handlers.get_mut(i))
            else {
                continue;
            };
            match &mut line.kind {
                HandlerKind::On { event: slot, .. }
                | HandlerKind::Capture(CaptureTarget::Custom { event: slot, .. })
                | HandlerKind::Listen { target: CaptureTarget::Custom { event: slot, .. }, .. } => {
                    *slot = event
                }
                _ => {}
            }
        }
    }

    /// The declarations a def declares for `name`: its own `events.custom`,
    /// and for an instance its template's interface (06 §4.8 item 1).
    fn declared_at(&self, def: DefId, name: &str) -> Option<EventId> {
        let d = self.def(def)?;
        let own = d.layer.events.iter().copied().find(|e| self.event(*e).is_some_and(|x| &*x.name == name));
        own.or_else(|| {
            let template = self.template_of(def)?;
            template.layer.events.iter().copied().find(|e| self.event(*e).is_some_and(|x| &*x.name == name))
        })
    }

    /// Resolves the custom event `name` for a line of `site` (06 §4.8):
    /// the thing itself, then its lexical ancestors, then (for handler keys)
    /// exactly one declaration among its lexical descendants.
    pub fn resolve_event(&self, site: DefId, name: &str, handler: bool) -> Option<EventId> {
        let mut at = Some(site);
        while let Some(def) = at {
            if let Some(found) = self.declared_at(def, name) {
                return Some(found);
            }
            at = self.def(def).and_then(|d| d.parent);
        }
        if !handler {
            return None;
        }
        let mut found: Option<EventId> = None;
        let mut stack: Vec<DefId> = self.def(site).map(|d| d.children.clone()).unwrap_or_default();
        while let Some(def) = stack.pop() {
            if let Some(event) = self.declared_at(def, name) {
                match found {
                    Some(other) if other != event => return None,
                    _ => found = Some(event),
                }
            }
            if let Some(d) = self.def(def) {
                stack.extend(d.children.iter().copied());
            }
        }
        found
    }

    /// The checker's parse of each `logic.when` key's condition, in place
    /// of the program's own: the checker's facts are about its nodes.
    /// `things` holds each def's index in its file's tree.
    fn resolve_conditions(&mut self, typing: &Typing, package: Option<&str>) {
        let mut conditions = Vec::new();
        for def in &self.defs {
            let Some(identity) = self.typing_identity(def, package) else { continue };
            for (i, line) in def.layer.handlers.iter().enumerate() {
                if let HandlerKind::When { .. } = &line.kind
                    && let Some(condition) = typing.condition(&identity, &line.key)
                {
                    conditions.push((def.id, i, condition.clone()));
                }
            }
        }
        for (def, i, condition) in conditions {
            let line = self.defs.get_mut(def.0 as usize).and_then(|d| d.layer.handlers.get_mut(i));
            if let Some(HandlerLine { kind: HandlerKind::When { test, .. }, .. }) = line {
                *test = condition;
            }
        }
    }

    /// The default key of every `structure.each` from the checker's element
    /// type of its source (03 §8.3 item 1, 05 §3.3 item 4). `things` holds
    /// each def's index in its file's tree.
    fn resolve_parameter_types(&mut self, typing: &Typing, package: Option<&str>) {
        let mut types = Vec::new();
        for def in &self.defs {
            let Some(identity) = self.typing_identity(def, package) else { continue };
            for (index, parameter) in def.layer.params.iter().enumerate() {
                if let Some(ty) = typing.parameter_type(&identity, &parameter.name) {
                    let ty = package.map_or_else(|| ty.clone(), |scope| types::qualify(ty, &Rc::from(scope)));
                    types.push((def.id, index, ty));
                }
            }
        }
        for (def, index, ty) in types {
            if let Some(parameter) =
                self.defs.get_mut(def.0 as usize).and_then(|def| def.layer.params.get_mut(index))
            {
                parameter.ty = ty;
            }
        }
    }

    fn resolve_default_keys(&mut self, typing: &Typing, package: Option<&str>) {
        let mut keys = Vec::new();
        for def in &self.defs {
            let Some(identity) = self.typing_identity(def, package) else { continue };
            if def.repeat.is_some() {
                let key = match typing.each_key(&identity) {
                    Some(EachKey::Field(field)) => DefaultKey::Field(field.clone()),
                    Some(EachKey::Item) => DefaultKey::Item,
                    Some(EachKey::None) | None => DefaultKey::Dynamic,
                };
                keys.push((def.id, key));
            }
        }
        for (def, key) in keys {
            if let Some(repeat) = self.defs.get_mut(def.0 as usize).and_then(|d| d.repeat.as_mut()) {
                repeat.default_key = key;
            }
        }
    }
}

fn root_kind(tree: &ThingTree) -> FileKind {
    let marked = |key| {
        tree.root()
            .and_then(|root| root.property(key))
            .is_some_and(|member| matches!(member.value, Value::Boolean(true)))
    };
    if marked("structure.screen") { FileKind::Screen } else { FileKind::Ordinary }
}

struct Builder {
    files: Vec<FileDef>,
    defs: Vec<Def>,
    /// Each def's index in its file's tree.
    events: Vec<EventDecl>,
    /// The dependency whose files are being lowered.
    package: Option<Rc<str>>,
    origins: Vec<Option<library::Origin>>,
}

impl Builder {
    fn file(&mut self, path: &str, kind: FileKind, tree: &ThingTree) -> DefId {
        #[cfg(test)]
        FILE_CODE_WORK.with(|work| {
            let (files, defs) = work.get();
            work.set((files + 1, defs));
        });
        let file = FileId(self.files.len() as u32);
        let root = DefId(self.defs.len() as u32);
        self.files.push(FileDef { path: Rc::from(path), kind, root, package: self.package.clone() });
        // Things are visited in pre-order with an explicit stack so deep
        // documents cannot overflow; children are pushed reversed, so each
        // parent's `children` fills in source order.
        let mut stack: Vec<(ThingId, Option<DefId>, String)> = vec![(tree.root, None, String::new())];
        while let Some((id, parent, parent_path)) = stack.pop() {
            let Some(thing) = tree.get(id) else { continue };
            #[cfg(test)]
            FILE_CODE_WORK.with(|work| {
                let (files, defs) = work.get();
                work.set((files, defs + 1));
            });
            let def_id = DefId(self.defs.len() as u32);
            let path = if parent_path.is_empty() {
                thing.name.clone()
            } else {
                format!("{parent_path}/{}", thing.name)
            };
            let mut def = Def {
                id: def_id,
                file,
                name: Rc::from(thing.name.as_str()),
                parent,
                children: Vec::new(),
                path: Rc::from(path.as_str()),
                instance: None,
                instance_of: None,
                template_root: false,
                arguments: thing
                    .arguments
                    .iter()
                    .map(|(k, m)| (Rc::from(k.as_str()), m.value.clone()))
                    .collect(),
                layer: Layer::default(),
                repeat: None,
                placeholder: None,
                fill: None,
                examples: Vec::new(),
                leaves: LeafSources::default(),
            };
            let mut persist: Vec<(Rc<str>, Rc<str>)> = Vec::new();
            for (key, member) in &thing.properties {
                self.line(&mut def, key, &member.value, &mut persist);
            }
            for local in &mut def.layer.locals {
                local.persist = persist.iter().find(|(n, _)| *n == local.name).map(|(_, k)| k.clone());
            }
            if let Some(parent) = parent.and_then(|p| self.defs.get_mut(p.0 as usize)) {
                parent.children.push(def_id);
            }
            self.defs.push(def);
            self.origins.push(None);
            for child in thing.children.iter().rev() {
                stack.push((*child, Some(def_id), path.clone()));
            }
        }
        root
    }

    fn line(&mut self, def: &mut Def, key: &str, value: &Value, persist: &mut Vec<(Rc<str>, Rc<str>)>) {
        match key {
            "structure.template" => {
                def.template_root = matches!(value, Value::Boolean(true));
                return;
            }
            "structure.instance" => {
                // Linked to the template's root once every file is lowered.
                match value {
                    Value::Symbol(name) | Value::Text(name) => def.instance = Some(name.clone()),
                    Value::Expr(node) => {
                        if let Node::Qualified { package, name } = &**node {
                            def.instance = Some(Rc::from(format!("{package}::{name}").as_str()));
                        }
                    }
                    _ => {}
                }
                return;
            }
            "structure.each" => {
                def.repeat = repeat(value);
                return;
            }
            "structure.slot" | "structure.slot.placeholder" => {
                if let Value::Symbol(name) = value {
                    def.placeholder = Some(name.clone());
                }
                return;
            }
            "structure.slot.fill" => {
                if let Value::Symbol(name) = value {
                    def.fill = Some(name.clone());
                }
                return;
            }
            "structure.example" => {
                def.examples = examples(value);
                return;
            }
            "structure.parameters" => {
                def.layer.params = declaration_entries(value)
                    .iter()
                    .filter_map(|e| {
                        let param = lower_param(e.ty.as_ref()?, NameContext::Package).ok();
                        Some(ParamDecl {
                            name: e.name.clone(),
                            ty: param.as_ref().map_or(Type::Any, |p| p.ty.clone()),
                            bind: param.is_some_and(|p| p.bind),
                            default: e.value.clone(),
                            range: e.range.as_deref().and_then(crate::runtime::Range::parse),
                        })
                    })
                    .collect();
                return;
            }
            "state.local" => {
                def.layer.locals = declaration_entries(value)
                    .iter()
                    .map(|e| LocalDecl {
                        name: e.name.clone(),
                        ty: local_type(e),
                        default: e.value.clone(),
                        persist: None,
                    })
                    .collect();
                return;
            }
            "state.derived" => {
                def.layer.derived = declaration_entries(value)
                    .iter()
                    .filter_map(|e| {
                        Some(DerivedDecl {
                            name: e.name.clone(),
                            ty: e.ty.as_ref().and_then(|t| lower(t, NameContext::Package).ok()),
                            value: e.value.clone()?,
                        })
                    })
                    .collect();
                return;
            }
            "state.persistence" => {
                for e in declaration_entries(value) {
                    if let Some(k) = &e.key {
                        persist.push((e.name.clone(), k.clone()));
                    }
                }
                return;
            }
            "events.custom" => {
                if let Some(Node::EventDeclarations { entries }) = value.as_node() {
                    for entry in entries {
                        let payload =
                            entry.payload.as_ref().and_then(|p| lower(p, NameContext::Package).ok());
                        let id = EventId(self.events.len() as u32);
                        self.events.push(EventDecl { def: def.id, name: entry.name.clone(), payload });
                        def.layer.events.push(id);
                    }
                }
                return;
            }
            // Data sources run only on the canvas (`support`).
            "data.binding" => {
                def.layer.sources = declaration_entries(value).iter().map(source_decl).collect();
                return;
            }
            "state.history" => {
                def.layer.history = Some(declaration_entries(value).iter().map(|e| e.name.clone()).collect());
                return;
            }
            _ => {}
        }
        if let Some(kind) = handler_kind(key) {
            def.layer.handlers.push(HandlerLine { key: Rc::from(key), value: value.clone(), kind });
            return;
        }
        if key == "structure.spread" {
            def.layer.spread = Some(value.clone());
        }
        if key == "existence.mounted" {
            def.layer.mounted = Some(value.clone());
        }
        if let Some(line) = prop_line(key, value) {
            def.layer.props.push(line);
        }
    }
}

/// The vendored folder of a dependency by alias path, with its trailing
/// `/`: `ui/icons` is `packages/ui/packages/icons/` (02 §6.2 item 1).
fn folder(scope: &str) -> String {
    scope.split('/').map(|alias| format!("packages/{alias}/")).collect()
}

/// A `data.binding` entry (04 §5.1).
fn source_decl(entry: &DeclEntry) -> SourceDecl {
    let (member, args) = match entry.value.as_ref().and_then(Value::as_node) {
        Some(Node::MemberCall { member, args }) => (Some(member.clone()), args.clone()),
        _ => (None, Vec::new()),
    };
    let unloaded = entry.value.as_ref().is_none_or(crate::syntax::normal::has_hole);
    SourceDecl { name: entry.name.clone(), member, args, unloaded }
}

/// The contract's data members with their lowered types; a type that does
/// not lower is `any`.
fn data_members(package: &Package) -> BTreeMap<Rc<str>, DataMember> {
    let lowered = |ty: &Value| lower(ty, NameContext::Package).unwrap_or(Type::Any);
    package
        .contract
        .iter()
        .flat_map(|c| c.data.iter())
        .map(|m| {
            let params = m.params.iter().map(|p| (Rc::from(p.name.as_str()), lowered(&p.ty))).collect();
            (Rc::from(m.name.as_str()), DataMember { params, result: lowered(&m.result) })
        })
        .collect()
}

fn samples(package: &Package) -> BTreeMap<Rc<str>, Vec<(Rc<str>, Value)>> {
    package
        .samples
        .iter()
        .map(|(name, sample)| {
            let options =
                sample.options.iter().map(|(key, m)| (Rc::from(key.as_str()), m.value.clone())).collect();
            (Rc::from(name.as_str()), options)
        })
        .collect()
}

fn declaration_entries(value: &Value) -> &[DeclEntry] {
    match value.as_node() {
        Some(Node::Declarations { entries }) => entries,
        _ => &[],
    }
}

/// 04 §2.1 item 2: an untyped entry takes its scalar literal's type.
fn local_type(entry: &DeclEntry) -> Type {
    if let Some(ty) = &entry.ty {
        return lower(ty, NameContext::Package).unwrap_or(Type::Any);
    }
    match &entry.value {
        Some(Value::Number(_)) => Type::Number,
        Some(Value::Length { .. }) => Type::Length,
        Some(Value::Duration(_)) => Type::Duration,
        Some(Value::Angle(_)) => Type::Angle,
        Some(Value::Color(_)) => Type::Color,
        Some(Value::Text(_)) => Type::Text,
        Some(Value::Boolean(_)) => Type::Boolean,
        Some(Value::Flex(_)) => Type::Flex,
        // A missing type is a check error (D2411, D3104); `any` keeps the
        // runtime from rejecting values the check would have typed.
        _ => Type::Any,
    }
}

fn repeat(value: &Value) -> Option<Repeat> {
    let Some(Node::Repeat { source, item, index, key }) = value.as_node() else { return None };
    // 03 §8.2: no `as`, `as $item` and `as $item, $index` all name both.
    let (item, index) = match (item, index) {
        (None, _) => (Rc::from("item"), Some(Rc::from("index"))),
        (Some(i), None) if &**i == "item" => (i.clone(), Some(Rc::from("index"))),
        (Some(i), index) => (i.clone(), index.clone()),
    };
    Some(Repeat {
        source: source.clone(),
        item,
        index,
        key: key.clone(),
        default_key: DefaultKey::Item,
        source_path: lvalue_path(source),
    })
}

/// The `$x.f.g` form of a value, as names: `["x", "f", "g"]`.
fn lvalue_path(value: &Value) -> Option<Vec<Rc<str>>> {
    match value.as_node()? {
        Node::Var { name } => Some(vec![name.clone()]),
        Node::Member { target, name } => {
            let mut path = lvalue_path(target)?;
            path.push(name.clone());
            Some(path)
        }
        _ => None,
    }
}

/// Parses the arguments of a canonical key text (`k(a, b)`) as values.
fn key_arguments(text: &str) -> Option<Vec<Value>> {
    let parsed = crate::syntax::parse_expr(&format!("[{text}]")).ok()?;
    match parsed {
        Value::List(items) => Some(items.to_vec()),
        other => match other.as_node() {
            Some(Node::List { items }) => Some(items.clone()),
            _ => None,
        },
    }
}

/// An event key's filters: the written arguments, then the defaults of the
/// rest (06 §3.2 item 3).
fn filters(entry: &schema::SchemaEntry, args: &str) -> Vec<(Rc<str>, Value)> {
    let written = match args.strip_prefix('(').and_then(|a| a.strip_suffix(')')) {
        Some(inner) => key_arguments(inner).unwrap_or_default(),
        None => Vec::new(),
    };
    entry
        .arguments
        .iter()
        .enumerate()
        .map(|(i, arg)| {
            let value = written
                .get(i)
                .cloned()
                .unwrap_or_else(|| crate::syntax::parse_expr(arg.default).unwrap_or(Value::None));
            (Rc::from(arg.name), value)
        })
        .collect()
}

fn capture_target(rest: &str) -> Option<CaptureTarget> {
    if !rest.contains('.') && !rest.contains('(') {
        return Some(CaptureTarget::Custom { name: Rc::from(rest), event: None });
    }
    let (entry, args) = schema::handler_for_key(rest)?;
    if !entry.is_event() {
        return None;
    }
    Some(CaptureTarget::Event { path: entry.path, filters: filters(entry, args) })
}

/// Parses a handler key (06 §3.1, 01 §6.12).
fn handler_kind(key: &str) -> Option<HandlerKind> {
    let (entry, rest) = schema::handler_for_key(key)?;
    match entry.path {
        "events.on" => Some(HandlerKind::On { name: Rc::from(rest.strip_prefix('.')?), event: None }),
        "events.capture" => Some(HandlerKind::Capture(capture_target(rest.strip_prefix('.')?)?)),
        "events.listen" => {
            let rest = rest.strip_prefix('.')?;
            let (thing, event) = rest.split_once('.')?;
            Some(HandlerKind::Listen { thing: Rc::from(thing), target: capture_target(event)? })
        }
        "logic.when" => {
            let inner = rest.strip_prefix('(')?.strip_suffix(')')?;
            let mut args = key_arguments(inner)?;
            let changes =
                args.len() == 2 && matches!(args.last(), Some(Value::Symbol(s)) if &**s == "changes");
            if changes {
                args.pop();
            }
            let test = args.into_iter().next()?;
            Some(HandlerKind::When { test, changes })
        }
        "network.stream" | "network.response" => {
            let inner = rest.strip_prefix('(')?.strip_suffix(')')?;
            let name = inner.trim().strip_prefix('$')?;
            Some(HandlerKind::Handle { path: entry.path, name: Rc::from(name) })
        }
        _ if entry.is_event() => Some(HandlerKind::Event { path: entry.path, filters: filters(entry, rest) }),
        _ => None,
    }
}

/// The leaves a property line assigns (schema/00 §7).
fn prop_line(key: &str, value: &Value) -> Option<PropLine> {
    let entry = schema::entry(key)?;
    let mut whole = Vec::new();
    let mut composite = Vec::new();
    // A shorthand's or alias's `covers` lists leaves only (schema/00 §3.1).
    let covered = |covers: &'static [&'static str]| covers.iter().filter_map(|path| Leaf::of(path));
    match entry.class {
        Class::Leaf | Class::ModeGroup => whole.extend(Leaf::of(entry.path)),
        Class::Alias => whole.extend(covered(entry.covers)),
        Class::Group => {
            if entry.shorthand.is_some() {
                whole.extend(covered(entry.covers));
            }
            for field in entry.composite {
                let path = format!("{}.{field}", entry.path);
                let Some(child) = schema::entry(&path) else { continue };
                match child.class {
                    Class::Leaf | Class::ModeGroup => {
                        composite.extend(Leaf::of(&path).map(|leaf| Target { leaf, field: Some(field) }))
                    }
                    Class::Group | Class::Alias => composite
                        .extend(covered(child.covers).map(|leaf| Target { leaf, field: Some(field) })),
                    _ => {}
                }
            }
            if whole.is_empty() && composite.is_empty() {
                return None;
            }
        }
        _ => return None,
    }
    let coverage = whole.len().max(composite.len()) as u32;
    Some(PropLine { key: Rc::from(key), value: value.clone(), whole, composite, coverage })
}

fn variables(package: &Package) -> BTreeMap<Rc<str>, VariableCollection> {
    package
        .variables
        .iter()
        .map(|(name, c)| {
            let axis = c
                .axis
                .as_ref()
                .map(|a| (Rc::from(a.name.as_str()), a.modes.iter().map(|m| Rc::from(m.as_str())).collect()));
            let entries = c
                .entries
                .iter()
                .map(|e| {
                    let value = match &e.modes {
                        Some(modes) => VariableValue::Modes(
                            modes.iter().map(|m| (Rc::from(m.mode.as_str()), m.value.clone())).collect(),
                        ),
                        None => VariableValue::Single(e.value.clone()),
                    };
                    (Rc::from(e.name.as_str()), value)
                })
                .collect();
            let ty = crate::types::lower::lower(&c.ty, crate::types::lower::NameContext::Package)
                .unwrap_or(Type::Any);
            (Rc::from(name.as_str()), VariableCollection { ty, axis, entries })
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests;
