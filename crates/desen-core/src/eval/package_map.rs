//! A package document as its runtime value (spec 08 §1–§2): `desen::Package`
//! and its node records, field by field in the order 08 §1 writes them
//! (the order `expr` values are stored in too, 08 §1.1 item 5), and back.
//!
//! Nodes are records; a member's value stays what it is, a plain value or
//! an `expr` node (08 §2.1). Maps keyed by name are in key order and a
//! thing's properties in canonical key order (08 §3), as the parser leaves
//! them. An absent optional node or note is `none` (08 §1.5 item 3).
//!
//! Reading a value back is what `format-package` needs: the `.dsn`
//! document, and the paths and contents of the assets and vendored files.
//! A value that does not fit `desen::Package` is R7006, as a failed cast
//! of the argument would be; one that fits but has no normal form (08 §5.2)
//! reads as [`Unfit::Unprintable`].

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

use crate::base::archive::is_valid_path;
use crate::syntax::document::{
    Asset, AssetFormat, Axis, CanvasPlacement, Collection, Content, Contract, DesignPage, Field, FileNote,
    LineNote, Manifest, Member, MemberDecl, ModeValue, Note, Package, Param, Rename, Sample, Section, Thing,
    ThingId, ThingTree, TypeDecl, TypeFile, Use, VarEntry,
};
use crate::syntax::folder::{Folder, Vendored};
use crate::syntax::lexer::{is_name, is_pin};
use crate::value::{Expr, List, Record, Value};

// Only exact roots produced by this writer can carry file snapshots. Weak
// identities neither keep documents alive nor transfer to edited record copies.
const WRITTEN_SIZE: usize = 4;

thread_local! {
    static WRITTEN: RefCell<Vec<Weak<Record>>> = const { RefCell::new(Vec::new()) };
}

