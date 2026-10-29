//! Immutable source selection for isolated package runtimes (02 §6.5,
//! schema/05 T2). This uses the native package/tree model. Selection never
//! searches the host or a dependency namespace and performs no I/O.

use crate::check::locate::thing_identity;
use crate::diag::Diagnostic;
use crate::syntax::document::{Package, Thing, ThingTree};
use crate::syntax::folder::Folder;
use crate::value::Value;

/// Resolve an explicit source-local screen/template, or the source's own
/// manifest entry. An entryless library requires an explicit template.
pub(crate) fn selected_entry<'a>(source: &'a Package, explicit: Option<&str>) -> Option<&'a ThingTree> {
    let manifest_entry = || {
        source.manifest.options.iter().find(|(name, _)| name == "entry").and_then(|(_, member)| match &member
            .value
        {
            Value::Symbol(name) => Some(name.as_ref()),
            _ => None,
        })
    };
    let name = explicit.or_else(manifest_entry)?;
    source.screen(name).or_else(|| explicit.and_then(|name| source.template(name)))
}

/// The checks that need the actual immutable embedded source, rather than
/// only the host property's type. Called once for each vendored folder.
pub(crate) fn source_diagnostics(folder: &Folder, prefix: &str) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    for (file, tree) in folder.package.source_trees() {
        let mut stack = vec![(tree.root, Vec::new())];
        while let Some((id, mut path)) = stack.pop() {
            let Some(thing) = tree.get(id) else { continue };
            path.push(thing.name.as_str());
            for child in thing.children.iter().rev() {
                stack.push((*child, path.clone()));
            }
            let Some(Value::Text(pin)) = literal_source(thing) else { continue };
            let identity = format!("{prefix}{}", thing_identity(&file, &path));
            let diagnostic = |code, message: String| {
                Diagnostic::new(code, message)
                    .in_file(format!("{prefix}{file}"))
                    .with_identity(identity.clone())
            };
            if !crate::syntax::lexer::is_pin(pin) {
                out.push(diagnostic(
                    "D3404",
                    "A literal package source must be an owner/name@x.y.z pin.".into(),
                ));
                continue;
            }
            if !thing.children.is_empty()
                || thing.properties.iter().any(|(key, _)| {
                    key.starts_with("content.")
                        || matches!(key.as_str(), "structure.instance" | "structure.slot.placeholder")
                })
            {
                out.push(diagnostic("D3406", "An embedded package cannot share its thing with children, content, an instance or a slot placeholder.".into()));
            }
            let Some(source) = folder.embedded.get(pin.as_ref()) else { continue };
            let explicit = match thing.property("structure.package.entry").map(|member| &member.value) {
                Some(Value::Text(name)) => Some(name.as_ref()),
                Some(Value::None) | None => None,
                // A dynamic entry is resolved by its running package. It
                // must not be treated as a missing explicit entry here.
                Some(_) => continue,
            };
            if selected_entry(&source.folder.package, explicit).is_none() {
                out.push(diagnostic("D3405", match explicit {
                    Some(entry) => format!("The embedded source has no screen or template `{entry}`."),
                    None => "An embedded library needs an explicit template entry; an app needs its own manifest entry.".into(),
                }));
            }
        }
    }
    out
}

/// The source leaf has narrower coverage than its shorthand. `none` is
/// unassigned and falls back to the shorthand (03 §11). A computed value
/// is retained as computed; it cannot expose another literal at check time.
fn literal_source(thing: &Thing) -> Option<&Value> {
    thing
        .property("structure.package.source")
        .map(|member| &member.value)
        .filter(|value| !value.is_none())
        .or_else(|| thing.property("structure.package").map(|member| &member.value))
}

/// The native folder check shares the loader's exact source-entry rules,
/// including embedded sources declared inside a dependency or another
/// embedded source. This walk retains each package's lexical source map.
pub(crate) fn folder_diagnostics(folder: &Folder) -> Vec<Diagnostic> {
    let mut out = Vec::new();
    let mut stack = vec![(folder, String::new(), 0usize)];
    while let Some((folder, prefix, depth)) = stack.pop() {
        out.extend(source_diagnostics(folder, &prefix));
        if depth == 8 {
            // The native vendoring limit is enforced by the source
            // resolver. This focused check does not descend beyond it.
            continue;
        }
        for (alias, source) in &folder.dependencies {
            stack.push((&source.folder, format!("{prefix}packages/{alias}/"), depth + 1));
        }
        for (pin, source) in &folder.embedded {
            stack.push((&source.folder, format!("{prefix}embedded/{pin}/"), depth + 1));
        }
    }
    crate::diag::sort_and_dedup(&mut out);
    out
}
