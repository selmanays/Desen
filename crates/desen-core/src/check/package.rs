//! The package walk (spec 02, 03, 04, 08 §5, 10): manifest, types, every
//! thing and line of every screen and template, and the package-wide rules
//! (recursion, persistence keys, accessibility, entry).

use std::collections::BTreeMap;
use std::rc::Rc;

use super::env::PackageTypes;
use super::locate::{TextMap, entry_identity, member_identity};
use super::model::{DeclKind, FileDoc, Model, ThingInfo, file_docs, member_id, unprinted_file_docs};
use super::types::Place;
use super::typing::Typing;
use super::{At, Checker, Cx, EventTy, Site, list_items, record_entries};
use crate::base::sha256::Digest;
use crate::diag::{Diagnostic, Edit, EditOp, Fix, sort_and_dedup};
use crate::syntax::document::{File, FileKind, Member, Package, ThingTree, TypeDecl};
use crate::syntax::node::Node;
use crate::syntax::normal::normalize_package;
use crate::types::{Type, TypeEnv, TypeName};
use crate::value::{Record, Value};

/// Every plain record in source order, including records nested in an
/// expression. Package equality compares records as maps; their key order
/// is also needed to reuse canonical text and diagnostic locations.
pub(super) fn record_order(package: &Package) -> Vec<Rc<Record>> {
    fn value(input: &Value, out: &mut Vec<Rc<Record>>) {
        match input {
            Value::Record(record) => {
                out.push(record.clone());
                for (_, child) in record.iter() {
                    value(child, out);
                }
            }
            Value::List(items) => {
                for child in items.iter() {
                    value(child, out);
                }
            }
            Value::Expr(node) => crate::syntax::normal::for_each_child(node, &mut |child| value(child, out)),
            _ => {}
        }
    }
    fn members(members: &[(String, crate::syntax::document::Member)], out: &mut Vec<Rc<Record>>) {
        for (_, member) in members {
            value(&member.value, out);
        }
    }
    fn types(types: &[TypeDecl], out: &mut Vec<Rc<Record>>) {
        for declaration in types {
            for field in &declaration.fields {
                value(&field.ty, out);
            }
            if let Some(alias) = &declaration.alias {
                value(alias, out);
            }
        }
    }
    fn tree(tree: &ThingTree, out: &mut Vec<Rc<Record>>) {
        for thing in &tree.things {
            for member in thing.arguments.values() {
                value(&member.value, out);
            }
            members(&thing.properties, out);
        }
    }
    let Package { language: _, manifest, contract, types: type_file, variables, pages, templates, samples } =
        package;
    let mut out = Vec::new();
    members(&manifest.options, &mut out);
    if let Some(contract) = contract {
        types(&contract.types, &mut out);
        for declaration in contract.data.iter().chain(&contract.actions) {
            for parameter in &declaration.params {
                value(&parameter.ty, &mut out);
            }
            value(&declaration.result, &mut out);
            members(&declaration.options, &mut out);
        }
    }
    if let Some(type_file) = type_file {
        types(&type_file.types, &mut out);
    }
    for collection in variables.values() {
        value(&collection.ty, &mut out);
        for entry in &collection.entries {
            value(&entry.value, &mut out);
            for mode in entry.modes.iter().flatten() {
                value(&mode.value, &mut out);
            }
        }
    }
    for page in pages.values() {
        for definition in &page.trees {
            tree(definition, &mut out);
        }
    }
    for definition in templates.values() {
        tree(definition, &mut out);
    }
    for sample in samples.values() {
        members(&sample.options, &mut out);
    }
    out
}

/// Parses and checks a package's files: `parse-package` then `check`.
pub fn check_files(files: &[(String, Vec<u8>)]) -> (Option<Package>, Vec<Diagnostic>) {
    check_folder(files, &[])
}

/// `check_files` for a package folder that also holds `not_regular`
/// entries (`syntax::parse_folder`): each is D6001, and what it would
/// declare is assumed like the names of a file that does not parse.
pub fn check_folder(
    files: &[(String, Vec<u8>)],
    not_regular: &[String],
) -> (Option<Package>, Vec<Diagnostic>) {
    check_folder_mode(files, not_regular, false)
}

/// The same native folder check plus this build's located runtime support.
pub fn check_runtime_folder(
    files: &[(String, Vec<u8>)],
    not_regular: &[String],
) -> (Option<Package>, Vec<Diagnostic>) {
    check_folder_mode(files, not_regular, true)
}

fn check_folder_mode(
    files: &[(String, Vec<u8>)],
    not_regular: &[String],
    runtime: bool,
) -> (Option<Package>, Vec<Diagnostic>) {
    let depth = crate::runtime::library_sources::vendor_depth_diagnostics(files);
    if !depth.is_empty() {
        return (None, depth);
    }
    let contents = files
        .iter()
        .map(|(path, bytes)| {
            (path.clone(), crate::syntax::document::Content::from_bytes(path, bytes.clone()))
        })
        .collect();
    let folder = crate::syntax::read_folder(contents, not_regular);
    let unsupported =
        if runtime { crate::compile::Program::unimplemented_folder(&folder) } else { Vec::new() };
    let context = super::Context::from_folder(&folder);
    let source_checks = (!folder.diagnostics.iter().any(Diagnostic::is_error)).then(|| {
        match crate::runtime::library_sources::resolve_sources(&folder) {
            Ok((_, diagnostics)) | Err(diagnostics) => diagnostics,
        }
    });
    let source_diagnostics = source_checks.clone().unwrap_or_else(|| {
        let mut found = crate::runtime::library_sources::boundary_diagnostics(&folder);
        found.extend(crate::runtime::library::folder_diagnostics(&folder));
        found
    });
    let font_diagnostics = if folder.diagnostics.iter().any(Diagnostic::is_error) {
        Vec::new()
    } else {
        crate::text::package::PackageFonts::from_folder(&folder).err().unwrap_or_default()
    };
    let package = folder.has_manifest.then_some(folder.package);
    let mut diagnostics = folder.diagnostics;
    if let Some(package) = &package
        && source_checks.is_none()
    {
        let unparsed: Vec<String> =
            diagnostics.iter().filter(|d| !d.file.is_empty()).map(|d| d.file.clone()).collect();
        diagnostics.extend(check_prepared(package, &unparsed, false, None, &context, false).0.0.0);
    }
    diagnostics.extend(source_diagnostics);
    diagnostics.extend(font_diagnostics);
    diagnostics.extend(unsupported);
    sort_and_dedup(&mut diagnostics);
    (package, diagnostics)
}

pub(crate) fn check(package: &Package) -> Vec<Diagnostic> {
    check_with(package, &[])
}

/// The required engine of a `desen N` package (09 §8.4 item 1): `"N.m"`,
/// m the highest `since` minor it uses. Every construct of this engine
/// build is in minor 0, so it is `"N.0"`.
pub fn required_engine(language: u32) -> String {
    format!("{language}.0")
}

/// The named types of a package (its `types.dsn` and `contract.dsn` types
/// and the engine types), for the runtime's casts and type tests. Types
/// that do not resolve are `any`; `check_package` reports them.
pub fn package_types(package: &Package) -> PackageTypes {
    let docs = file_docs(normalize_package(package));
    build_types(&docs, &mut Vec::new())
}

/// The static types the runtime needs (`Typing`): the walk of `check` over
/// the package's trees, recording instead of reporting.
pub fn type_package(package: &Package) -> Typing {
    type_package_in(package, &super::Context::default())
}

pub(crate) fn type_package_in(package: &Package, context: &super::Context) -> Typing {
    let docs = unprinted_file_docs(package.clone());
    let types = build_types_in(&docs, &mut Vec::new(), context);
    let model = Model::new(&docs).with_context(context);
    let empty = TextMap::empty();
    let mut checker = Checker::new(Some(&model), &types, &empty);
    checker.typing = Some(Typing::default());
    for index in 0..model.trees.len() {
        checker.tree(index);
    }
    checker.take_typing()
}

/// A focused query over each actual source template's native declaration
/// scope. No host validation package or transformed source is constructed.
pub(super) fn template_parameters(
    package: &Package,
    context: &super::Context,
) -> BTreeMap<String, super::context::Parameters> {
    let docs = unprinted_file_docs(package.clone());
    let types = build_types_in(&docs, &mut Vec::new(), context);
    let model = Model::new(&docs).with_context(context);
    let empty = TextMap::empty();
    let mut checker = Checker::new(Some(&model), &types, &empty);
    model
        .templates
        .iter()
        .filter_map(|(name, &tree)| {
            let root = Site { tree, thing: model.root(tree)? };
            let parameters = model
                .root_params(tree)
                .unwrap_or(&[])
                .iter()
                .enumerate()
                .map(|(index, declaration)| {
                    (
                        declaration.entry.clone(),
                        checker.decl_type(root, index),
                        checker.parameter_paginates(root, index),
                    )
                })
                .collect();
            Some((name.clone(), parameters))
        })
        .collect()
}