#[cfg(test)]
thread_local! {
    pub(crate) static TREE_VALUES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

fn written(document: Value) -> Value {
    if let Value::Record(record) = &document {
        WRITTEN.with(|roots| {
            let mut roots = roots.borrow_mut();
            roots.retain(|root| root.strong_count() != 0);
            roots.insert(0, Rc::downgrade(record));
            roots.truncate(WRITTEN_SIZE);
        });
    }
    document
}

pub(crate) fn has_snapshot(document: &Rc<Record>) -> bool {
    WRITTEN.with(|roots| roots.borrow().iter().any(|root| root.ptr_eq(&Rc::downgrade(document))))
}

fn record(fields: Vec<(&str, Value)>) -> Value {
    Value::record(fields.into_iter().map(|(k, v)| (Rc::from(k), v)).collect::<Record>())
}

fn text(text: &str) -> Value {
    Value::text(text)
}

fn opt_text(text: &Option<String>) -> Value {
    text.as_deref().map_or(Value::None, Value::text)
}

fn texts(items: &[String]) -> Value {
    Value::list(items.iter().map(|t| Value::text(t)).collect())
}

fn list<T>(items: &[T], f: impl Fn(&T) -> Value) -> Value {
    Value::list(items.iter().map(f).collect())
}

fn map<'a, T: 'a>(entries: impl Iterator<Item = (&'a String, &'a T)>, f: impl Fn(&T) -> Value) -> Value {
    Value::record(entries.map(|(k, v)| (Rc::from(k.as_str()), f(v))).collect::<Record>())
}

// ---- To values ---------------------------------------------------------------

/// A file's content as a `map<text | file>` value.
pub fn content_value(content: &Content) -> Value {
    match content {
        Content::Text(text) => Value::Text(text.clone()),
        Content::File(file) => Value::File(file.clone()),
    }
}

/// Files by path as a `map<text | file>` (05 §15.9), in the given order.
pub fn files_value(files: &[(String, Content)]) -> Value {
    Value::record(
        files.iter().map(|(path, content)| (Rc::from(path.as_str()), content_value(content))).collect(),
    )
}

/// The `desen::Package` of a folder read (08 §1.2).
pub fn package_value(folder: &Folder) -> Value {
    written(record(document_fields(
        &folder.package,
        [
            list(&folder.images, asset),
            list(&folder.vectors, asset),
            list(&folder.fonts, asset),
            map(folder.dependencies.iter(), vendored),
            map(folder.embedded.iter(), vendored),
        ],
        None,
    )))
}

/// The document value `original` with `package` as its `.dsn` document:
/// its assets and vendored folders are `original`'s (what `run-command`
/// gives back, 05 §15.9).
pub fn with_package(original: &Record, package: &Package) -> Value {
    with_package_from(original, None, package)
}

/// The previous package is the exact writer-produced input, before editor
/// normalization. A custom document has no such source snapshot.
pub(crate) fn with_package_from(original: &Record, previous: Option<&Package>, package: &Package) -> Value {
    let kept = |name: &str| original.get(name).cloned().unwrap_or(Value::None);
    written(record(document_fields(
        package,
        [kept("images"), kept("vectors"), kept("fonts"), kept("dependencies"), kept("embedded")],
        previous.map(|previous| (original, previous)),
    )))
}

/// A `desen::Package`'s fields in 08 §1.2's order: the `.dsn` document's,
/// then `images`, `vectors`, `fonts`, `dependencies` and `embedded`.
fn document_fields(
    p: &Package,
    [images, vectors, fonts, dependencies, embedded]: [Value; 5],
    previous: Option<(&Record, &Package)>,
) -> Vec<(&'static str, Value)> {
    let old = |name: &str| previous.and_then(|(original, _)| original.get(name));
    let source = previous.map(|(_, package)| package);
    vec![
        ("language", Value::Number(f64::from(p.language))),
        ("manifest", snapshot(old("manifest"), source.map(|s| &s.manifest), &p.manifest, manifest)),
        (
            "contract",
            p.contract.as_ref().map_or(Value::None, |current| {
                snapshot(old("contract"), source.and_then(|s| s.contract.as_ref()), current, contract)
            }),
        ),
        (
            "types",
            p.types.as_ref().map_or(Value::None, |current| {
                snapshot(old("types"), source.and_then(|s| s.types.as_ref()), current, type_file)
            }),
        ),
        ("variables", snapshot_map(old("variables"), source.map(|s| &s.variables), &p.variables, collection)),
        ("pages", snapshot_map(old("pages"), source.map(|s| &s.pages), &p.pages, page)),
        ("templates", snapshot_map(old("templates"), source.map(|s| &s.templates), &p.templates, tree)),
        ("samples", snapshot_map(old("samples"), source.map(|s| &s.samples), &p.samples, sample)),
        ("images", images),
        ("vectors", vectors),
        ("fonts", fonts),
        ("dependencies", dependencies),
        ("embedded", embedded),
    ]
}

fn snapshot_map<T: PartialEq + SourceValues>(
    original: Option<&Value>,
    previous: Option<&BTreeMap<String, T>>,
    current: &BTreeMap<String, T>,
    convert: fn(&T) -> Value,
) -> Value {
    let original = original.and_then(|value| match value {
        Value::Record(record) => Some(record),
        _ => None,
    });
    Value::record(
        current
            .iter()
            .map(|(name, value)| {
                let old = original.and_then(|map| map.get(name));
                let before = previous.and_then(|map| map.get(name));
                (Rc::from(name.as_str()), snapshot(old, before, value, convert))
            })
            .collect(),
    )
}

fn snapshot<T: PartialEq + SourceValues>(
    original: Option<&Value>,
    previous: Option<&T>,
    current: &T,
    convert: fn(&T) -> Value,
) -> Value {
    if let (Some(original), Some(previous)) = (original, previous)
        && previous == current
    {
        let mut before = Vec::new();
        let mut after = Vec::new();
        previous.values(&mut before);
        current.values(&mut after);
        if before.len() == after.len()
            && before.into_iter().zip(after).all(|(before, after)| same_order(before, after))
        {
            return original.clone();
        }
    }
    convert(current)
}

/// Source equality must preserve plain record order and value representation,
/// including records inside expression nodes, just as a compiled input does.
fn same_order(a: &Value, b: &Value) -> bool {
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
            crate::syntax::normal::for_each_child(a, &mut |child| children.push(child.clone()));
            let mut at = 0;
            let mut same = true;
            crate::syntax::normal::for_each_child(b, &mut |child| {
                same &= children.get(at).is_some_and(|a| same_order(a, child));
                at += 1;
            });
            same && at == children.len()
        }
        (Value::File(a), Value::File(b)) => {
            a == b && a.name() == b.name() && a.mime_type() == b.mime_type() && a.bytes() == b.bytes()
        }
        _ => std::mem::discriminant(a) == std::mem::discriminant(b),
    }
}

