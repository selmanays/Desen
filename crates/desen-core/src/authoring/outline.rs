//! The bounded reads an agent learns a project by (shared agent pipeline,
//! item 5): `outline`, a structural summary of the authored lines, and
//! `subtree`, the canonical text of one node. Both read the accepted
//! document and change nothing. A value is reported as its canonical
//! source, and only when a line holds it; nothing is drawn, measured or
//! defaulted. Both keep to one request's byte budget and an engine
//! collection's entries, and say when that left something out.

use std::rc::Rc;

use crate::base::json::Json;
use crate::check::{list_items, record_entries};
use crate::compile::Program;
use crate::diag::sort_and_dedup;
use crate::editor::within;
use crate::eval::limits::COLLECTION_ENTRIES;
use crate::eval::package_map::Written;
use crate::syntax::document::{DesignPage, MemberDecl, Package, Thing, TokenMeta, TypeDecl};
use crate::syntax::identity::{entry_identity, member_identity, thing_identity};
use crate::syntax::lines::print_package;
use crate::syntax::node::Node;
use crate::syntax::{format_value, normal};
use crate::value::Value;

use super::MAX_REQUEST_BYTES;
use super::wire::{Error, Result, object, text};

/// The ontology path of a root's authored size lines.
const SIZE: &str = "geometry.size";

/// What an outline may still list. Items are listed in a fixed order; the
/// first that does not fit and every one after it are left out.
struct Budget {
    entries: usize,
    bytes: usize,
    truncated: bool,
}

impl Budget {
    fn new() -> Self {
        Budget { entries: COLLECTION_ENTRIES, bytes: MAX_REQUEST_BYTES, truncated: false }
    }

    fn list(&mut self, list: &mut Vec<Json>, item: Json) {
        let bytes = item.to_text().len();
        if self.truncated || self.entries == 0 || bytes > self.bytes {
            self.truncated = true;
            return;
        }
        self.entries -= 1;
        self.bytes -= bytes;
        list.push(item);
    }
}

/// A value's canonical one-line source; null when it has none.
fn source(key: &str, value: &Value) -> Json {
    format_value(key, value, true).map_or(Json::Null, |source| text(&source))
}

fn names<'a>(names: impl IntoIterator<Item = &'a String>) -> Json {
    Json::Array(names.into_iter().map(|name| text(name)).collect())
}

/// `{manifest,pages,templates,collections,types,members,assets,diagnostics,truncated}`
/// of `written`, each declaration with its identity (08 §6.1), in the order
/// the printer writes them.
pub(super) fn outline(written: &Written) -> Json {
    let package = &written.package;
    let mut budget = Budget::new();
    let mut pages = Vec::new();
    for (name, page) in &package.pages {
        let page = normal::normalize_page(page);
        let file = format!("pages/{name}.dsn");
        let roots =
            page.trees.iter().filter_map(|tree| tree.root()).map(|root| page_root(&file, &page, root));
        let item = object(vec![
            ("identity", text(&format!("{file}#page:{}", page.name))),
            ("roots", Json::Array(roots.collect())),
        ]);
        budget.list(&mut pages, item);
    }
    let mut templates = Vec::new();
    for (name, tree) in &package.templates {
        let tree = normal::normalize_tree(tree);
        if let Some(root) = tree.root() {
            budget.list(&mut templates, template(&format!("templates/{name}.dsn"), root));
        }
    }
    let mut collections = Vec::new();
    for (name, collection) in &package.variables {
        let collection = normal::normalize_collection(collection);
        let axis = collection.axis.as_ref().map_or(Json::Null, |axis| {
            object(vec![("name", text(&axis.name)), ("modes", names(&axis.modes))])
        });
        let scope = collection.scope.as_ref().map_or(Json::Null, |scope| {
            object(vec![("strict", Json::Bool(scope.strict)), ("paths", names(&scope.paths))])
        });
        let groups = collection
            .groups
            .iter()
            .map(|group| object(vec![("path", text(&group.path)), ("metadata", metadata(&group.meta))]));
        let item = object(vec![
            ("identity", text(&format!("variables/{name}.dsn#{}", collection.name))),
            ("type", source("", &collection.ty)),
            ("axis", axis),
            ("metadata", metadata(&collection.meta)),
            ("scope", scope),
            ("groups", Json::Array(groups.collect())),
            ("entries", names(collection.entries.iter().map(|entry| &entry.name))),
        ]);
        budget.list(&mut collections, item);
    }
    let contract = package.contract.as_ref().map(normal::normalize_contract);
    let types = package.types.as_ref().map(normal::normalize_types);
    let mut type_list = Vec::new();
    let declared = contract.iter().map(|contract| ("contract.dsn", &contract.types));
    for (path, declarations) in declared.chain(types.iter().map(|types| ("types.dsn", &types.types))) {
        for declaration in declarations {
            budget.list(&mut type_list, type_json(path, declaration));
        }
    }
    let mut members = Vec::new();
    if let Some(contract) = &contract {
        for (word, declarations) in [("data", &contract.data), ("action", &contract.actions)] {
            for declaration in declarations {
                budget.list(&mut members, member(word, declaration));
            }
        }
    }
    let mut assets = Vec::new();
    for (path, _) in written.files.iter().filter(|(path, _)| path.starts_with("assets/")) {
        budget.list(&mut assets, text(path));
    }
    let mut diagnostics = crate::check::check_package(package);
    sort_and_dedup(&mut diagnostics);
    let errors = diagnostics.iter().filter(|diagnostic| diagnostic.is_error()).count();
    object(vec![
        ("manifest", manifest(package)),
        ("pages", Json::Array(pages)),
        ("templates", Json::Array(templates)),
        ("collections", Json::Array(collections)),
        ("types", Json::Array(type_list)),
        ("members", Json::Array(members)),
        ("assets", Json::Array(assets)),
        (
            "diagnostics",
            object(vec![
                ("errors", Json::Number(errors as f64)),
                ("warnings", Json::Number((diagnostics.len() - errors) as f64)),
                ("unsupported", Json::Number(Program::unimplemented(package).len() as f64)),
            ]),
        ),
        ("truncated", Json::Bool(budget.truncated)),
    ])
}

