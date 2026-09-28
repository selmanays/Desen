//! The names the editor gives (08 §8.7): the smallest free number, in the
//! scope the name must be unique in.

use std::collections::BTreeSet;

use super::{PageKind, Target};
use crate::syntax::document::{Package, ThingId, ThingTree};
use crate::value::Value;

/// `<prefix>-<n>` with the smallest n ≥ 1 that no other thing of the file
/// is named; `ignore` is the thing being renamed (08 §8.7 item 2).
pub(crate) fn thing_name(tree: &ThingTree, ignore: Option<ThingId>, prefix: &str) -> String {
    let taken: BTreeSet<&str> = super::tree::preorder(tree)
        .into_iter()
        .filter(|(id, _)| Some(*id) != ignore)
        .filter_map(|(id, _)| tree.get(id).map(|t| t.name.as_str()))
        .collect();
    numbered(prefix, 1, |name| taken.contains(name))
}

/// A page's name: `screen-<n>` or `template-<n>`, free among every page's
/// file name, in any letter case.
pub(crate) fn page_name(document: &Package, kind: PageKind, ignore: Option<&str>) -> String {
    let taken: BTreeSet<String> = document
        .screens
        .keys()
        .chain(document.templates.keys())
        .filter(|name| Some(name.as_str()) != ignore)
        .map(|name| name.to_ascii_lowercase())
        .collect();
    let prefix = match kind {
        PageKind::Screen => "screen",
        PageKind::Template => "template",
    };
    numbered(prefix, 1, |name| taken.contains(name))
}

/// The engine's name for a thing or a page (08 §8.7), its own name
/// ignored (§8.7 item 2): `<T>-<n>` for an instance of T, `thing-<n>` for
/// another thing, `screen-<n>` and `template-<n>` for a page. `None` when
/// the document has no such node.
pub(crate) fn engine_name(document: &Package, target: &Target) -> Option<String> {
    match target {
        Target::Thing(thing_ref) => {
            let tree = super::tree::tree(document, &thing_ref.page)?;
            let id = super::tree::find(tree, &thing_ref.path)?;
            let prefix = match tree.get(id).and_then(|t| t.property("structure.instance")).map(|m| &m.value) {
                Some(Value::Symbol(template)) => template.to_string(),
                Some(value) => match value.as_node() {
                    Some(crate::syntax::node::Node::Qualified { name, .. }) => name.to_string(),
                    _ => "thing".to_string(),
                },
                None => "thing".to_string(),
            };
            Some(thing_name(tree, Some(id), &prefix))
        }
        Target::Page(page) => Some(page_name(document, page.kind, Some(&page.name))),
    }
}

/// `symbol-<n>`, free among `used`.
pub(crate) fn symbol_name(used: &[Value]) -> String {
    numbered("symbol", 1, |name| used.iter().any(|v| matches!(v, Value::Symbol(s) if &**s == name)))
}

/// `name-<n>` with the smallest free n ≥ 2 (08 §8.3 item 7).
pub(crate) fn suffixed(name: &str, taken: &[String]) -> String {
    numbered(name, 2, |candidate| taken.iter().any(|t| t == candidate))
}

fn numbered(prefix: &str, from: usize, taken: impl Fn(&str) -> bool) -> String {
    let mut n = from;
    loop {
        let name = format!("{prefix}-{n}");
        if !taken(&name) {
            return name;
        }
        n += 1;
    }
}

/// Whether template `to` is `from` or is reached from `from`'s body through
/// instances (03 §10): an instance of `from` inside `to` is recursive.
pub(crate) fn reaches(document: &Package, from: &str, to: &str) -> bool {
    let mut seen: BTreeSet<String> = BTreeSet::new();
    let mut stack = vec![from.to_string()];
    while let Some(name) = stack.pop() {
        if name == to {
            return true;
        }
        if !seen.insert(name.clone()) {
            continue;
        }
        let Some(tree) = document.templates.get(&name) else { continue };
        for (id, _) in super::tree::preorder(tree) {
            let instance = tree.get(id).and_then(|t| t.property("structure.instance"));
            if let Some(Value::Symbol(target)) = instance.map(|m| &m.value) {
                stack.push(target.to_string());
            }
        }
    }
    false
}