trait SourceValues {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>);
}

fn member_values<'a>(members: &'a [(String, Member)], out: &mut Vec<&'a Value>) {
    out.extend(members.iter().map(|(_, member)| &member.value));
}

fn type_values<'a>(types: &'a [TypeDecl], out: &mut Vec<&'a Value>) {
    for declaration in types {
        out.extend(declaration.fields.iter().map(|field| &field.ty));
        out.extend(declaration.alias.iter());
    }
}

impl SourceValues for Manifest {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        member_values(&self.options, out);
    }
}

impl SourceValues for Contract {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        type_values(&self.types, out);
        for declaration in self.data.iter().chain(&self.actions) {
            out.extend(declaration.params.iter().map(|parameter| &parameter.ty));
            out.push(&declaration.result);
            member_values(&declaration.options, out);
        }
    }
}

impl SourceValues for TypeFile {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        type_values(&self.types, out);
    }
}

impl SourceValues for Collection {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        out.push(&self.ty);
        for entry in &self.entries {
            out.push(&entry.value);
            out.extend(entry.modes.iter().flatten().map(|mode| &mode.value));
        }
    }
}

impl SourceValues for DesignPage {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        for tree in &self.trees {
            tree.values(out);
        }
    }
}

impl SourceValues for ThingTree {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        for thing in &self.things {
            out.extend(thing.arguments.values().map(|member| &member.value));
            member_values(&thing.properties, out);
        }
    }
}

impl SourceValues for Sample {
    fn values<'a>(&'a self, out: &mut Vec<&'a Value>) {
        member_values(&self.options, out);
    }
}

fn asset(asset: &Asset) -> Value {
    record(vec![
        ("name", text(&asset.name)),
        ("variant", opt_text(&asset.variant)),
        ("format", Value::symbol(asset.format.name())),
        ("data", Value::File(asset.data.clone())),
    ])
}

fn vendored(vendored: &Vendored) -> Value {
    record(vec![("document", package_value(&vendored.folder)), ("files", files_value(&vendored.files))])
}

fn contract(contract: &Contract) -> Value {
    record(vec![
        ("types", list(&contract.types, type_decl)),
        ("data", list(&contract.data, member_decl)),
        ("actions", list(&contract.actions, member_decl)),
        ("file", file_note(&contract.file)),
    ])
}

fn type_file(types: &TypeFile) -> Value {
    record(vec![("types", list(&types.types, type_decl)), ("file", file_note(&types.file))])
}

fn manifest(manifest: &Manifest) -> Value {
    record(vec![
        ("owner", text(&manifest.owner)),
        ("name", text(&manifest.name)),
        ("options", members(&manifest.options)),
        ("uses", manifest.uses.as_ref().map_or(Value::None, |s| section(s, use_entry))),
        ("renames", manifest.renames.as_ref().map_or(Value::None, |s| section(s, rename))),
        ("note", note(&manifest.note)),
        ("file", file_note(&manifest.file)),
    ])
}

fn section<T>(section: &Section<T>, entry: fn(&T) -> Value) -> Value {
    record(vec![("entries", list(&section.entries, entry)), ("note", note(&section.note))])
}

fn rename(rename: &Rename) -> Value {
    record(vec![
        ("kind", text(&rename.kind)),
        ("from", text(&rename.from)),
        ("to", text(&rename.to)),
        ("note", line_note(&rename.note)),
    ])
}

fn use_entry(entry: &Use) -> Value {
    record(vec![("alias", text(&entry.alias)), ("pin", text(&entry.pin)), ("note", line_note(&entry.note))])
}

fn field(field: &Field) -> Value {
    record(vec![("name", text(&field.name)), ("type", field.ty.clone()), ("note", line_note(&field.note))])
}

fn member_decl(decl: &MemberDecl) -> Value {
    record(vec![
        ("name", text(&decl.name)),
        ("params", list(&decl.params, param)),
        ("result", decl.result.clone()),
        ("options", members(&decl.options)),
        ("note", note(&decl.note)),
    ])
}

fn param(param: &Param) -> Value {
    record(vec![("name", text(&param.name)), ("type", param.ty.clone())])
}

fn type_decl(decl: &TypeDecl) -> Value {
    record(vec![
        ("name", text(&decl.name)),
        ("key", opt_text(&decl.key)),
        ("fields", list(&decl.fields, field)),
        ("alias", decl.alias.clone().unwrap_or(Value::None)),
        ("note", note(&decl.note)),
    ])
}

