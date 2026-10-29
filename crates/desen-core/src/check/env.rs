//! The type environment of a package: its `types.dsn` and contract types
//! and every `desen::` engine type (spec 05 §3.3, §4).

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use crate::types::engine::EngineTypes;
use crate::types::lower::{NameContext, lower_text};
use crate::types::{NamedType, Type, TypeEnv, TypeName};

/// Engine types defined outside 05 §4 itself, as the chapters that own them
/// write them (schema/00 §2, §18; schema/01, schema/02; 05 §16.1; 08 §1,
/// §8.3, §9.2; 10 §2.1, §3.2). Bare uppercase names are engine names; fields
/// are in the chapters' order.
const ENGINE_TYPE_TEXTS: &[(&str, &str)] = &[
    ("Edge", "top | bottom | start | end | left | right"),
    (
        "Align",
        "top-start | top | top-end | top-left | top-right | start | center | end | left | right \
         | bottom-start | bottom | bottom-end | bottom-left | bottom-right",
    ),
    (
        "Placement",
        "top | top-start | top-end | top-left | top-right | bottom | bottom-start | bottom-end \
         | bottom-left | bottom-right | left | left-top | left-bottom | right | right-top | right-bottom \
         | start | start-top | start-bottom | end | end-top | end-bottom | center",
    ),
    ("Stop", "{ at: number, color: color }"),
    (
        "Gradient",
        "{ kind: linear | radial | angular, stops: list<Stop>, angle: angle?, \
         center: { x: length, y: length }?, radius: length?, offset: number? }",
    ),
    ("Paint", "color | Gradient"),
    ("Shadow", "{ color: color, x: length?, y: length?, blur: length?, spread: length?, inset: boolean? }"),
    (
        "Filter",
        "{ kind: brightness | contrast | saturate | grayscale | sepia | invert | hue-rotate, amount: number }",
    ),
    (
        "Blend",
        "normal | multiply | screen | overlay | darken | lighten | color-dodge | color-burn | hard-light \
         | soft-light | difference | exclusion | hue | saturation | hue-saturation | luminosity",
    ),
    ("Border", "{ width: length?, color: Paint?, style: (solid | dashed | dotted)? }"),
    (
        "Typography",
        "{ font: font?, weight: number?, size: length?, line-height: number?, tracking: length? }",
    ),
    ("Transition", "{ duration: duration?, delay: duration?, easing: Easing? }"),
    (
        "RunStyle",
        "{ font: font?, weight: number?, italic: boolean?, size: length?, tracking: length?, fill: Paint?, \
         background: color?, decoration: (underline | strikethrough | overline)? }",
    ),
    (
        "Run",
        "{ start: number, end: number, kind: symbol?, link: text?, font: font?, weight: number?, \
         italic: boolean?, size: length?, tracking: length?, fill: Paint?, background: color?, \
         decoration: (underline | strikethrough | overline)? }",
    ),
    ("TextRange", "{ start: number, end: number }"),
    ("TextMetrics", "{ lines: number, width: number, height: number, baseline: number }"),
    (
        "Shape",
        "{ kind: rect | ellipse | line | curve | label | picture, x: length?, y: length?, width: length?, \
         height: length?, x2: length?, y2: length?, radius: length?, data: text?, label: text?, font: font?, \
         size: length?, weight: number?, picture: image?, fill: Paint?, stroke: Paint?, \
         stroke-width: length?, opacity: number? }",
    ),
    ("MediaStatus", "empty | loading | ready | playing | ended | blocked | error"),
    (
        "Block",
        "{ type: paragraph | heading | item-list | code | quote | rule | table, text: text, runs: list<Run>, \
         level: number?, ordered: boolean?, start: number?, items: list<{ blocks: list<Block> }>?, \
         blocks: list<Block>?, language: text?, rows: list<list<{ text: text, runs: list<Run> }>>?, \
         alignments: list<(start | center | end)?>? }",
    ),
    ("SchemaArgument", "{ name: text, type: text, default: any, required: boolean }"),
    (
        "SchemaEntry",
        "{ path: path, class: leaf | group | alias | mode-group | alternative | readout | handler \
         | declaration | construct | value | function | request, type: text?, default: any, static: boolean, \
         bind: no | held | edge, shorthand: text?, covers: list<path>, composite: list<text>, \
         activators: list<path>, alternatives: list<symbol>, runtime: no | resolved | effective, \
         animatable: boolean, frame: boolean, layout: boolean, range: text?, key: text?, \
         arguments: list<SchemaArgument>, payload: text?, bubbles: boolean, builtins: list<text>, \
         activation: yes | no | matching-press | inherit, conventions: list<text>, gesture: boolean, \
         permission: symbol?, env: boolean, syntax: text?, options: text, tokens: boolean, since: text, \
         order: number, meaning: text }",
    ),
    (
        "LanguageNode",
        "{ name: text, kind: node | op | type | construct | word, fields: map<text>, text: text?, \
         path: path?, values: list<any>, since: text }",
    ),
    (
        "Edit",
        "{ op: replace | remove | insert | rename | replace-text | rename-file | remove-file, target: text, \
         value: any, field: text?, index: number?, name: text?, line: number?, column: number?, \
         end-line: number?, end-column: number? }",
    ),
    (
        "Diagnostic",
        "{ code: text, severity: error | warning, message: text, file: text, line: number?, column: number?, \
         end-line: number?, end-column: number?, identity: text?, related: list<{ message: text, file: text, \
         line: number?, column: number?, end-line: number?, end-column: number?, identity: text? }>, \
         fixes: list<{ label: text, edits: list<Edit> }>, task: number?, time: time? }",
    ),
    // The document (08 §1.2–§1.5).
    (
        "Package",
        "{ language: number, manifest: Manifest, contract: Contract?, types: TypeFile?, \
         variables: map<Collection>, pages: map<Page>, templates: map<Thing>, samples: map<Sample>, \
         images: list<Asset>, vectors: list<Asset>, fonts: list<Asset>, dependencies: map<Vendored>, \
         embedded: map<Vendored> }",
    ),
    (
        "Page",
        "{ name: text, things: list<Thing>, placements: map<Point>, note: Note?, file: FileNote?, placements-note: LineNote? }",
    ),
    ("Asset", "{ name: text, variant: text?, format: png | jpeg | svg | ttf, data: file }"),
    (
        "Contract",
        "{ types: list<TypeDecl>, data: list<MemberDecl>, actions: list<MemberDecl>, file: FileNote? }",
    ),
    ("TypeFile", "{ types: list<TypeDecl>, file: FileNote? }"),
    ("Vendored", "{ document: Package, files: map<text | file> }"),
    (
        "Manifest",
        "{ owner: text, name: text, options: map<Member>, uses: { entries: list<Use>, note: Note? }?, \
         renames: { entries: list<Rename>, note: Note? }?, note: Note?, file: FileNote? }",
    ),
    ("Rename", "{ kind: text, from: text, to: text, note: LineNote? }"),
    ("Use", "{ alias: text, pin: text, note: LineNote? }"),
    ("Field", "{ name: text, type: any, note: LineNote? }"),
    ("MemberDecl", "{ name: text, params: list<Param>, result: any, options: map<Member>, note: Note? }"),
    ("Param", "{ name: text, type: any }"),
    ("TypeDecl", "{ name: text, key: text?, fields: list<Field>, alias: any, note: Note? }"),
    ("Axis", "{ name: text, modes: list<text>, note: LineNote? }"),
    (
        "Collection",
        "{ name: text, type: any, axis: Axis?, entries: list<VarEntry>, note: Note?, file: FileNote?, \
         description: Member?, deprecated: Member?, extensions: map<Member>, groups: list<Group>, \
         scope: TokenScope? }",
    ),
    (
        "Group",
        "{ path: text, description: Member?, deprecated: Member?, extensions: map<Member>, note: Note? }",
    ),
    ("TokenScope", "{ strict: boolean, paths: list<text>, note: LineNote? }"),
    ("ModeValue", "{ mode: text, value: any, note: LineNote? }"),
    ("Sample", "{ name: text, options: map<Member>, note: Note?, file: FileNote? }"),
    (
        "VarEntry",
        "{ name: text, value: any, modes: list<ModeValue>?, note: Note?, description: Member?, \
         deprecated: Member?, extensions: map<Member> }",
    ),
    ("Member", "{ value: any, note: LineNote? }"),
    (
        "Thing",
        "{ name: text, arguments: map<Member>, properties: map<Member>, children: list<Thing>, note: Note?, \
         file: FileNote? }",
    ),
    ("FileNote", "{ head: list<text>, tail: list<text> }"),
    ("LineNote", "{ before: list<text>, after: text? }"),
    ("Note", "{ before: list<text>, after: text?, end: list<text> }"),
    // The editor's commands (08 §8.3).
    (
        "Command",
        "{ op: open | select | add | set | remove | duplicate | move | delete | create | add-asset | rename \
         | fix | undo | redo | place | set-entry, target: text?, placement: { at: area | inside | before | after, target: text }?, \
         value: any, kind: (page | template | type | contract-type | data-member | action-member \
         | collection)?, name: text?, type: any, folder: (images | vectors | fonts)?, variant: text?, \
         file: file?, diagnostic: Diagnostic?, index: number?, x: number?, y: number? }",
    ),
    // The canvas (08 §9.2); `CanvasNode` is keyed by `id` (`KEYED_ENGINE_TYPES`).
    (
        "CanvasNode",
        "{ id: text, source: text, name: text, template: text?, mounted: boolean, properties: map<any>, \
         children: list<CanvasNode>, diagnostics: list<Diagnostic> }",
    ),
    (
        "Scope",
        "{ environment: Environment, environments: map<Environment>?, modes: map<symbol>, arguments: map<any>, example: symbol?, \
         states: map<any>, data: map<any>, statuses: map<symbol>, forced: map<map<any>>, now: time, \
         seed: number }",
    ),
    // A root's named example (08 §9.2, 03 §6).
    ("Example", "{ name: symbol, arguments: map<any>?, states: map<any>?, forced: map<map<any>>? }"),
];

