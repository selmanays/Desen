//! Compiling a document with check errors (spec 08 §11.1): the canvas, the
//! preview and the editor run every document, and a line the checker finds
//! an error or a hole in drops out of the program instead of stopping it.
//!
//! `sanitize` rewrites the document's thing files so that `Program` lowers
//! what item 1–4 leave of them:
//! - an argument or property line with an error or a hole is removed, so
//!   its leaf falls to its next source (item 1); a `structure.instance`
//!   line stays, since an instance whose template is not found is an empty
//!   thing (item 5, `Program::for_canvas`);
//! - a handler, trigger or handle line with an error or a hole is removed:
//!   it is not attached (item 2);
//! - a `state.local` or `state.derived` entry with an error or a hole is a
//!   cell of type `any` holding `none` (item 3);
//! - a `data.binding` entry with an error or a hole is a source that is
//!   `empty` and never loads (item 4).
//!
//! Item 6 (a fill for an unknown slot) needs nothing: no placeholder takes
//! it. Item 7 (a missing required argument) is the runtime's and
//! `Program::for_canvas`'s. Item 8 (a file that does not parse) has no
//! place in a document value, which holds only parsed files.

use std::collections::BTreeSet;

use crate::diag::{Diagnostic, Severity};
use crate::syntax::document::{Member, Package, ThingTree};
use crate::syntax::identity::{entry_identity, member_identity, thing_identity};
use crate::syntax::node::{DeclEntry, Node, hole};
use crate::syntax::normal::has_hole;
use crate::value::Value;

/// The document with the lines and entries that items 1–4 leave out
/// removed or neutralized.
pub fn sanitize(package: &Package, diagnostics: &[Diagnostic]) -> Package {
    let errors: BTreeSet<&str> = diagnostics
        .iter()
        .filter(|d| d.severity == Severity::Error)
        .filter_map(|d| d.identity.as_deref())
        .collect();
    let mut out = package.clone();
    for (name, page) in &mut out.pages {
        for tree in &mut page.trees {
            tree_lines(&format!("pages/{name}.dsn"), tree, &errors);
        }
    }
    for (name, tree) in &mut out.templates {
        tree_lines(&format!("templates/{name}.dsn"), tree, &errors);
    }
    out
}

fn tree_lines(file: &str, tree: &mut ThingTree, errors: &BTreeSet<&str>) {
    // Each thing's path in its file, from its parent's.
    let mut paths: Vec<Option<Vec<String>>> = vec![None; tree.things.len()];
    let mut stack = vec![(tree.root, Vec::new())];
    while let Some((id, parent)) = stack.pop() {
        let Some(thing) = tree.get(id) else { continue };
        let mut path: Vec<String> = parent;
        path.push(thing.name.clone());
        for child in &thing.children {
            stack.push((*child, path.clone()));
        }
        if let Some(slot) = paths.get_mut(id.0 as usize) {
            *slot = Some(path);
        }
    }
    for (thing, path) in tree.things.iter_mut().zip(paths) {
        let Some(path) = path else { continue };
        let steps: Vec<&str> = path.iter().map(String::as_str).collect();
        let identity = thing_identity(file, &steps);
        let faulty = |key: &str, member: &Member| {
            has_hole(&member.value) || errors.contains(member_identity(&identity, key).as_str())
        };
        thing.arguments.retain(|key, member| !faulty(key, member));
        thing.properties.retain_mut(|(key, member)| {
            let line = member_identity(&identity, key);
            match key.as_str() {
                "state.local" | "state.derived" | "data.binding" => {
                    entries(&mut member.value, &line, key == "data.binding", errors);
                    true
                }
                "structure.instance" => true,
                // Handler, trigger and handle lines (item 2) go like any other.
                _ => !faulty(key, member),
            }
        });
    }
}

/// Neutralizes the faulty entries of a declaration value (items 3–4).
fn entries(value: &mut Value, line: &str, source: bool, errors: &BTreeSet<&str>) {
    let Some(Node::Declarations { entries }) = value.as_node() else { return };
    let mut entries: Vec<DeclEntry> = entries.clone();
    let mut changed = false;
    for entry in &mut entries {
        let id = entry_identity(line, &entry.name, true);
        let holed = entry.ty.as_ref().is_some_and(has_hole) || entry.value.as_ref().is_some_and(has_hole);
        if !(holed || errors.contains(id.as_str())) {
            continue;
        }
        changed = true;
        if source {
            // A hole makes a source that never loads.
            entry.value = Some(hole());
        } else {
            entry.ty = None;
            entry.value = Some(Value::None);
        }
    }
    if changed {
        *value = Value::expr(Node::Declarations { entries });
    }
}