fn axis(axis: &Axis) -> Value {
    record(vec![("name", text(&axis.name)), ("modes", texts(&axis.modes)), ("note", line_note(&axis.note))])
}

fn collection(collection: &Collection) -> Value {
    record(vec![
        ("name", text(&collection.name)),
        ("type", collection.ty.clone()),
        ("axis", collection.axis.as_ref().map_or(Value::None, axis)),
        ("entries", list(&collection.entries, var_entry)),
        ("note", note(&collection.note)),
        ("file", file_note(&collection.file)),
    ])
}

fn mode_value(mode: &ModeValue) -> Value {
    record(vec![("mode", text(&mode.mode)), ("value", mode.value.clone()), ("note", line_note(&mode.note))])
}

fn sample(sample: &Sample) -> Value {
    record(vec![
        ("name", text(&sample.name)),
        ("options", members(&sample.options)),
        ("note", note(&sample.note)),
        ("file", file_note(&sample.file)),
    ])
}

fn var_entry(entry: &VarEntry) -> Value {
    record(vec![
        ("name", text(&entry.name)),
        ("value", entry.value.clone()),
        ("modes", entry.modes.as_ref().map_or(Value::None, |modes| list(modes, mode_value))),
        ("note", note(&entry.note)),
    ])
}

fn member(member: &Member) -> Value {
    record(vec![("value", member.value.clone()), ("note", line_note(&member.note))])
}

fn members(members: &[(String, Member)]) -> Value {
    map(members.iter().map(|(k, m)| (k, m)), member)
}

fn page(page: &DesignPage) -> Value {
    record(vec![
        ("name", text(&page.name)),
        ("things", list(&page.trees, tree)),
        (
            "placements",
            map(page.placements.iter(), |point| {
                record(vec![("x", Value::Number(point.x)), ("y", Value::Number(point.y))])
            }),
        ),
        ("note", note(&page.note)),
        ("file", file_note(&page.file)),
        ("placements-note", line_note(&page.placements_note)),
    ])
}

fn tree(tree: &ThingTree) -> Value {
    #[cfg(test)]
    TREE_VALUES.with(|count| count.set(count.get() + 1));
    thing(tree, tree.root)
}

fn thing(tree: &ThingTree, id: ThingId) -> Value {
    let Some(thing) = tree.get(id) else { return Value::None };
    record(vec![
        ("name", text(&thing.name)),
        ("arguments", map(thing.arguments.iter(), member)),
        ("properties", members(&thing.properties)),
        ("children", Value::list(thing.children.iter().map(|child| self::thing(tree, *child)).collect())),
        ("note", note(&thing.note)),
        ("file", file_note(&thing.file)),
    ])
}

fn file_note(note: &Option<FileNote>) -> Value {
    match note {
        Some(n) => record(vec![("head", texts(&n.head)), ("tail", texts(&n.tail))]),
        None => Value::None,
    }
}

fn line_note(note: &Option<LineNote>) -> Value {
    match note {
        Some(n) => record(vec![("before", texts(&n.before)), ("after", opt_text(&n.after))]),
        None => Value::None,
    }
}

fn note(note: &Option<Note>) -> Value {
    match note {
        Some(n) => {
            record(vec![("before", texts(&n.before)), ("after", opt_text(&n.after)), ("end", texts(&n.end))])
        }
        None => Value::None,
    }
}

// ---- From values -------------------------------------------------------------

/// Why a value cannot be written as a document.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unfit {
    /// It does not fit `desen::Package`: the message says where.
    Type(String),
    /// It fits, but a node has no normal form (08 §5.2).
    Unprintable,
}

/// What `format-package` writes for a document value: its `.dsn`
/// document, and each asset and vendored file with its path.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub package: Package,
    pub files: Vec<(String, Content)>,
}

/// Where a node is in the document value, for messages.
#[derive(Clone, Copy)]
struct At<'a> {
    parent: Option<&'a At<'a>>,
    step: Step<'a>,
}

#[derive(Clone, Copy)]
enum Step<'a> {
    Root,
    Field(&'a str),
    Index(usize),
}