/// The engine types declared with a key (05 §3.3 item 4): name and key field.
const KEYED_ENGINE_TYPES: &[(&str, &str)] = &[("CanvasNode", "id")];

#[cfg(test)]
thread_local! {
    static ENGINE_TYPE_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Every engine type of language 1 that has a definition in the spec.
pub fn engine_types() -> EngineTypes {
    thread_local! {
        static TYPES: EngineTypes = build_engine_types();
    }
    TYPES.with(Clone::clone)
}

fn build_engine_types() -> EngineTypes {
    #[cfg(test)]
    ENGINE_TYPE_BUILDS.with(|n| n.set(n.get() + 1));
    let mut types = EngineTypes::new();
    for (name, text) in ENGINE_TYPE_TEXTS {
        // The texts are fixed engine data; a failure is a bug the tests catch.
        if let Ok(ty) = lower_text(text, NameContext::Schema) {
            let key = KEYED_ENGINE_TYPES.iter().find(|(n, _)| n == name).map(|(_, k)| Rc::from(*k));
            types.insert_keyed(name, key, ty);
        }
    }
    types
}

#[cfg(test)]
#[test]
fn repeated_engine_type_environments_share_fixed_schema_work() {
    let mut first = engine_types();
    let before = ENGINE_TYPE_BUILDS.with(std::cell::Cell::get);
    for _ in 0..16 {
        let next = engine_types();
        assert!(next.get("Paint").is_some());
    }
    assert_eq!(ENGINE_TYPE_BUILDS.with(std::cell::Cell::get), before);
    first.insert("Paint", Type::Text);
    assert_eq!(first.get("Paint").map(|t| &t.definition), Some(&Type::Text));
    assert_ne!(engine_types().get("Paint").map(|t| &t.definition), Some(&Type::Text));
}

/// A package's named types: the engine types and the package's own
/// `types.dsn` and `contract.dsn` types (`TypeEnv`).
#[derive(Debug, Clone)]
pub struct PackageTypes {
    engine: EngineTypes,
    local: BTreeMap<Rc<str>, NamedType>,
    vendored: BTreeMap<(Rc<str>, Rc<str>), NamedType>,
    dependency_aliases: BTreeSet<Rc<str>>,
}

impl Default for PackageTypes {
    fn default() -> Self {
        PackageTypes::new()
    }
}

impl PackageTypes {
    /// The engine types only.
    pub fn new() -> Self {
        PackageTypes {
            engine: engine_types(),
            local: BTreeMap::new(),
            vendored: BTreeMap::new(),
            dependency_aliases: BTreeSet::new(),
        }
    }

    pub(super) fn include_dependencies(&mut self, context: &super::Context) {
        self.include_sources(context, "");
    }

    fn include_sources(&mut self, context: &super::Context, prefix: &str) {
        for (alias, source) in context.sources() {
            let path: Rc<str> =
                Rc::from(if prefix.is_empty() { alias.to_string() } else { format!("{prefix}/{alias}") });
            if source.types_known {
                self.dependency_aliases.insert(path.clone());
            }
            for declaration in source.package.types.iter().flat_map(|file| &file.types) {
                if let Some(mut named) = crate::compile::dependency_named_type(declaration) {
                    named.name.package = Some(path.clone());
                    named.definition = crate::compile::qualify_type(&named.definition, &path);
                    self.vendored.insert((path.clone(), named.name.name.clone()), named);
                }
            }
            self.include_sources(&source.context, &path);
        }
    }

    pub(super) fn dependency_known(&self, alias: &str) -> bool {
        self.dependency_aliases.contains(alias)
    }

    /// Adds or replaces a package type.
    pub fn insert_local(&mut self, name: &str, key: Option<Rc<str>>, definition: Type) {
        let type_name = TypeName::local(name);
        self.local.insert(name.into(), NamedType { name: type_name, key, definition });
    }

    pub fn local(&self, name: &str) -> Option<&NamedType> {
        self.local.get(name)
    }

    pub fn engine(&self) -> &EngineTypes {
        &self.engine
    }

    /// The package type names, in byte order.
    pub fn local_names(&self) -> impl Iterator<Item = &str> {
        self.local.keys().map(|name| &**name)
    }
}

impl TypeEnv for PackageTypes {
    fn named(&self, name: &TypeName) -> Option<&NamedType> {
        match name.package.as_deref() {
            Some("desen") => self.engine.named(name),
            Some(alias) => self.vendored.get(&(Rc::from(alias), name.name.clone())),
            None => self.local.get(&name.name),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::assignable;

    #[test]
    fn every_engine_type_text_lowers() {
        for (name, text) in ENGINE_TYPE_TEXTS {
            assert!(lower_text(text, NameContext::Schema).is_ok(), "{name}");
        }
        let types = engine_types();
        for name in [
            "Paint",
            "SchemaEntry",
            "SchemaArgument",
            "Diagnostic",
            "Edit",
            "Align",
            "Block",
            "Package",
            "Page",
            "Thing",
            "CanvasNode",
            "Scope",
            "Example",
            "Command",
        ] {
            assert!(types.get(name).is_some(), "{name}");
        }
    }

    #[test]
    fn colors_are_paints() {
        let env = PackageTypes::new();
        let paint = Type::Named(TypeName::engine("Paint"));
        assert!(assignable(&Type::Color, &paint, &env));
        assert!(!assignable(&Type::Text, &paint, &env));
    }
}
