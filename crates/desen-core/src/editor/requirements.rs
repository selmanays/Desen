//! Required-engine metadata derived from real source and the schema's since
//! entries (02 §5.3, 09 §8.4). Declared manifest requirements are never evidence.

use crate::check::Context;
use crate::eval::package_map::{Unfit, with_package, written_value};
use crate::schema::{self, SchemaEntry};
use crate::syntax::source::SourceValues;
use crate::syntax::{
    self,
    document::{Member, Package},
    folder::Folder,
    node::{NameOrHole, Node},
};
use crate::value::Value;

fn since(entry: Option<&SchemaEntry>, major: u32, minor: &mut u32) {
    if let Some((n, m)) = entry.and_then(|e| e.since.split_once('.'))
        && n.parse::<u32>().ok() == Some(major)
        && let Ok(m) = m.parse::<u32>()
    {
        *minor = (*minor).max(m);
    }
}

fn source_value(value: &Value, major: u32, minor: &mut u32) {
    match value {
        Value::Expr(node) => {
            match &**node {
                Node::Call { function, .. } => since(schema::function(function), major, minor),
                Node::Invoke { target: NameOrHole::Name(target), .. } => {
                    since(schema::request(target), major, minor)
                }
                _ => {}
            }
            syntax::normal::for_each_child(node, &mut |value| source_value(value, major, minor));
        }
        Value::List(items) => {
            for value in items.iter() {
                source_value(value, major, minor);
            }
        }
        Value::Record(record) => {
            for (_, value) in record.iter() {
                source_value(value, major, minor);
            }
        }
        // A path literal is also how functions and readouts can be passed
        // as values. Plain text is never interpreted as source code.
        Value::Path(path) => since(schema::entry(path), major, minor),
        _ => {}
    }
}

/// The greatest actual `since` minor in the host's native document.
/// Core syntax constructors of this build belong to language minor zero;
/// ontology keys, handlers, functions and requests use their real table rows.
pub fn package_minor(package: &Package) -> u32 {
    let major = package.language;
    let mut minor = 0;
    for (_, tree) in package.source_trees() {
        for thing in &tree.things {
            for (key, _) in &thing.properties {
                let entry = schema::entry(key).or_else(|| schema::handler_for_key(key).map(|(e, _)| e));
                since(entry, major, &mut minor);
            }
        }
    }
    let mut values = Vec::new();
    package.manifest.values(&mut values);
    if let Some(contract) = &package.contract {
        contract.values(&mut values);
    }
    if let Some(types) = &package.types {
        types.values(&mut values);
    }
    for collection in package.variables.values() {
        collection.values(&mut values);
    }
    for page in package.pages.values() {
        page.values(&mut values);
    }
    for tree in package.templates.values() {
        tree.values(&mut values);
    }
    for sample in package.samples.values() {
        sample.values(&mut values);
    }
    for value in values {
        source_value(value, major, &mut minor);
    }
    minor
}

/// Same-major vendored/embedded source contributes recursively. An older
/// major contributes nothing, including its declared engine string.
pub fn folder_minor(folder: &Folder, major: u32) -> u32 {
    if folder.package.language != major {
        return 0;
    }
    let own = package_minor(&folder.package);
    folder
        .dependencies
        .values()
        .chain(folder.embedded.values())
        .map(|v| folder_minor(&v.folder, major))
        .fold(own, u32::max)
}

/// Only immutable external source, so removing a high-since construct in
/// the host can lower its requirement without a cached host contribution.
pub fn vendored_minor(folder: &Folder) -> u32 {
    folder
        .dependencies
        .values()
        .chain(folder.embedded.values())
        .map(|v| folder_minor(&v.folder, folder.package.language))
        .max()
        .unwrap_or(0)
}

pub(crate) fn vendored_minors(folder: &Folder) -> std::collections::BTreeMap<u32, u32> {
    fn visit(folder: &Folder, out: &mut std::collections::BTreeMap<u32, u32>) {
        let minor = package_minor(&folder.package);
        out.entry(folder.package.language).and_modify(|m| *m = (*m).max(minor)).or_insert(minor);
        for vendor in folder.dependencies.values().chain(folder.embedded.values()) {
            visit(&vendor.folder, out);
        }
    }
    let mut out = std::collections::BTreeMap::new();
    for vendor in folder.dependencies.values().chain(folder.embedded.values()) {
        visit(&vendor.folder, &mut out);
    }
    out
}

pub fn required_engine(package: &Package, context: &Context) -> String {
    format!(
        "{}.{}",
        package.language,
        package_minor(package).max(context.vendored_engine_minor(package.language))
    )
}

/// Rewrites only the derived manifest option, retaining its comments. This
/// function never modifies a vendored file, version or authored property.
/// It returns false when the metadata already reflects the actual source.
pub fn refresh_package(package: &mut Package, context: &Context) -> bool {
    let required = Value::text(&required_engine(package, context));
    if let Some((_, member)) = package.manifest.options.iter_mut().find(|(key, _)| key == "engine") {
        if member.value == required {
            return false;
        }
        member.value = required;
    } else {
        package.manifest.options.push(("engine".to_string(), Member::new(required)));
        package.manifest = syntax::normal::normalize_manifest(&package.manifest);
    }
    true
}

/// Save-time metadata pass over exact package files using the normal folder
/// reader. Only package.dsn is reprinted, and only if engine actually changes.
pub fn refresh_files(
    files: &mut std::collections::BTreeMap<String, Vec<u8>>,
) -> Result<bool, Vec<crate::diag::Diagnostic>> {
    let source =
        files.iter().map(|(p, b)| (p.clone(), syntax::document::Content::from_bytes(p, b.clone()))).collect();
    let folder = syntax::read_folder(source, &[]);
    if !folder.has_manifest || !folder.diagnostics.is_empty() {
        return Err(folder.diagnostics);
    }
    let context = Context::from_folder(&folder);
    let mut package = folder.package;
    if !refresh_package(&mut package, &context) {
        return Ok(false);
    }
    let file = syntax::document::File::Package { language: package.language, manifest: package.manifest };
    if let Some(text) = syntax::printer::format_file(&file) {
        files.insert("package.dsn".to_string(), text.into_bytes());
        Ok(true)
    } else {
        Err(vec![
            crate::diag::Diagnostic::new("D6204", "The recalculated manifest has no normal form.")
                .in_file("package.dsn"),
        ])
    }
}

/// The native document-value adapter used by Save and command replay. The
/// original document retains all assets and exact vendored bytes.
pub fn refresh_document(document: &Value, context: &Context) -> Result<Value, Unfit> {
    let mut written = written_value(document)?;
    if !refresh_package(&mut written.package, context) {
        return Ok(document.clone());
    }
    let Value::Record(original) = document else {
        return Err(Unfit::Type("document".to_string()));
    };
    Ok(with_package(original, &written.package))
}