impl<'a> At<'a> {
    fn root() -> At<'static> {
        At { parent: None, step: Step::Root }
    }

    fn field(&'a self, name: &'a str) -> At<'a> {
        At { parent: Some(self), step: Step::Field(name) }
    }

    fn index(&'a self, i: usize) -> At<'a> {
        At { parent: Some(self), step: Step::Index(i) }
    }

    fn text(&self) -> String {
        let mut steps = Vec::new();
        let mut at = Some(self);
        while let Some(current) = at {
            steps.push(current.step);
            at = current.parent;
        }
        let mut out = String::from("document");
        for step in steps.into_iter().rev() {
            match step {
                Step::Root => {}
                Step::Field(name) if is_name(name) => {
                    out.push('.');
                    out.push_str(name);
                }
                Step::Field(name) => out.push_str(&format!("[{name:?}]")),
                Step::Index(i) => out.push_str(&format!("[{i}]")),
            }
        }
        out
    }

    fn unfit(&self, what: &str) -> Unfit {
        Unfit::Type(format!("`{}` is not {what}", self.text()))
    }
}

type Read<T> = Result<T, Unfit>;

fn fields<'v>(value: &'v Value, at: At<'_>) -> Read<&'v Record> {
    match value {
        Value::Record(record) => Ok(record),
        _ => Err(at.unfit("a record")),
    }
}

/// A required field: missing or `none` does not fit.
fn required<'v>(record: &'v Record, name: &str, at: At<'_>) -> Read<&'v Value> {
    match record.get(name) {
        Some(value) if !value.is_none() => Ok(value),
        _ => Err(at.field(name).unfit("given")),
    }
}

/// An optional field: missing reads as `none` (05 §3.8 item 2).
fn optional<'v>(record: &'v Record, name: &str) -> Option<&'v Value> {
    record.get(name).filter(|v| !v.is_none())
}

/// A field typed `any`: missing reads as `none`.
fn any(record: &Record, name: &str) -> Value {
    record.get(name).cloned().unwrap_or(Value::None)
}

fn read_text(value: &Value, at: At<'_>) -> Read<String> {
    match value {
        Value::Text(text) => Ok(text.to_string()),
        _ => Err(at.unfit("a text")),
    }
}

fn text_field(record: &Record, name: &str, at: At<'_>) -> Read<String> {
    read_text(required(record, name, at)?, at.field(name))
}

fn opt_text_field(record: &Record, name: &str, at: At<'_>) -> Read<Option<String>> {
    optional(record, name).map(|v| read_text(v, at.field(name))).transpose()
}

fn read_list<'v>(value: &'v Value, at: At<'_>) -> Read<&'v [Value]> {
    match value {
        Value::List(items) => Ok(items),
        _ => Err(at.unfit("a list")),
    }
}