/// A collection's or group's metadata (02 §8.11): the sources of its
/// `description` and `deprecated` lines, null when not written, and its
/// extensions by key.
fn metadata(meta: &TokenMeta) -> Json {
    let line = |member: &Option<crate::syntax::document::Member>| {
        member.as_ref().map_or(Json::Null, |member| source("", &member.value))
    };
    let extensions = meta.extensions.iter().map(|(key, member)| (key.clone(), source("", &member.value)));
    object(vec![
        ("description", line(&meta.description)),
        ("deprecated", line(&meta.deprecated)),
        ("extensions", Json::Object(extensions.collect())),
    ])
}

fn manifest(package: &Package) -> Json {
    let manifest = normal::normalize_manifest(&package.manifest);
    let entry = manifest.options.iter().find(|(key, _)| key == "entry");
    object(vec![
        ("identity", text("package.dsn#manifest")),
        ("package", text(&format!("{}/{}", manifest.owner, manifest.name))),
        ("entry", entry.map_or(Json::Null, |(key, member)| source(key, &member.value))),
    ])
}

/// A page root: its `structure.screen` line, its size lines and its
/// authored position on the page.
fn page_root(file: &str, page: &DesignPage, root: &Thing) -> Json {
    let size = root
        .properties
        .iter()
        .filter(|(key, _)| {
            key.strip_prefix(SIZE).is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
        })
        .map(|(key, member)| (key.clone(), source(key, &member.value)))
        .collect();
    let placement = page
        .placements
        .get(&root.name)
        .map_or(Json::Null, |at| object(vec![("x", Json::Number(at.x)), ("y", Json::Number(at.y))]));
    object(vec![
        ("identity", text(&thing_identity(file, &[root.name.as_str()]))),
        (
            "screen",
            root.property("structure.screen").map_or(Json::Null, |m| source("structure.screen", &m.value)),
        ),
        ("size", Json::Object(size)),
        ("placement", placement),
    ])
}

/// A template root: its parameters and the names of its examples (03 §6).
fn template(file: &str, root: &Thing) -> Json {
    let identity = thing_identity(file, &[root.name.as_str()]);
    let line = member_identity(&identity, "structure.parameters");
    let entries = match root.property("structure.parameters").and_then(|member| member.value.as_node()) {
        Some(Node::Declarations { entries }) => entries.as_slice(),
        _ => &[],
    };
    let parameters = entries.iter().map(|entry| {
        object(vec![
            ("identity", text(&entry_identity(&line, &entry.name, true))),
            ("name", text(&entry.name)),
            ("type", entry.ty.as_ref().map_or(Json::Null, |ty| source("", ty))),
            ("default", entry.value.as_ref().map_or(Json::Null, |value| source("", value))),
        ])
    });
    let examples = root.property("structure.example").map_or(Json::Array(Vec::new()), |m| examples(&m.value));
    object(vec![
        ("identity", text(&identity)),
        ("parameters", Json::Array(parameters.collect())),
        ("examples", examples),
    ])
}