/// Checks a package whose files `unparsed` did not parse (10 §2.5 item 4).
pub(crate) fn check_with(package: &Package, unparsed: &[String]) -> Vec<Diagnostic> {
    check_prepared(package, unparsed, false, None, &super::Context::default(), false).0.0.0
}

/// The check and the exact normalized nodes whose static facts it recorded,
/// and what it keeps for the next check; `base` gives what an earlier check
/// kept.
pub(super) fn check_typed(
    package: &Package,
    base: Option<Base<'_>>,
    context: &super::Context,
) -> (TypedCheck, Kept) {
    let ((typed, _), kept) = check_prepared(package, &[], false, base, context, false);
    (typed, kept)
}

pub(super) fn binding_check(package: &Package, context: &super::Context) -> TypedCheck {
    check_prepared(package, &[], false, None, context, true).0.0
}

type TypedCheck = (Vec<Diagnostic>, Package, Typing);
type CanonicalCheck = (TypedCheck, Option<super::Canonical>);

/// The check and the canonical digest and byte cost from its printed
/// files, and what it keeps for the next check; `base` gives what an
/// earlier check kept.
pub(super) fn check_canonical(
    package: &Package,
    base: Option<Base<'_>>,
    context: &super::Context,
) -> (CanonicalCheck, Kept) {
    check_prepared(package, &[], true, base, context, false)
}

/// An earlier check: the written document it checked and what it kept.
#[derive(Clone, Copy)]
pub(super) struct Base<'b> {
    pub document: &'b Package,
    pub kept: &'b Kept,
}

/// What a check keeps for the next one: its prepared files and the walks
/// of their trees, each in path order.
#[derive(Default)]
pub(super) struct Kept {
    files: Vec<Prepared>,
    walks: Vec<Rc<Walk>>,
    context: super::Context,
}

/// The walk of one file's trees: what it reported, what it recorded for the
/// runtime, in order, and what it read of other files. A later check reuses
/// it where the file, the package's manifest, types and contract, and every
/// file and name the walk read are the same prepared files (08 §8.1 item
/// 3).
pub(super) struct Walk {
    path: String,
    diagnostics: Vec<Diagnostic>,
    writes: Vec<super::typing::Write>,
    reads: Vec<super::model::Read>,
}

fn check_prepared(
    package: &Package,
    unparsed: &[String],
    canonical: bool,
    base: Option<Base<'_>>,
    context: &super::Context,
    collect_bindings: bool,
) -> (CanonicalCheck, Kept) {
    let prepared = prepare(package, base);
    let printable = canonical
        && crate::syntax::lines::names_written(package)
        && prepared.iter().all(|file| !file.too_deep);
    let marks = marks(&prepared);
    let order = manifest_order(package);
    let docs: Vec<Rc<FileDoc>> = prepared.iter().map(|file| file.doc.clone()).collect();
    let normal = normal_package(package, &docs);
    #[cfg(test)]
    verify_prepared(package, &prepared, &normal, &marks, canonical.then_some(printable));
    let canonical = (printable && docs.iter().all(|doc| !doc.text.text().is_empty())).then(|| {
        super::canonical_key(
            prepared.iter().map(|file| (file.doc.path.as_str(), file.digest, file.doc.text.text().len())),
        )
    });
    let mut out = Vec::new();
    let types = build_types_in(&docs, &mut out, context);
    let mut model = Model::new(&docs);
    model.context = context.clone();
    model.types_unparsed = unparsed.iter().any(|f| f == "types.dsn" || f == "contract.dsn");
    model.contract_unparsed = unparsed.iter().any(|f| f == "contract.dsn");
    model.unparsed_pages =
        unparsed.iter().any(|path| matches!(FileKind::of_path(path), Some((FileKind::Page, _))));
    model.variables_unparsed = context.variables_unparsed
        || unparsed.iter().any(|path| matches!(FileKind::of_path(path), Some((FileKind::Variables, _))));
    model.unparsed_roots = unparsed
        .iter()
        .filter_map(|f| FileKind::of_path(f).filter(|(k, _)| *k == FileKind::Screen))
        .map(|(_, stem)| stem.to_string())
        .collect();
    model.unparsed_templates = unparsed
        .iter()
        .filter_map(|f| FileKind::of_path(f).filter(|(k, _)| *k == FileKind::Template))
        .map(|(_, stem)| stem.to_string())
        .collect();
    let empty = TextMap::empty();
    let mut checker = Checker::new(Some(&model), &types, &empty);
    checker.typing = Some(Typing::default());
    checker.collect_bindings = collect_bindings;
    checker.types_file(&docs);
    checker.contract_file();
    checker.variables(&docs);
    checker.root_names();
    checker.page_placements();
    checker.manifest(order, crate::editor::requirements::required_engine(&normal, context));
    let walks = walk_files(&mut checker, &model, &docs, base.filter(|b| &b.kept.context == context));
    checker.routes();
    checker.recursion();
    checker.persistence_keys();
    checker.normal_form(&marks);
    checker.unprintable(&docs);
    // A whole check replays each write as it makes it: the facts are those
    // the writes set directly.
    #[cfg(test)]
    if base.is_none() {
        assert!(
            checker.statics.same_facts(&checker.direct),
            "the replayed facts differ from those set directly"
        );
    }
    out.append(&mut checker.out);
    sort_and_dedup(&mut out);
    (
        ((out, normal, checker.take_typing()), canonical),
        Kept { files: prepared, walks, context: context.clone() },
    )
}

/// Walks the trees file by file, reusing the walk `base` made of a file
/// where it still stands (`reusable`).
fn walk_files(
    checker: &mut Checker<'_>,
    model: &Model<'_>,
    docs: &[Rc<FileDoc>],
    base: Option<Base<'_>>,
) -> Vec<Rc<Walk>> {
    let mut walks = Vec::new();
    let mut trees = (0..model.trees.len()).peekable();
    while let Some(&first) = trees.peek() {
        let file = model.trees[first].file;
        let indices: Vec<usize> =
            std::iter::from_fn(|| trees.next_if(|&index| model.trees[index].file == file)).collect();
        let Some(doc) = docs.get(file) else { continue };
        if let Some(walk) = base.and_then(|base| reusable(base, doc, model, docs)) {
            checker.out.extend(walk.diagnostics.iter().cloned());
            checker.replay(&walk.writes);
            walks.push(walk);
            continue;
        }
        #[cfg(test)]
        super::WALKED_FILES.with(|n| n.set(n.get() + 1));
        let start = checker.out.len();
        model.begin_reads(file);
        checker.writes = Some(Vec::new());
        for index in indices {
            checker.tree(index);
        }
        let writes = checker.writes.take().unwrap_or_default();
        let reads = model.end_reads();
        let diagnostics = checker.out.get(start..).unwrap_or_default().to_vec();
        walks.push(Rc::new(Walk { path: doc.path.clone(), diagnostics, writes, reads }));
    }
    walks
}

/// The walk `base` made of `doc`'s trees, when it still stands: `doc` and
/// the package's manifest, types and contract are the files the earlier
/// check prepared, and every read of the walk gives what it gave.
fn reusable(base: Base<'_>, doc: &Rc<FileDoc>, model: &Model<'_>, docs: &[Rc<FileDoc>]) -> Option<Rc<Walk>> {
    let earlier = |path: &str| {
        let files = &base.kept.files;
        files
            .binary_search_by(|p| p.doc.path.as_str().cmp(path))
            .ok()
            .and_then(|at| files.get(at))
            .map(|p| &p.doc)
    };
    let now =
        |path: &str| docs.binary_search_by(|d| d.path.as_str().cmp(path)).ok().and_then(|at| docs.get(at));
    let same = |path: &str| match (earlier(path), now(path)) {
        (Some(before), Some(after)) => Rc::ptr_eq(before, after),
        (None, None) => true,
        _ => false,
    };
    // Every walk reads the manifest, the package's types and its contract.
    if !["package.dsn", "types.dsn", "contract.dsn"].into_iter().all(same) {
        return None;
    }
    let walks = &base.kept.walks;
    let walk =
        walks.binary_search_by(|w| w.path.as_str().cmp(&doc.path)).ok().and_then(|at| walks.get(at))?;
    let before = |path: &str| earlier(path).map(|doc| &**doc);
    (same(&walk.path) && walk.reads.iter().all(|read| model.gives(read, same, before))).then(|| walk.clone())
}

// ---- Prepared files (08 §8.1 item 3) ------------------------------------------

/// One file prepared for a check: its normal form and canonical text (its
/// `FileDoc`), the digest of the text, the normal-form marks of its written
/// form, and whether its written values nest too deep to print. A later
/// check whose written file is unchanged reuses all of it, the very nodes
/// included: the text's spans and the walk's static facts are keyed by
/// their addresses.
#[derive(Clone)]
pub(super) struct Prepared {
    doc: Rc<FileDoc>,
    digest: Digest,
    marks: Vec<Mark>,
    too_deep: bool,
}