/// A list field, each item read with `f`.
fn list_field<T>(
    record: &Record,
    name: &str,
    at: At<'_>,
    f: impl Fn(&Value, At<'_>) -> Read<T>,
) -> Read<Vec<T>> {
    let at = at.field(name);
    let items = read_list(required(record, name, at)?, at)?;
    items.iter().enumerate().map(|(i, item)| f(item, at.index(i))).collect()
}

fn texts_field(record: &Record, name: &str, at: At<'_>) -> Read<Vec<String>> {
    list_field(record, name, at, read_text)
}

/// A map field, each value read with `f`, in the map's order.
fn map_field<T>(
    record: &Record,
    name: &str,
    at: At<'_>,
    f: impl Fn(&Value, At<'_>) -> Read<T>,
) -> Read<Vec<(String, T)>> {
    let at = at.field(name);
    let Value::Record(map) = required(record, name, at)? else {
        return Err(at.unfit("a map"));
    };
    map.iter().map(|(key, value)| Ok((key.to_string(), f(value, at.field(key))?))).collect()
}

/// Reads a `desen::Package` value.
pub fn written_value(document: &Value) -> Read<Written> {
    let at = At::root();
    let r = fields(document, at)?;
    let language = match required(r, "language", at)? {
        Value::Number(n) if *n >= 0.0 && n.fract() == 0.0 && *n <= f64::from(u32::MAX) => *n as u32,
        Value::Number(_) => return Err(Unfit::Unprintable),
        _ => return Err(at.field("language").unfit("a number")),
    };
    let package = Package {
        language,
        manifest: read_manifest(required(r, "manifest", at)?, at.field("manifest"))?,
        contract: optional(r, "contract").map(|v| read_contract(v, at.field("contract"))).transpose()?,
        types: optional(r, "types").map(|v| read_type_file(v, at.field("types"))).transpose()?,
        variables: map_field(r, "variables", at, read_collection)?.into_iter().collect(),
        pages: map_field(r, "pages", at, read_page)?.into_iter().collect(),
        templates: map_field(r, "templates", at, read_tree)?.into_iter().collect(),
        samples: map_field(r, "samples", at, read_sample)?.into_iter().collect(),
    };
    let mut files: BTreeMap<String, Content> = BTreeMap::new();
    let mut add = |path: String, content: Content| -> Read<()> {
        match files.insert(path, content) {
            None => Ok(()),
            // Two nodes would write one file.
            Some(_) => Err(Unfit::Unprintable),
        }
    };
    for (folder, formats) in [
        ("images", &[AssetFormat::Png, AssetFormat::Jpeg][..]),
        ("vectors", &[AssetFormat::Svg][..]),
        ("fonts", &[AssetFormat::Ttf][..]),
    ] {
        for asset in list_field(r, folder, at, read_asset)? {
            if !formats.contains(&asset.format) {
                return Err(Unfit::Unprintable);
            }
            let path = asset_path(&asset).ok_or(Unfit::Unprintable)?;
            add(path, Content::File(asset.data))?;
        }
    }
    for (name, prefix) in [("dependencies", "packages"), ("embedded", "embedded")] {
        for (key, inner) in map_field(r, name, at, read_vendored_files)? {
            let folder_ok = if prefix == "packages" { is_name(&key) } else { is_pin(&key) };
            if !folder_ok {
                return Err(Unfit::Unprintable);
            }
            for (path, content) in inner {
                if !is_valid_path(&path) {
                    return Err(Unfit::Unprintable);
                }
                add(format!("{prefix}/{key}/{path}"), content)?;
            }
        }
    }
    Ok(Written { package, files: files.into_iter().collect() })
}

/// A path segment a reader takes back as written: not empty, not hidden.
fn is_segment(text: &str) -> bool {
    !text.is_empty() && !text.starts_with('.') && !text.contains('/') && !text.contains('\0')
}

/// An asset's path (08 §1.2 item 3), when its fields name one that reads
/// back as the same asset.
fn asset_path(asset: &Asset) -> Option<String> {
    let extension = asset.format.extension();
    match (asset.format, asset.variant.as_deref()) {
        (AssetFormat::Png | AssetFormat::Jpeg, variant) if is_name(&asset.name) => match variant {
            None => Some(format!("assets/images/{}.{extension}", asset.name)),
            Some(density @ ("2x" | "3x")) => {
                Some(format!("assets/images/{}@{density}.{extension}", asset.name))
            }
            Some(_) => None,
        },
        (AssetFormat::Svg, None) if is_name(&asset.name) => {
            Some(format!("assets/vectors/{}.svg", asset.name))
        }
        (AssetFormat::Ttf, Some(face)) if is_segment(&asset.name) && is_segment(face) => {
            Some(format!("assets/fonts/{}/{face}.ttf", asset.name))
        }
        _ => None,
    }
}

fn read_asset(value: &Value, at: At<'_>) -> Read<Asset> {
    let r = fields(value, at)?;
    let format = match required(r, "format", at)? {
        Value::Symbol(name) => AssetFormat::of_name(name),
        _ => None,
    };
    let format = format.ok_or_else(|| at.field("format").unfit("`png`, `jpeg`, `svg` or `ttf`"))?;
    let data = match required(r, "data", at)? {
        Value::File(file) => file.clone(),
        _ => return Err(at.field("data").unfit("a file")),
    };
    Ok(Asset { name: text_field(r, "name", at)?, variant: opt_text_field(r, "variant", at)?, format, data })
}

/// A vendored folder's files; its `document` is never written (08 §1.2
/// item 4).
fn read_vendored_files(value: &Value, at: At<'_>) -> Read<Vec<(String, Content)>> {
    let r = fields(value, at)?;
    map_field(r, "files", at, |value, at| match value {
        Value::Text(text) => Ok(Content::Text(text.clone())),
        Value::File(file) => Ok(Content::File(file.clone())),
        _ => Err(at.unfit("a text or a file")),
    })
}

fn read_manifest(value: &Value, at: At<'_>) -> Read<Manifest> {
    let r = fields(value, at)?;
    Ok(Manifest {
        owner: text_field(r, "owner", at)?,
        name: text_field(r, "name", at)?,
        options: map_field(r, "options", at, read_member)?,
        uses: optional(r, "uses").map(|v| read_section(v, at.field("uses"), read_use)).transpose()?,
        renames: optional(r, "renames")
            .map(|v| read_section(v, at.field("renames"), read_rename))
            .transpose()?,
        note: read_note(r, at)?,
        file: read_file_note(r, at)?,
    })
}

fn read_section<T>(value: &Value, at: At<'_>, entry: fn(&Value, At<'_>) -> Read<T>) -> Read<Section<T>> {
    let r = fields(value, at)?;
    Ok(Section { entries: list_field(r, "entries", at, entry)?, note: read_note(r, at)? })
}

fn read_use(value: &Value, at: At<'_>) -> Read<Use> {
    let r = fields(value, at)?;
    Ok(Use {
        alias: text_field(r, "alias", at)?,
        pin: text_field(r, "pin", at)?,
        note: read_line_note(r, at)?,
    })
}

fn read_rename(value: &Value, at: At<'_>) -> Read<Rename> {
    let r = fields(value, at)?;
    Ok(Rename {
        kind: text_field(r, "kind", at)?,
        from: text_field(r, "from", at)?,
        to: text_field(r, "to", at)?,
        note: read_line_note(r, at)?,
    })
}

fn read_contract(value: &Value, at: At<'_>) -> Read<Contract> {
    let r = fields(value, at)?;
    Ok(Contract {
        types: list_field(r, "types", at, read_type_decl)?,
        data: list_field(r, "data", at, read_member_decl)?,
        actions: list_field(r, "actions", at, read_member_decl)?,
        file: read_file_note(r, at)?,
    })
}

fn read_type_file(value: &Value, at: At<'_>) -> Read<TypeFile> {
    let r = fields(value, at)?;
    Ok(TypeFile { types: list_field(r, "types", at, read_type_decl)?, file: read_file_note(r, at)? })
}

fn read_type_decl(value: &Value, at: At<'_>) -> Read<TypeDecl> {
    let r = fields(value, at)?;
    Ok(TypeDecl {
        name: text_field(r, "name", at)?,
        key: opt_text_field(r, "key", at)?,
        fields: list_field(r, "fields", at, read_field)?,
        alias: optional(r, "alias").cloned(),
        note: read_note(r, at)?,
    })
}

fn read_field(value: &Value, at: At<'_>) -> Read<Field> {
    let r = fields(value, at)?;
    Ok(Field { name: text_field(r, "name", at)?, ty: any(r, "type"), note: read_line_note(r, at)? })
}

fn read_member_decl(value: &Value, at: At<'_>) -> Read<MemberDecl> {
    let r = fields(value, at)?;
    Ok(MemberDecl {
        name: text_field(r, "name", at)?,
        params: list_field(r, "params", at, read_param)?,
        result: any(r, "result"),
        options: map_field(r, "options", at, read_member)?,
        note: read_note(r, at)?,
    })
}

fn read_param(value: &Value, at: At<'_>) -> Read<Param> {
    let r = fields(value, at)?;
    Ok(Param { name: text_field(r, "name", at)?, ty: any(r, "type") })
}

fn read_collection(value: &Value, at: At<'_>) -> Read<Collection> {
    let r = fields(value, at)?;
    Ok(Collection {
        name: text_field(r, "name", at)?,
        ty: any(r, "type"),
        axis: optional(r, "axis").map(|v| read_axis(v, at.field("axis"))).transpose()?,
        entries: list_field(r, "entries", at, read_var_entry)?,
        note: read_note(r, at)?,
        file: read_file_note(r, at)?,
    })
}

fn read_axis(value: &Value, at: At<'_>) -> Read<Axis> {
    let r = fields(value, at)?;
    Ok(Axis {
        name: text_field(r, "name", at)?,
        modes: texts_field(r, "modes", at)?,
        note: read_line_note(r, at)?,
    })
}

fn read_var_entry(value: &Value, at: At<'_>) -> Read<VarEntry> {
    let r = fields(value, at)?;
    let modes = match optional(r, "modes") {
        None => None,
        Some(_) => Some(list_field(r, "modes", at, read_mode_value)?),
    };
    Ok(VarEntry { name: text_field(r, "name", at)?, value: any(r, "value"), modes, note: read_note(r, at)? })
}

fn read_mode_value(value: &Value, at: At<'_>) -> Read<ModeValue> {
    let r = fields(value, at)?;
    Ok(ModeValue { mode: text_field(r, "mode", at)?, value: any(r, "value"), note: read_line_note(r, at)? })
}

fn read_sample(value: &Value, at: At<'_>) -> Read<Sample> {
    let r = fields(value, at)?;
    Ok(Sample {
        name: text_field(r, "name", at)?,
        options: map_field(r, "options", at, read_member)?,
        note: read_note(r, at)?,
        file: read_file_note(r, at)?,
    })
}

fn read_member(value: &Value, at: At<'_>) -> Read<Member> {
    let r = fields(value, at)?;
    Ok(Member { value: any(r, "value"), note: read_line_note(r, at)? })
}

fn read_page(value: &Value, at: At<'_>) -> Read<DesignPage> {
    let r = fields(value, at)?;
    let placements = map_field(r, "placements", at, |value, at| {
        let r = fields(value, at)?;
        let number = |key: &str| -> Read<f64> {
            match required(r, key, at)? {
                Value::Number(n) if n.is_finite() => Ok(*n),
                Value::Number(_) => Err(Unfit::Unprintable),
                _ => Err(at.field(key).unfit("a number")),
            }
        };
        Ok(CanvasPlacement { x: number("x")?, y: number("y")? })
    })?
    .into_iter()
    .collect();
    let placements_note = optional(r, "placements-note")
        .map(|value| {
            let at = at.field("placements-note");
            let n = fields(value, at)?;
            Ok(LineNote { before: texts_field(n, "before", at)?, after: opt_text_field(n, "after", at)? })
        })
        .transpose()?;
    Ok(DesignPage {
        name: text_field(r, "name", at)?,
        trees: list_field(r, "things", at, read_tree)?,
        placements,
        note: read_note(r, at)?,
        file: read_file_note(r, at)?,
        placements_note,
    })
}

/// A root thing and its subtree into a file's arena, in pre-order as the
/// parser numbers things.
fn read_tree(value: &Value, at: At<'_>) -> Read<ThingTree> {
    let mut things = Vec::new();
    read_thing(value, at, &mut things)?;
    Ok(ThingTree { things, root: ThingId(0) })
}

fn read_thing(value: &Value, at: At<'_>, things: &mut Vec<Thing>) -> Read<ThingId> {
    let r = fields(value, at)?;
    let id = ThingId(things.len() as u32);
    things.push(Thing {
        name: text_field(r, "name", at)?,
        arguments: map_field(r, "arguments", at, read_member)?.into_iter().collect(),
        properties: map_field(r, "properties", at, read_member)?,
        children: Vec::new(),
        note: read_note(r, at)?,
        file: read_file_note(r, at)?,
    });
    let children_at = at.field("children");
    let children = read_list(required(r, "children", at)?, children_at)?;
    let mut ids = Vec::with_capacity(children.len());
    for (i, child) in children.iter().enumerate() {
        ids.push(read_thing(child, children_at.index(i), things)?);
    }
    if let Some(thing) = things.get_mut(id.0 as usize) {
        thing.children = ids;
    }
    Ok(id)
}

fn read_file_note(r: &Record, at: At<'_>) -> Read<Option<FileNote>> {
    let Some(value) = optional(r, "file") else { return Ok(None) };
    let at = at.field("file");
    let n = fields(value, at)?;
    Ok(Some(FileNote { head: texts_field(n, "head", at)?, tail: texts_field(n, "tail", at)? }))
}

fn read_line_note(r: &Record, at: At<'_>) -> Read<Option<LineNote>> {
    let Some(value) = optional(r, "note") else { return Ok(None) };
    let at = at.field("note");
    let n = fields(value, at)?;
    Ok(Some(LineNote { before: texts_field(n, "before", at)?, after: opt_text_field(n, "after", at)? }))
}

fn read_note(r: &Record, at: At<'_>) -> Read<Option<Note>> {
    let Some(value) = optional(r, "note") else { return Ok(None) };
    let at = at.field("note");
    let n = fields(value, at)?;
    Ok(Some(Note {
        before: texts_field(n, "before", at)?,
        after: opt_text_field(n, "after", at)?,
        end: texts_field(n, "end", at)?,
    }))
}