/// The names of a `structure.example` value's examples, as the compiler
/// reads them: a list holds one per record, null for one without a name;
/// any other value is one example without a name.
fn examples(value: &Value) -> Json {
    let Some(items) = list_items(value) else { return Json::Array(vec![Json::Null]) };
    let name = |fields: Vec<(Rc<str>, Value)>| match fields.into_iter().find(|(key, _)| &**key == "name") {
        Some((_, Value::Symbol(name))) => text(&name),
        _ => Json::Null,
    };
    Json::Array(items.iter().filter_map(record_entries).map(name).collect())
}

fn type_json(path: &str, declaration: &TypeDecl) -> Json {
    object(vec![
        ("identity", text(&format!("{path}#type:{}", declaration.name))),
        ("fields", names(declaration.fields.iter().map(|field| &field.name))),
        ("alias", declaration.alias.as_ref().map_or(Json::Null, |alias| source("", alias))),
    ])
}

fn member(word: &str, declaration: &MemberDecl) -> Json {
    object(vec![
        ("identity", text(&format!("contract.dsn#{word}:{}", declaration.name))),
        ("parameters", names(declaration.params.iter().map(|param| &param.name))),
        ("result", source("", &declaration.result)),
    ])
}

/// `path:line` of the line map.
fn place(at: &str) -> Option<(&str, usize)> {
    let (path, line) = at.rsplit_once(':')?;
    Some((path, line.parse().ok()?))
}

/// `{identity,text,lines,truncated}`: the canonical lines of the node
/// `target` names in the line map (08 §6.3), or of the printed `.dsn` file
/// it names, and the identities inside it by the prefix test of read-only
/// nodes, each at `path:line`. A node's lines are those the printer wrote
/// it on: from its own `before` comments to its last line, its value,
/// sub-nodes and `end` comments included. A node that shares its line with
/// others gets that line.
pub(super) fn subtree(package: &Package, target: &str) -> Result<Json> {
    let printed = print_package(package)
        .ok_or_else(|| Error::new("unprintable-document", "The document has no canonical form."))?;
    let unknown = || {
        Error::new(
            "unknown-identity",
            format!("`{target}` names no node of the document's line map and no printed `.dsn` file."),
        )
    };
    let unmapped = || Error::new("internal-error", "The line map has a place that is not `path:line`.");
    let node = match printed.lines.iter().zip(&printed.texts).find(|((identity, _), _)| identity == target) {
        Some(((_, at), &range)) => Some((place(at).ok_or_else(unmapped)?.0, range)),
        None => None,
    };
    let path = node.map_or(target, |(path, _)| path);
    let source = printed.files.iter().find(|(file, _)| file == path).map(|(_, source)| source);
    let source = source.ok_or_else(unknown)?;
    let lines: Vec<&str> = source.lines().collect();
    let mut inside = Vec::new();
    for (identity, at) in &printed.lines {
        let (file_path, line) = place(at).ok_or_else(unmapped)?;
        if file_path == path && within(identity, target) {
            inside.push((identity, at, line));
        }
    }
    let (first, last) = node.map_or((1, lines.len()), |(_, range)| range);
    let (mut bytes, mut truncated) = (MAX_REQUEST_BYTES, false);
    let mut canonical = String::new();
    let mut read = first.saturating_sub(1);
    for line in lines.get(first.saturating_sub(1)..last).unwrap_or_default() {
        if line.len() + 1 > bytes {
            truncated = true;
            break;
        }
        bytes -= line.len() + 1;
        canonical.push_str(line);
        canonical.push('\n');
        read += 1;
    }
    let mut identities = Vec::new();
    for (identity, at, line) in inside {
        let size = identity.len() + at.len();
        if line > read || identities.len() >= COLLECTION_ENTRIES || size > bytes {
            truncated = true;
            break;
        }
        bytes -= size;
        identities.push((identity.to_string(), text(at)));
    }
    Ok(object(vec![
        ("identity", text(target)),
        ("text", text(&canonical)),
        ("lines", Json::Object(identities)),
        ("truncated", Json::Bool(truncated)),
    ]))
}