/// A file of a package as written.
#[derive(Clone, Copy)]
enum Written<'p> {
    Package(u32, &'p crate::syntax::document::Manifest),
    Contract(&'p crate::syntax::document::Contract),
    Types(&'p crate::syntax::document::TypeFile),
    Variables(&'p crate::syntax::document::Collection),
    Page(&'p crate::syntax::document::DesignPage),
    Thing(&'p ThingTree),
    Sample(&'p crate::syntax::document::Sample),
}

impl Written<'_> {
    /// Whether `other` is this file unchanged, its values the same nodes.
    fn same(self, other: Written<'_>) -> bool {
        use crate::syntax::source::unchanged;
        match (self, other) {
            (Written::Package(a, m), Written::Package(b, n)) => a == b && unchanged(m, n),
            (Written::Contract(a), Written::Contract(b)) => unchanged(a, b),
            (Written::Types(a), Written::Types(b)) => unchanged(a, b),
            (Written::Variables(a), Written::Variables(b)) => unchanged(a, b),
            (Written::Page(a), Written::Page(b)) => unchanged(a, b),
            (Written::Thing(a), Written::Thing(b)) => unchanged(a, b),
            (Written::Sample(a), Written::Sample(b)) => unchanged(a, b),
            _ => false,
        }
    }

    fn file(self) -> File {
        match self {
            Written::Package(language, manifest) => File::Package { language, manifest: manifest.clone() },
            Written::Contract(contract) => File::Contract(contract.clone()),
            Written::Types(types) => File::Types(types.clone()),
            Written::Variables(collection) => File::Variables(collection.clone()),
            Written::Page(page) => File::Page(page.clone()),
            Written::Thing(tree) => File::Thing(tree.clone()),
            Written::Sample(sample) => File::Sample(sample.clone()),
        }
    }
}

/// The written files of `package` by path, in path order.
fn written(package: &Package) -> Vec<(String, Written<'_>)> {
    let mut files = vec![("package.dsn".to_string(), Written::Package(package.language, &package.manifest))];
    if let Some(contract) = &package.contract {
        files.push(("contract.dsn".to_string(), Written::Contract(contract)));
    }
    if let Some(types) = &package.types {
        files.push(("types.dsn".to_string(), Written::Types(types)));
    }
    files.extend(
        package.variables.iter().map(|(name, c)| (format!("variables/{name}.dsn"), Written::Variables(c))),
    );
    files.extend(package.pages.iter().map(|(name, page)| (format!("pages/{name}.dsn"), Written::Page(page))));
    files.extend(
        package.templates.iter().map(|(name, tree)| (format!("templates/{name}.dsn"), Written::Thing(tree))),
    );
    files.extend(
        package.samples.iter().map(|(name, sample)| (format!("samples/{name}.dsn"), Written::Sample(sample))),
    );
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
}

/// The files of `package` prepared for a check, in path order. A file
/// `base` prepared from the same written file is reused.
fn prepare(package: &Package, base: Option<Base<'_>>) -> Vec<Prepared> {
    let before = base.map(|base| written(base.document)).unwrap_or_default();
    written(package)
        .into_iter()
        .map(|(path, file)| {
            let earlier = base.map(|base| &base.kept.files[..]).and_then(|prepared| {
                let at = before.binary_search_by(|(p, _)| p.as_str().cmp(&path)).ok()?;
                let found = prepared.binary_search_by(|p| p.doc.path.as_str().cmp(&path)).ok()?;
                before[at].1.same(file).then(|| prepared[found].clone())
            });
            earlier.unwrap_or_else(|| prepare_file(path, file))
        })
        .collect()
}

/// Normalizes, marks and prints one written file (08 §5).
fn prepare_file(path: String, written: Written<'_>) -> Prepared {
    #[cfg(test)]
    super::PREPARED_FILES.with(|n| n.set(n.get() + 1));
    let raw = written.file();
    let too_deep = crate::syntax::printer::values_too_deep(&raw);
    let file = crate::syntax::normal::normalize_file(&raw);
    let mut marks = Vec::new();
    match (&raw, &file) {
        (File::Page(before), File::Page(after)) => {
            for (tree, norm) in before.trees.iter().zip(&after.trees) {
                tree_marks(&path, tree, norm, &mut marks);
            }
        }
        (File::Thing(before), File::Thing(after)) => tree_marks(&path, before, after, &mut marks),
        _ => {}
    }
    // Printing before the move keeps the spans' addresses valid: the nodes
    // live in heap buffers that moving a `File` does not touch.
    let text = match crate::syntax::format_file_spans(&file) {
        Some((text, spans)) => TextMap::new(text, spans),
        None => TextMap::empty(),
    };
    let digest = super::text_digest(text.text());
    Prepared { doc: Rc::new(FileDoc { path, file, text }), digest, marks, too_deep }
}

/// The normal-form marks of the prepared files, file by file.
fn marks(prepared: &[Prepared]) -> Vec<Mark> {
    prepared.iter().flat_map(|file| file.marks.iter().cloned()).collect()
}

/// The normalized package of the prepared files of `package`.
fn normal_package(package: &Package, docs: &[Rc<FileDoc>]) -> Package {
    // Every package has its `package.dsn`, so its normal manifest is there.
    let manifest = docs
        .iter()
        .find_map(|doc| match &doc.file {
            File::Package { manifest, .. } => Some(manifest.clone()),
            _ => None,
        })
        .unwrap_or_else(|| crate::syntax::normal::normalize_manifest(&package.manifest));
    let mut normal = Package {
        language: package.language,
        manifest,
        contract: None,
        types: None,
        variables: BTreeMap::new(),
        pages: BTreeMap::new(),
        templates: BTreeMap::new(),
        samples: BTreeMap::new(),
    };
    for doc in docs {
        let stem = |prefix: &str| {
            doc.path.strip_prefix(prefix).and_then(|p| p.strip_suffix(".dsn")).map(str::to_string)
        };
        match &doc.file {
            File::Package { .. } => {}
            File::Contract(contract) => normal.contract = Some(contract.clone()),
            File::Types(types) => normal.types = Some(types.clone()),
            File::Variables(collection) => {
                normal.variables.extend(stem("variables/").map(|name| (name, collection.clone())));
            }
            File::Page(page) => normal.pages.extend(stem("pages/").map(|name| (name, page.clone()))),
            File::Thing(tree) => normal.templates.extend(stem("templates/").map(|name| (name, tree.clone()))),
            File::Sample(sample) => {
                normal.samples.extend(stem("samples/").map(|name| (name, sample.clone())))
            }
        }
    }
    normal
}

// ---- Normal form (08 §5) ------------------------------------------------------

/// A member whose value or key is not in normal form.
#[derive(Clone, Debug, PartialEq)]
struct Mark {
    file: String,
    root: String,
    thing: u32,
    /// The canonical key of a property, or the name of an argument.
    key: String,
    argument: bool,
}

/// The marks of the whole document, as the check found them before it
/// prepared files one by one: the reference of `marks`.
#[cfg(test)]
fn normal_form_marks(original: &Package, normal: &Package) -> Vec<Mark> {
    let mut marks = Vec::new();
    for (name, before) in &original.pages {
        let Some(after) = normal.pages.get(name) else { continue };
        for (tree, norm) in before.trees.iter().zip(&after.trees) {
            tree_marks(&format!("pages/{name}.dsn"), tree, norm, &mut marks);
        }
    }
    for (name, before) in &original.templates {
        if let Some(after) = normal.templates.get(name) {
            tree_marks(&format!("templates/{name}.dsn"), before, after, &mut marks);
        }
    }
    marks
}

/// The prepared files give what the whole document gave before they were
/// prepared one by one: its normal form, marks, printed files and whether
/// it prints.
#[cfg(test)]
fn verify_prepared(
    package: &Package,
    prepared: &[Prepared],
    normal: &Package,
    marks: &[Mark],
    printable: Option<bool>,
) {
    if !super::VERIFY_CHECKS.with(std::cell::Cell::get) {
        return;
    }
    let prints = crate::syntax::printer::FILE_PRINTS.with(std::cell::Cell::get);
    let whole = normalize_package(package);
    assert!(&whole == normal, "the prepared normal form differs from the whole document's");
    // Diagnostics are sorted by file first, so only each file's own order
    // of marks counts.
    let by_file = |marks: &[Mark]| {
        let mut marks = marks.to_vec();
        marks.sort_by(|a, b| a.file.cmp(&b.file));
        marks
    };
    assert_eq!(
        by_file(marks),
        by_file(&normal_form_marks(package, &whole)),
        "the prepared marks differ from the whole document's"
    );
    let printed = file_docs(whole);
    assert!(
        printed
            .iter()
            .map(|doc| (&doc.path, doc.text.text()))
            .eq(prepared.iter().map(|p| (&p.doc.path, p.doc.text.text()))),
        "the prepared files print otherwise than the whole document's"
    );
    if let Some(printable) = printable {
        assert_eq!(
            printable,
            crate::syntax::lines::printable_shape(package),
            "the prepared files print where the whole document does not, or the other way"
        );
    }
    // The reference prints count nothing.
    crate::syntax::printer::FILE_PRINTS.with(|n| n.set(prints));
}

fn tree_marks(file: &str, tree: &ThingTree, norm: &ThingTree, marks: &mut Vec<Mark>) {
    let root = tree.root().map(|thing| thing.name.clone()).unwrap_or_default();
    for (i, (thing, n)) in tree.things.iter().zip(norm.things.iter()).enumerate() {
        let thing_index = u32::try_from(i).unwrap_or(u32::MAX);
        for (key, member) in &thing.properties {
            let canonical = crate::syntax::parse_key(key).unwrap_or_else(|_| key.clone());
            let same = n.property(&canonical).is_some_and(|m| m.value == member.value);
            if canonical != *key || !same {
                marks.push(Mark {
                    file: file.to_string(),
                    root: root.clone(),
                    thing: thing_index,
                    key: canonical,
                    argument: false,
                });
            }
        }
        for (name, member) in &thing.arguments {
            if n.arguments.get(name).is_none_or(|m| m.value != member.value) {
                marks.push(Mark {
                    file: file.to_string(),
                    root: root.clone(),
                    thing: thing_index,
                    key: name.clone(),
                    argument: true,
                });
            }
        }
    }
}

/// The manifest's options as written, for D6102's order rule.
fn manifest_order(package: &Package) -> Vec<String> {
    package.manifest.options.iter().map(|(k, _)| k.clone()).collect()
}

// ---- Types (05 §3.3) ------------------------------------------------------------

pub(super) fn type_decls(docs: &[Rc<FileDoc>]) -> Vec<(usize, &TypeDecl)> {
    let mut out = Vec::new();
    for (index, doc) in docs.iter().enumerate() {
        match &doc.file {
            File::Types(types) => out.extend(types.types.iter().map(|d| (index, d))),
            File::Contract(contract) => out.extend(contract.types.iter().map(|d| (index, d))),
            _ => {}
        }
    }
    out
}

fn type_identity(file: &str, name: &str) -> String {
    format!("{file}#type:{name}")
}

/// Lowers `types.dsn` and `contract.dsn` types into the package's type
/// environment, reporting what is wrong with the written types.
fn build_types(docs: &[Rc<FileDoc>], out: &mut Vec<Diagnostic>) -> PackageTypes {
    build_types_in(docs, out, &super::Context::default())
}

fn build_types_in(docs: &[Rc<FileDoc>], out: &mut Vec<Diagnostic>, context: &super::Context) -> PackageTypes {
    let decls = type_decls(docs);
    let mut placeholders = PackageTypes::new();
    placeholders.include_dependencies(context);
    for (_, decl) in &decls {
        placeholders.insert_local(&decl.name, decl.key.as_deref().map(Rc::from), Type::Any);
    }
    let empty = TextMap::empty();
    let mut defs = Vec::new();
    {
        let mut checker = Checker::new(None, &placeholders, &empty);
        checker.loose = false;
        for (index, decl) in &decls {
            let Some(doc) = docs.get(*index) else { continue };
            checker.file = doc.path.clone();
            checker.text = &doc.text;
            let identity = type_identity(&doc.path, &decl.name);
            checker.identity = Some(identity.clone());
            let place = match doc.file {
                File::Contract(_) => Place::Contract,
                _ => Place::TypeFile,
            };
            let def = match &decl.alias {
                Some(alias) => {
                    checker.identity = Some(format!("{identity}/alias"));
                    checker.written_type(alias, place)
                }
                None => {
                    let mut fields = Vec::with_capacity(decl.fields.len());
                    for field in &decl.fields {
                        checker.identity = Some(format!("{identity}/field:{}", field.name));
                        fields.push((Rc::from(field.name.as_str()), checker.written_type(&field.ty, place)));
                    }
                    Type::record(fields)
                }
            };
            defs.push((decl.name.clone(), decl.key.clone(), def));
        }
        out.append(&mut checker.out);
    }
    let mut types = PackageTypes::new();
    types.include_dependencies(context);
    for (name, key, def) in defs {
        types.insert_local(&name, key.as_deref().map(Rc::from), def);
    }
    types
}

impl<'a> Checker<'a> {
    pub(super) fn set_file(&mut self, index: usize) {
        if let Some(doc) = self.model.and_then(|m| m.file(index)) {
            self.file = doc.path.clone();
            self.text = &doc.text;
        }
        self.line = None;
        self.identity = None;
    }

    /// D2408 and D2409 on the package's types.
    fn types_file(&mut self, docs: &'a [Rc<FileDoc>]) {
        for (index, decl) in type_decls(docs) {
            self.set_file(index);
            let Some(doc) = docs.get(index) else { continue };
            let identity = type_identity(&doc.path, &decl.name);
            self.identity = Some(identity.clone());
            if self.type_cycle(&decl.name) {
                self.report(
                    "D2408",
                    format!("`{}` contains itself without a `list`, `map` or `?` on the way.", decl.name),
                    At::TypeDecl(decl),
                );
            }
            if let Some(key) = &decl.key {
                self.identity = Some(format!("{identity}/key"));
                match decl.fields.iter().find(|f| &f.name == key) {
                    None => self.report(
                        "D2409",
                        format!("`{}` has no field `{key}` to key by.", decl.name),
                        At::TypeDecl(decl),
                    ),
                    Some(field) => {
                        let ty = self.local_def(&decl.name).and_then(|d| {
                            self.record_fields(&d)?.iter().find(|f| &*f.name == key).map(|f| f.ty.clone())
                        });
                        let ok = match &ty {
                            Some(t) => {
                                !t.is_optional()
                                    && (matches!(t, Type::Text | Type::Number | Type::Symbols(_))
                                        || matches!(self.expand(t), Type::Symbols(_)))
                            }
                            None => true,
                        };
                        if !ok {
                            self.report(
                                "D2409",
                                format!("The key field `{key}` is text, a number or a symbol union, and never optional."),
                                At::Field(field),
                            );
                        }
                    }
                }
            }
        }
    }

    fn local_def(&self, name: &str) -> Option<Type> {
        self.types.named(&TypeName::local(name)).map(|d| d.definition.clone())
    }

    /// Whether a named type reaches itself through fields, unions and
    /// aliases only (05 §3.3 item 5).
    fn type_cycle(&self, name: &str) -> bool {
        let mut stack: Vec<Type> = self.local_def(name).into_iter().collect();
        let mut seen: Vec<Rc<str>> = Vec::new();
        let mut steps = 0;
        while let Some(ty) = stack.pop() {
            steps += 1;
            if steps > 10_000 {
                return false;
            }
            match ty {
                Type::Named(n) if n.package.is_none() => {
                    if &*n.name == name {
                        return true;
                    }
                    if !seen.contains(&n.name) {
                        seen.push(n.name.clone());
                        stack.extend(self.local_def(&n.name));
                    }
                }
                Type::Record(fields) => stack.extend(fields.iter().map(|f| f.ty.clone())),
                Type::Union(members) => stack.extend(members.iter().cloned()),
                _ => {}
            }
        }
        false
    }

    // ---- Manifest (02 §5) ------------------------------------------------------

    fn manifest(&mut self, written_order: Vec<String>, required: String) {
        let Some(model) = self.model else { return };
        let Some((index, manifest)) = model.manifest else { return };
        self.set_file(index);
        let root = "package.dsn#manifest".to_string();
        self.identity = Some(root.clone());
        let language = model.file(index).and_then(|d| match &d.file {
            File::Package { language, .. } => Some(*language),
            _ => None,
        });
        for required in ["version", "engine"] {
            if !manifest.options.iter().any(|(k, _)| k == required) {
                self.report("D6102", format!("The manifest needs `{required}`."), At::Line);
            }
        }
        let known = ["version", "engine", "entry"];
        let positions: Vec<usize> =
            written_order.iter().filter_map(|k| known.iter().position(|n| n == k)).collect();
        if positions.windows(2).any(|w| w.first() > w.get(1)) {
            self.report(
                "D6102",
                "Manifest items are written in the order `version`, `engine`, `entry`.",
                At::Line,
            );
        }
        for (key, member) in &manifest.options {
            self.identity = Some(format!("{root}/option:{key}"));
            self.line = self.text.find(crate::syntax::SpanKind::Key, member);
            match (key.as_str(), &member.value) {
                ("version", Value::Text(v)) => {
                    if !crate::syntax::lexer::is_version(v, 3) {
                        self.report(
                            "D6104",
                            format!("`{v}` is not a version: write `MAJOR.MINOR.PATCH`, like `1.4.0`."),
                            At::Value(&member.value),
                        );
                    }
                }
                ("engine", Value::Text(v)) => {
                    let major = v.split('.').next().and_then(|m| m.parse::<u32>().ok());
                    if !crate::syntax::lexer::is_version(v, 2) {
                        self.report(
                            "D6101",
                            format!("`{v}` is not an engine requirement `MAJOR.MINOR`."),
                            At::Value(&member.value),
                        );
                    } else if major != language {
                        self.report(
                            "D6105",
                            format!(
                                "The engine major of `{v}` differs from `desen {}`.",
                                language.unwrap_or(0)
                            ),
                            At::Value(&member.value),
                        );
                    } else if **v != *required {
                        let fix = Fix {
                            label: format!("Write `engine: \"{required}\"`"),
                            edits: vec![Edit {
                                op: EditOp::Replace,
                                target: format!("{root}/option:engine"),
                                value: Some(format!("\"{required}\"")),
                                field: None,
                                index: None,
                                name: None,
                                location: None,
                            }],
                        };
                        let mut d = Diagnostic::new(
                            "D6101",
                            format!("The package requires engine `{required}`, not `{v}`."),
                        )
                        .in_file(self.file.clone())
                        .with_identity(format!("{root}/option:engine"))
                        .with_fix(fix);
                        if let Some(location) = self.locate(At::Value(&member.value)) {
                            d = d.at(location);
                        }
                        self.out.push(d);
                    }
                }
                ("entry", Value::Symbol(name)) => self.entry_screen(name, &member.value),
                ("entry", Value::Expr(n)) if matches!(**n, Node::Qualified { .. }) => {
                    self.report("D6106", "`entry` names a screen of this package.", At::Value(&member.value));
                }
                (_, value) => {
                    self.report("D2406", format!("`{key}` takes a text."), At::Value(value));
                }
            }
        }
        if let Some(uses) = &manifest.uses {
            for u in &uses.entries {
                self.identity = Some(format!("{root}/uses:{}", u.alias));
                if u.alias == "desen" {
                    self.report("D6107", "`desen` cannot be a `uses` alias.", At::Line);
                } else if !crate::syntax::lexer::is_pin(&u.pin) {
                    self.report("D6107", format!("`{}` is not a pin `owner/name@x.y.z`.", u.pin), At::Line);
                }
            }
        }
    }

    fn routes(&mut self) {
        let Some(model) = self.model else { return };
        let mut patterns = BTreeMap::new();
        for (index, tree) in model.trees.iter().enumerate() {
            if tree.kind != FileKind::Screen {
                continue;
            }
            let Some(info) = tree.info(tree.root()) else { continue };
            let Some(member) = info.thing.property("navigation.route") else { continue };
            let Value::Text(route) = &member.value else { continue };
            self.file = model.files[tree.file].path.clone();
            self.text = &model.files[tree.file].text;
            let site = Site { tree: index, thing: tree.root() };
            let path = route.trim_end_matches('/');
            let key = if path.is_empty() { "/" } else { path };
            if patterns.insert(key.to_string(), index).is_some() {
                self.report_line(
                    "D3403",
                    "Two screens have the same route pattern.",
                    info,
                    "navigation.route",
                );
            }
            if route.as_ref() != "*" && (!route.starts_with('/') || route.contains(['?', '#'])) {
                self.report_line(
                    "D3402",
                    "A route is a slash-separated path or a lone wildcard.",
                    info,
                    "navigation.route",
                );
            }
            for name in route.split('/').filter_map(|part| part.strip_prefix(':')) {
                let found = info
                    .decls
                    .iter()
                    .enumerate()
                    .find(|(_, d)| d.kind == DeclKind::Parameter && d.name.as_ref() == name);
                let valid = found.is_some_and(|(i, _)| {
                    let mut ty = self.decl_type(site, i);
                    for _ in 0..16 {
                        ty = self.expand(&ty);
                        if let Type::Optional(inner) = ty {
                            ty = (*inner).clone();
                        } else {
                            break;
                        }
                    }
                    matches!(ty, Type::Text | Type::Number | Type::Boolean | Type::Symbols(_))
                });
                if !valid {
                    self.report_line("D3402", format!("Route segment `:{name}` must name a text, number, boolean or symbol-union parameter."), info, "navigation.route");
                }
            }
        }
    }

    fn entry_screen(&mut self, name: &str, at: &Value) {
        let Some(model) = self.model else { return };
        let Some(index) = model.screen(name) else {
            if model.template(name).is_some() || !model.screen_may_be_unparsed(name) {
                self.report("D6106", format!("`{name}` is not a screen of this package."), At::Value(at));
            }
            return;
        };
        let Some(root) = model.root(index) else { return };
        let root = Site { tree: index, thing: root };
        let Some(decls) = model.root_params(index) else { return };
        let required: Vec<String> = decls
            .iter()
            .enumerate()
            .filter(|(_, d)| d.kind == DeclKind::Parameter && d.entry.value.is_none())
            .filter(|(i, _)| !self.decl_type(root, *i).is_optional())
            .map(|(_, d)| format!("`${}`", d.name))
            .collect();
        if !required.is_empty() {
            self.report(
                "D6106",
                format!(
                    "The entry screen `{name}` opens with no arguments, but it requires {}.",
                    required.join(", ")
                ),
                At::Value(at),
            );
        }
    }

    // ---- Things (03) -------------------------------------------------------------

    fn page_placements(&mut self) {
        let Some(model) = self.model else { return };
        for (index, doc) in model.files.iter().enumerate() {
            let File::Page(page) = &doc.file else { continue };
            self.set_file(index);
            for (name, position) in &page.placements {
                self.identity = Some(format!("{}#page:{}@placements:{name}", doc.path, page.name));
                if !position.x.is_finite() || !position.y.is_finite() {
                    self.report(
                        "D2406",
                        "A canvas placement has finite x and y coordinates.",
                        At::Placement(position),
                    );
                }
                if page.tree(name).is_none() {
                    self.report(
                        "D1007",
                        format!("This page has no top-level thing named `{name}` to place."),
                        At::Placement(position),
                    );
                }
            }
        }
    }

    /// A page's roots are siblings; only marked definitions share the
    /// package-wide screen/template namespace.
    fn root_names(&mut self) {
        let Some(model) = self.model else { return };
        let mut siblings: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        let mut definitions: BTreeMap<_, Vec<usize>> = BTreeMap::new();
        for (index, tree) in model.trees.iter().enumerate() {
            siblings.entry((tree.file, tree.name.as_str())).or_default().push(index);
            if matches!(tree.kind, FileKind::Screen | FileKind::Template) {
                definitions.entry(tree.name.as_str()).or_default().push(index);
            }
        }
        for group in siblings.values().filter(|group| group.len() > 1) {
            for index in group {
                let tree = &model.trees[*index];
                let Some(info) = tree.info(tree.root()) else { continue };
                self.set_file(tree.file);
                self.identity = Some(info.identity.clone());
                self.report(
                    "D1008",
                    format!("This page has another top-level thing named `{}`.", tree.name),
                    At::Thing(info.thing),
                );
            }
        }
        for group in definitions.values().filter(|group| group.len() > 1) {
            for index in group {
                let tree = &model.trees[*index];
                let Some(info) = tree.info(tree.root()) else { continue };
                self.set_file(tree.file);
                self.identity = Some(info.identity.clone());
                let role =
                    if tree.kind == FileKind::Screen { "structure.screen" } else { "structure.template" };
                self.report_line(
                    "D1105",
                    format!("A screen or template named `{}` is already declared.", tree.name),
                    info,
                    role,
                );
            }
        }
    }

    pub(super) fn tree(&mut self, index: usize) {
        let Some(model) = self.model else { return };
        let Some(tree) = model.tree(index) else { return };
        self.set_file(tree.file);
        let root = tree.root();
        // Screen and template names (01 §4.3).
        if let Some(info) = tree.info(root)
            && matches!(tree.kind, FileKind::Screen | FileKind::Template)
        {
            self.identity = Some(info.identity.clone());
            let name = tree.name.as_str();
            if matches!(name, "back" | "url" | "else") || self.bad_member_name(name) {
                self.report(
                    "D1005",
                    format!("A screen or template cannot be named `{name}`."),
                    At::Thing(info.thing),
                );
            }
        }
        for id in 0..tree.things.len() {
            let id = u32::try_from(id).unwrap_or(u32::MAX);
            let Some(info) = tree.info(id) else { continue };
            // Things outside the tree (unreachable arena entries) are skipped.
            if id != root && info.parent.is_none() {
                continue;
            }
            self.thing(Site { tree: index, thing: id }, tree.kind, id == root);
        }
    }

    fn thing(&mut self, site: Site, kind: FileKind, is_root: bool) {
        let Some(model) = self.model else { return };
        let Some(info) = model.thing(site.tree, site.thing) else { return };
        let thing = info.thing;
        self.identity = Some(info.identity.clone());
        self.line = self.text.find(crate::syntax::SpanKind::Thing, thing);
        if thing.name == "_" {
            self.report("D1005", "`_` cannot be the name of a thing.", At::Thing(thing));
        }
        self.siblings(site, info);
        self.roles(site, info, kind, is_root);
        self.arguments(site, info);
        let mut events: Vec<(String, Vec<Value>, &Member)> = Vec::new();
        // Leaves set by the lines, with the line's coverage (schema/00 §7.4).
        let mut covered: Vec<(&'static str, usize, &str)> = Vec::new();
        for (key, member) in &thing.properties {
            self.identity = Some(member_identity(&info.identity, key));
            self.line = self.text.find(crate::syntax::SpanKind::Key, member);
            match self.property(key, member, Some(site)) {
                Some(super::keys::KeyForm::Event { entry, args }) => {
                    events.push((entry.path.to_string(), filled(entry, &args), member));
                }
                Some(super::keys::KeyForm::Plain(entry)) => {
                    let leaves: Vec<&'static str> = match entry.class {
                        crate::schema::Class::Leaf | crate::schema::Class::ModeGroup => vec![entry.path],
                        crate::schema::Class::Group | crate::schema::Class::Alias => entry.covers.to_vec(),
                        _ => Vec::new(),
                    };
                    let coverage = leaves.len();
                    for leaf in leaves {
                        if let Some((_, _, other)) =
                            covered.iter().find(|(l, c, _)| *l == leaf && *c == coverage)
                        {
                            self.report(
                                "D2103",
                                format!("`{key}` and `{other}` both set `{leaf}` with the same coverage."),
                                At::Key(member),
                            );
                            break;
                        }
                        covered.push((leaf, coverage, key));
                    }
                }
                _ => {}
            }
        }
        // D3707: two keys of one layer that select the same event.
        for (i, (path, args, member)) in events.iter().enumerate() {
            if events.iter().take(i).any(|(p, a, _)| p == path && a == args) {
                self.identity = Some(member_identity(&info.identity, path));
                self.report(
                    "D3707",
                    format!("Another `{path}` key of this thing selects the same event."),
                    At::Key(member),
                );
            }
        }
        self.identity = Some(info.identity.clone());
        self.line = self.text.find(crate::syntax::SpanKind::Thing, thing);
        if is_root {
            self.example_coverage(site, info);
        }
        self.accessibility(site, info);
    }

    fn siblings(&mut self, site: Site, info: &ThingInfo<'_>) {
        let Some(tree) = self.model.and_then(|m| m.tree(site.tree)) else { return };
        let mut seen: Vec<&str> = Vec::new();
        for child in &info.thing.children {
            let Some(c) = tree.info(child.0) else { continue };
            if seen.contains(&c.thing.name.as_str()) {
                self.report_id(
                    "D1008",
                    format!("`{}` has another child named `{}`.", info.thing.name, c.thing.name),
                    At::Thing(c.thing),
                    &c.identity,
                );
            }
            seen.push(&c.thing.name);
        }
    }

    /// Reports a rule about the thing's `key` line: the line is where the
    /// diagnostic points and the node it names (10 §2.2 items 3–4), so a
    /// command that writes the line sees the error as its own (08 §8.4
    /// item 1). A thing without the line is named itself.
    fn report_line(
        &mut self,
        code: &'static str,
        message: impl Into<String>,
        info: &ThingInfo<'_>,
        key: &str,
    ) {
        match info.thing.property(key) {
            Some(member) => {
                let identity = member_identity(&info.identity, key);
                self.report_id(code, message, At::Key(member), &identity);
            }
            None => self.report(code, message, At::Thing(info.thing)),
        }
    }

    fn roles(&mut self, site: Site, info: &ThingInfo<'_>, kind: FileKind, is_root: bool) {
        let thing = info.thing;
        let has = |key: &str| thing.property(key);
        let template_flag = matches!(has("structure.template").map(|m| &m.value), Some(Value::Boolean(true)));
        let screen_flag = matches!(has("structure.screen").map(|m| &m.value), Some(Value::Boolean(true)));
        let instance = has("structure.instance").is_some();
        let definition_root = is_root && matches!(kind, FileKind::Screen | FileKind::Template);
        let template_root = is_root && kind == FileKind::Template;
        if template_root && !template_flag {
            self.report_line(
                "D3013",
                "The root of a `templates/` file carries `structure.template: true`.",
                info,
                "structure.template",
            );
        }
        if template_flag && !template_root {
            self.report_line(
                "D3013",
                "Only the root of a `templates/` file is a template.",
                info,
                "structure.template",
            );
        }
        if screen_flag && (!is_root || kind == FileKind::Template || template_flag) {
            self.report_line(
                "D3013",
                "A screen must be a top-level page thing and cannot also be a template.",
                info,
                "structure.screen",
            );
        }
        if definition_root && instance {
            self.report_line(
                "D3014",
                "A screen or template definition cannot be an instance.",
                info,
                "structure.instance",
            );
        }
        if definition_root && has("structure.each").is_some() {
            self.report_line(
                "D3302",
                "A screen or template definition is never repeated.",
                info,
                "structure.each",
            );
        }
        if is_root && kind == FileKind::Screen && has("existence.mounted").is_some() {
            self.report_line(
                "D3012",
                "A screen root is mounted by navigation, not by `existence.mounted`.",
                info,
                "existence.mounted",
            );
        }
        if has("structure.parameters").is_some() {
            if instance {
                self.report_line(
                    "D3008",
                    "An instance takes arguments; it does not declare parameters.",
                    info,
                    "structure.parameters",
                );
            } else if !definition_root {
                self.report_line(
                    "D3015",
                    "Only the root of a template or screen declares parameters.",
                    info,
                    "structure.parameters",
                );
            }
        }
        if instance && has("events.custom").is_some() {
            self.report_line(
                "D3008",
                "An instance cannot declare custom events; its template declares them.",
                info,
                "events.custom",
            );
        }
        if !definition_root && has("structure.example").is_some() {
            self.report_line(
                "D3801",
                "Only the root of a template or screen has a `structure.example`.",
                info,
                "structure.example",
            );
        }
        if kind != FileKind::Screen {
            if has("state.persistence").is_some() {
                self.report_line(
                    "D3007",
                    "Only a screen subtree can persist state.",
                    info,
                    "state.persistence",
                );
            }
            if has("data.binding").is_some() {
                self.report_line("D3006", "Only screens bind data sources.", info, "data.binding");
            }
        }
        for key in ["navigation.route", "navigation.transition", "system.window.title"] {
            if has(key).is_some() && !(is_root && kind == FileKind::Screen) {
                self.report_line("D3401", format!("`{key}` is written only on a screen root."), info, key);
            }
        }
        let placeholder =
            ["structure.slot", "structure.slot.placeholder"].into_iter().find(|key| has(key).is_some());
        if let Some(key) = placeholder {
            if kind != FileKind::Template {
                self.report_line("D3301", "A slot placeholder stands only in a template subtree.", info, key);
            } else if instance {
                self.report_line("D3307", "An instance root cannot be a slot placeholder.", info, key);
            }
        }
        let _ = site;
    }

    // ---- Instances and arguments (03 §4.2) ----------------------------------------------

    fn arguments(&mut self, site: Site, info: &ThingInfo<'_>) {
        let thing = info.thing;
        let cx_for = |site: Site| {
            let mut cx = Cx::new(Some(site), EventTy::Missing).reactive(true);
            cx.limits.own = Some((site, "An instance argument"));
            cx
        };
        let template = info
            .instance
            .as_ref()
            .and_then(|name| self.model.and_then(|m| m.template(name).and_then(|i| Some((i, m.root(i)?)))));
        let foreign = info
            .instance
            .as_deref()
            .and_then(|name| self.model.and_then(|model| model.context.parameters(name)));
        if template.is_none() && foreign.is_none() {
            if let Some(qualified) = info.instance.as_deref()
                && let Some((alias, name)) = qualified.split_once("::")
                && self
                    .model
                    .and_then(|model| model.context.source(alias))
                    .is_some_and(|source| source.interface_known)
            {
                self.report_line(
                    "D2406",
                    format!("The dependency `{alias}` has no template `{name}`."),
                    info,
                    "structure.instance",
                );
            }
            for (name, member) in &thing.arguments {
                self.identity = Some(member_identity(&info.identity, name));
                if info.instance.is_none() {
                    self.report(
                        "D3009",
                        format!("`{name}:` is an argument, but `{}` is not an instance.", thing.name),
                        At::Key(member),
                    );
                }
                let cx = cx_for(site);
                if !member.value.is_none() {
                    self.expr(&member.value, None, &cx);
                }
            }
            return;
        };
        let root = template.map(|(tree, thing)| Site { tree, thing });
        let declarations: Vec<&crate::syntax::node::DeclEntry> = match (root, foreign.as_ref()) {
            (Some(root), _) => self
                .model
                .and_then(|model| model.root_params(root.tree))
                .unwrap_or(&[])
                .iter()
                .map(|declaration| declaration.entry)
                .collect(),
            (_, Some((_, parameters))) => parameters.iter().map(|(entry, _, _)| entry).collect(),
            _ => Vec::new(),
        };
        let params: Vec<(usize, Rc<str>, bool, bool)> = declarations
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let bind = matches!(entry.ty.as_ref().and_then(Value::as_node), Some(Node::TBind { .. }));
                (index, entry.name.clone(), bind, entry.value.is_some())
            })
            .collect();
        let mut bind_paths = super::lvalues::BindPaths::default();
        for (name, member) in &thing.arguments {
            self.identity = Some(member_identity(&info.identity, name));
            self.line = self.text.find(crate::syntax::SpanKind::Key, member);
            let Some((index, _, bind, has_default)) =
                params.iter().find(|(_, n, _, _)| &**n == name.as_str())
            else {
                let template = info.instance.as_deref().unwrap_or("");
                self.report(
                    "D3009",
                    format!("The template `{template}` has no parameter `${name}`."),
                    At::Key(member),
                );
                self.expr(&member.value, None, &cx_for(site));
                continue;
            };
            if self.whole_none(&member.value, "argument") {
                continue;
            }
            let ty = match (root, foreign.as_ref()) {
                (Some(root), _) => self.decl_type(root, *index),
                (_, Some((scope, parameters))) => crate::compile::qualify_type(&parameters[*index].1, scope),
                _ => unreachable!("an instance interface was resolved"),
            };
            let cx = cx_for(site);
            let paginates = match (root, foreign.as_ref()) {
                (Some(root), _) => self.parameter_paginates(root, *index),
                (_, Some((_, parameters))) => parameters[*index].2,
                _ => false,
            };
            self.pagination_argument(paginates, &member.value, &cx);
            if *bind {
                self.bind_argument(name, &member.value, &ty, &cx);
                if let Some(previous) = bind_paths.insert(&member.value, name, self.types, &self.statics) {
                    self.report(
                        "D1103",
                        format!("The bind arguments `{previous}` and `{name}` overlap the same host cell."),
                        At::Value(&member.value),
                    );
                }
                continue;
            }
            let required = !has_default && !ty.is_optional();
            let expected = if required { ty } else { Type::optional(ty) };
            if matches!(member.value.as_node(), Some(n) if n.is_action()) {
                self.report("D2707", "An argument is a value, not an action.", At::Value(&member.value));
                continue;
            }
            self.expr(&member.value, Some(&expected), &cx);
            if let Some(declaration) = declarations.get(*index) {
                self.parameter_value_scoped(
                    declaration,
                    &member.value,
                    Some(site),
                    foreign.as_ref().map(|(scope, _)| scope.as_ref()),
                );
            }
        }
        self.identity = Some(info.identity.clone());
        self.line = self.text.find(crate::syntax::SpanKind::Thing, thing);
        for (index, name, _, has_default) in &params {
            if *has_default || thing.arguments.contains_key(&**name) {
                continue;
            }
            let ty = match (root, foreign.as_ref()) {
                (Some(root), _) => self.decl_type(root, *index),
                (_, Some((scope, parameters))) => crate::compile::qualify_type(&parameters[*index].1, scope),
                _ => unreachable!("an instance interface was resolved"),
            };
            if !ty.is_optional() {
                self.report(
                    "D3001",
                    format!(
                        "The instance needs the argument `{name}` of `{}`.",
                        info.instance.as_deref().unwrap_or("")
                    ),
                    At::Thing(thing),
                );
            }
        }
    }

    /// A `bind` argument: an lvalue of the parameter's exact type (03 §4.3).
    fn bind_argument(&mut self, name: &str, value: &Value, ty: &Type, cx: &Cx) {
        self.observe_scope(value, Some(ty), cx, None);
        let lvalue = {
            let mut at = value;
            loop {
                match at.as_node() {
                    Some(Node::Var { .. }) => break true,
                    Some(
                        Node::Member { target, .. }
                        | Node::Index { target, .. }
                        | Node::Select { target, .. },
                    ) => at = target,
                    _ => break false,
                }
            }
        };
        let got = self.lvalue(value, cx);
        if !lvalue {
            self.report(
                "D3002",
                format!("`{name}` is a `bind` parameter; its argument is a `$` lvalue, not a value."),
                At::Value(value),
            );
            return;
        }
        let covariant = matches!(ty.non_optional(), Type::Symbol | Type::Any);
        let ok = got == Type::Any
            || if covariant {
                self.assignable(&got, ty)
            } else {
                crate::types::equivalent(&got, ty, self.types)
            };
        if !ok {
            self.report(
                "D3002",
                format!("`{name}` binds a `{ty}`; this lvalue is a `{got}`."),
                At::Value(value),
            );
        }
    }

    /// The record of `navigate` and `open`: a screen's arguments (03 §12).
    pub fn arguments_record(&mut self, at: &Value, screen: usize, record: Option<&Value>, cx: &Cx) {
        let Some(model) = self.model else { return };
        let Some(root) = model.root(screen) else { return };
        let root = Site { tree: screen, thing: root };
        let Some(decls) = model.root_params(screen) else { return };
        let params: Vec<(usize, Rc<str>, bool)> = decls
            .iter()
            .enumerate()
            .filter(|(_, d)| d.kind == DeclKind::Parameter)
            .map(|(i, d)| (i, d.name.clone(), d.entry.value.is_some()))
            .collect();
        let entries: Vec<(Rc<str>, Value)> = match record {
            None => Vec::new(),
            Some(Value::Record(r)) => r.entries().to_vec(),
            Some(v) => match v.as_node() {
                Some(Node::Record { entries }) => entries.clone(),
                _ => {
                    self.expr(v, None, cx);
                    return;
                }
            },
        };
        for (name, value) in &entries {
            match params.iter().find(|(_, n, _)| n == name) {
                Some((index, _, _)) => {
                    let ty = self.decl_type(root, *index);
                    self.expr(value, Some(&Type::optional(ty)), cx);
                }
                None => {
                    self.report("D3009", format!("The screen has no parameter `${name}`."), At::Value(value));
                    self.expr(value, None, cx);
                }
            }
        }
        for (index, name, has_default) in &params {
            if *has_default || entries.iter().any(|(n, _)| n == name) {
                continue;
            }
            if !self.decl_type(root, *index).is_optional() {
                self.report("D3001", format!("The screen needs the argument `{name}`."), At::Value(at));
            }
        }
    }

    /// D3804: a required parameter that an example gives no value (`none`
    /// gives none, 03 §6 item 9) and whose
    /// type has no zero value (03 §6 item 9), once for each example; a root
    /// without examples is drawn once without arguments.
    fn example_coverage(&mut self, site: Site, info: &ThingInfo<'_>) {
        let line = info.thing.property("structure.example").map(|m| &m.value);
        let items = line.and_then(list_items).unwrap_or_default();
        // Each example's name and the parameters it gives values.
        type Given = (Option<Rc<str>>, Vec<Rc<str>>);
        let examples: Vec<Given> = if items.is_empty() {
            let given = line.and_then(record_entries).unwrap_or_default();
            vec![(None, given_values(given))]
        } else {
            items
                .iter()
                .filter_map(record_entries)
                .map(|example| {
                    let get = |name: &str| example.iter().find(|(k, _)| &**k == name).map(|(_, v)| v);
                    let name = match get("name") {
                        Some(Value::Symbol(name)) => Some(name.clone()),
                        _ => None,
                    };
                    let given = get("arguments").and_then(record_entries).unwrap_or_default();
                    (name, given_values(given))
                })
                .collect()
        };
        for (index, decl) in info.decls.iter().enumerate() {
            if decl.kind != DeclKind::Parameter || decl.entry.value.is_some() {
                continue;
            }
            let missing: Vec<&Option<Rc<str>>> = examples
                .iter()
                .filter(|(_, given)| !given.contains(&decl.name))
                .map(|(name, _)| name)
                .collect();
            if missing.is_empty() {
                continue;
            }
            let ty = self.decl_type(site, index);
            if ty.is_optional() || crate::types::zero_value(&ty, self.types).is_some() {
                continue;
            }
            for name in missing {
                let drawing = match name {
                    Some(name) => format!("the example `{name}`"),
                    None => "the drawing".to_string(),
                };
                self.report(
                    "D3804",
                    format!(
                        "`${}` has no example value and no zero value, so {drawing} shows no children.",
                        decl.name
                    ),
                    At::Entry(decl.entry),
                );
            }
        }
    }

    // ---- Recursion (03 §10) ---------------------------------------------------------

    fn recursion(&mut self) {
        let Some(model) = self.model else { return };
        // Unguarded edges template → template.
        let mut edges: BTreeMap<usize, Vec<(usize, u32)>> = BTreeMap::new();
        for (index, tree) in model.trees.iter().enumerate() {
            if tree.kind != FileKind::Template {
                continue;
            }
            for (id, info) in tree.things.iter().enumerate() {
                let id = u32::try_from(id).unwrap_or(u32::MAX);
                let Some(target) = info.instance.as_ref().and_then(|n| model.templates.get(&**n)) else {
                    continue;
                };
                let guarded = tree.chain(id).into_iter().any(|a| {
                    tree.info(a).is_some_and(|t| {
                        t.each.is_some()
                            || t.thing
                                .property("existence.mounted")
                                .is_some_and(|m| !matches!(m.value, Value::Boolean(true)))
                    })
                });
                if !guarded {
                    edges.entry(index).or_default().push((*target, id));
                }
            }
        }
        for (&start, list) in &edges {
            for &(next, id) in list {
                if reaches(&edges, next, start) {
                    let Some(tree) = model.tree(start) else { continue };
                    let Some(info) = tree.info(id) else { continue };
                    self.set_file(tree.file);
                    let Some(member) = info.thing.property("structure.instance") else { continue };
                    self.identity = Some(member_id(info, "structure.instance"));
                    self.report(
                        "D3303",
                        "This instance places its own template again with no `structure.each` or `existence.mounted` to stop it.",
                        At::Key(member),
                    );
                }
            }
        }
    }

    /// D3103: a persistence key used twice in the package.
    fn persistence_keys(&mut self) {
        let Some(model) = self.model else { return };
        let mut seen: Vec<Rc<str>> = Vec::new();
        for tree in &model.trees {
            for info in &tree.things {
                let Some(member) = info.thing.property("state.persistence") else { continue };
                let Some(Node::Declarations { entries }) = member.value.as_node() else { continue };
                for entry in entries {
                    let Some(key) = &entry.key else { continue };
                    if seen.contains(key) {
                        self.set_file(tree.file);
                        let identity =
                            entry_identity(&member_id(info, "state.persistence"), &entry.name, true);
                        self.report_id(
                            "D3103",
                            format!("The persistence key `{key}` is used twice in this package."),
                            At::Entry(entry),
                            &identity,
                        );
                    } else {
                        seen.push(key.clone());
                    }
                }
            }
        }
    }

    fn normal_form(&mut self, marks: &[Mark]) {
        let Some(model) = self.model else { return };
        for mark in marks {
            let Some(tree_index) = model
                .trees
                .iter()
                .position(|t| t.name == mark.root && model.file(t.file).is_some_and(|d| d.path == mark.file))
            else {
                continue;
            };
            let Some(tree) = model.tree(tree_index) else { continue };
            let Some(info) = tree.info(mark.thing) else { continue };
            self.set_file(tree.file);
            let member = if mark.argument {
                info.thing.arguments.get(&mark.key)
            } else {
                info.thing.property(&mark.key)
            };
            let identity = member_identity(&info.identity, &mark.key);
            let text = member.and_then(|m| crate::syntax::format_value(&mark.key, &m.value, true));
            let mut d = Diagnostic::new(
                "D6202",
                format!(
                    "This line is not in normal form; its normal form is written `{}`.",
                    text.clone().unwrap_or_default()
                ),
            )
            .in_file(self.file.clone())
            .with_identity(identity.clone());
            if let Some(location) = member.and_then(|m| self.text.find(crate::syntax::SpanKind::Key, m)) {
                d = d.at(location);
            }
            if let Some(text) = text {
                d = d.with_fix(Fix {
                    label: "Write the normal form".to_string(),
                    edits: vec![Edit {
                        op: EditOp::Replace,
                        target: identity,
                        value: Some(text),
                        field: None,
                        index: None,
                        name: None,
                        location: None,
                    }],
                });
            }
            self.out.push(d);
        }
    }

    /// D6204: a file whose document has no normal form.
    fn unprintable(&mut self, docs: &[Rc<FileDoc>]) {
        for doc in docs {
            if !doc.text.text().is_empty() {
                continue;
            }
            self.out.push(
                Diagnostic::new("D6204", format!("`{}` holds a node that has no canonical text.", doc.path))
                    .in_file(doc.path.clone()),
            );
        }
    }

    // ---- Accessibility (schema/05 A7) ------------------------------------------------

    fn accessibility(&mut self, site: Site, info: &ThingInfo<'_>) {
        let Some(model) = self.model else { return };
        let Some(tree) = model.tree(site.tree) else { return };
        // The template layer of an instance root adds its lines.
        let template = info.instance.as_ref().and_then(|n| model.template(n));
        let line = |key: &str| -> Option<&Value> {
            info.thing
                .property(key)
                .map(|m| &m.value)
                .or_else(|| template.and_then(|t| model.root_line(t, key)).map(|m| &m.value))
        };
        let has = |key: &str| {
            info.thing.property(key).is_some() || template.is_some_and(|t| model.root_has(t, key))
        };
        const INTERACTIVE: [&str; 19] = [
            "button",
            "link",
            "checkbox",
            "radio",
            "switch",
            "slider",
            "spinbutton",
            "textbox",
            "searchbox",
            "combobox",
            "listbox",
            "option",
            "menuitem",
            "menuitemcheckbox",
            "menuitemradio",
            "tab",
            "treeitem",
            "gridcell",
            "button",
        ];
        const BY_CONTENT: [&str; 17] = [
            "button",
            "link",
            "checkbox",
            "radio",
            "switch",
            "tab",
            "option",
            "menuitem",
            "menuitemcheckbox",
            "menuitemradio",
            "treeitem",
            "cell",
            "gridcell",
            "columnheader",
            "rowheader",
            "heading",
            "tooltip",
        ];
        let role = match line("accessibility.role") {
            Some(Value::Symbol(r)) => Some(r.clone()),
            Some(_) => return,
            None => None,
        };
        let focusable = match line("interaction.focus.focusable") {
            Some(Value::Boolean(b)) => *b,
            Some(Value::Symbol(_)) | None => line("input.value").is_some(),
            Some(_) => return,
        };
        let interactive = role.as_deref().is_some_and(|r| INTERACTIVE.contains(&r));
        if focusable || interactive {
            let labelled = match line("accessibility.label") {
                None => false,
                Some(Value::Text(t)) => !t.trim().is_empty(),
                Some(_) => return,
            };
            let named_by_content = role.as_deref().is_some_and(|r| BY_CONTENT.contains(&r));
            if !labelled && !has("accessibility.relations.labelled-by") {
                let content = if named_by_content {
                    let text =
                        template.and_then(|t| model.root_line(t, "content.text.value")).map(|m| &m.value);
                    self.subtree_text(tree, site.thing, text)
                } else {
                    Some(false)
                };
                if content == Some(false) {
                    self.report("D5002", format!("`{}` can be focused or used, but it has no accessible name; give it `accessibility.label`.", info.thing.name), At::Thing(info.thing));
                }
            }
        }
        let pressable =
            ["interaction.pointer.click", "interaction.pointer.press", "interaction.pointer.double-click"]
                .iter()
                .any(|k| has(k));
        let shows = [
            "content.text.value",
            "content.vector",
            "content.vector.source",
            "content.image",
            "content.image.source",
        ]
        .iter()
        .any(|k| has(k));
        if pressable && shows && !focusable && !interactive {
            let reachable = tree.chain(site.thing).into_iter().skip(1).any(|a| {
                tree.info(a).is_some_and(|t| {
                    matches!(
                        t.thing.property("interaction.focus.focusable").map(|m| &m.value),
                        Some(Value::Boolean(true))
                    )
                })
            });
            if !reachable {
                self.report(
                    "D5006",
                    format!("`{}` reacts to a press but no keyboard can reach it; make it focusable or give it an interactive role.", info.thing.name),
                    At::Thing(info.thing),
                );
            }
        }
    }

    /// Whether some effectively visible descendant-or-self shows non-empty
    /// text; `None` when a text is not a constant.
    fn subtree_text(
        &self,
        tree: &super::model::TreeDoc<'_>,
        id: u32,
        template_text: Option<&Value>,
    ) -> Option<bool> {
        let mut stack = vec![id];
        let mut unknown = false;
        let mut guard = 0;
        // `Some(true)` for a constant non-empty text, `None` for no text,
        // and an unknown mark for a text that is not a constant.
        let check = |value: Option<&Value>, unknown: &mut bool| match value {
            Some(Value::Text(t)) if !t.trim().is_empty() => Some(true),
            Some(Value::Text(_)) | None => None,
            Some(_) => {
                *unknown = true;
                None
            }
        };
        if let Some(found) = check(template_text, &mut unknown) {
            return Some(found);
        }
        while let Some(at) = stack.pop() {
            guard += 1;
            if guard > 10_000 {
                return None;
            }
            let Some(info) = tree.info(at) else { continue };
            if matches!(
                info.thing.property("existence.visible").map(|m| &m.value),
                Some(Value::Boolean(false))
            ) {
                continue;
            }
            if let Some(found) =
                check(info.thing.property("content.text.value").map(|m| &m.value), &mut unknown)
            {
                return Some(found);
            }
            if info.instance.is_some() {
                unknown = true;
            }
            stack.extend(info.thing.children.iter().map(|c| c.0));
        }
        if unknown { None } else { Some(false) }
    }
}

/// An event key's filters with defaults filled in, as canonical texts.
fn filled(entry: &crate::schema::SchemaEntry, args: &[Value]) -> Vec<Value> {
    entry
        .arguments
        .iter()
        .enumerate()
        .map(|(i, a)| match args.get(i) {
            Some(v) => v.clone(),
            None => crate::syntax::parse_expr(a.default).unwrap_or(Value::None),
        })
        .collect()
}

fn reaches(edges: &BTreeMap<usize, Vec<(usize, u32)>>, from: usize, to: usize) -> bool {
    let mut stack = vec![from];
    let mut seen = Vec::new();
    while let Some(at) = stack.pop() {
        if at == to {
            return true;
        }
        if seen.contains(&at) {
            continue;
        }
        seen.push(at);
        if let Some(next) = edges.get(&at) {
            stack.extend(next.iter().map(|(t, _)| *t));
        }
    }
    false
}

/// The fields of an example's arguments that give a value: `none` is no
/// value (03 §6 item 9).
fn given_values(fields: Vec<(Rc<str>, Value)>) -> Vec<Rc<str>> {
    fields.into_iter().filter(|(_, v)| !v.is_none()).map(|(k, _)| k).collect()
}
