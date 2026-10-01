//! The names the editor gives (08 §8.7): the smallest free number, in the
//! scope the name must be unique in.

use std::collections::BTreeSet;

use super::{CreateKind, Page, PageKind, Target};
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

/// An independent root's name, unique among roots of its page.
pub(crate) fn root_name(document: &Package, page: &Page, ignore: Option<&str>, prefix: &str) -> String {
    let taken: BTreeSet<&str> = document
        .pages
        .get(&page.name)
        .into_iter()
        .flat_map(|p| p.trees.iter())
        .filter_map(ThingTree::root)
        .map(|root| root.name.as_str())
        .filter(|name| Some(*name) != ignore)
        .collect();
    numbered(prefix, 1, |name| taken.contains(name))
}

/// A page's name, unique without regard to letter case.
pub(crate) fn page_name(document: &Package, ignore: Option<&str>) -> String {
    let taken: BTreeSet<String> = document
        .pages
        .keys()
        .filter(|name| Some(name.as_str()) != ignore)
        .map(|name| name.to_ascii_lowercase())
        .collect();
    numbered("page", 1, |name| taken.contains(name))
}

pub(crate) fn create_name(document: &Package, kind: CreateKind, ignore: Option<&str>) -> String {
    match kind {
        CreateKind::Page => page_name(document, ignore),
        CreateKind::Template => numbered("template", 1, |name| {
            document
                .templates
                .keys()
                .any(|taken| Some(taken.as_str()) != ignore && taken.eq_ignore_ascii_case(name))
                || document.screens().any(|(taken, _)| taken == name)
        }),
    }
}

/// The engine's name for a thing or a page (08 §8.7), its own name
/// ignored (§8.7 item 2): `<T>-<n>` for an instance of T, `thing-<n>` for
/// another thing, `page-<n>` for a page and `template-<n>` for a definition. `None` when
/// the document has no such node.
pub(crate) fn engine_name(document: &Package, target: &Target) -> Option<String> {
    match target {
        Target::Thing(thing_ref) => {
            if thing_ref.page.kind == PageKind::Template && thing_ref.is_root() {
                super::tree::thing(document, thing_ref)?;
                return Some(create_name(document, CreateKind::Template, Some(thing_ref.name())));
            }
            let tree = super::tree::tree(document, thing_ref)?;
            let id = super::tree::find(tree, &thing_ref.path)?;
            let prefix = match tree.get(id).and_then(|t| t.property("structure.instance")).map(|m| &m.value) {
                Some(Value::Symbol(template)) => template.to_string(),
                Some(value) => match value.as_node() {
                    Some(crate::syntax::node::Node::Qualified { name, .. }) => name.to_string(),
                    _ => "thing".to_string(),
                },
                None => "thing".to_string(),
            };
            Some(if thing_ref.is_root() {
                root_name(document, &thing_ref.page, Some(thing_ref.name()), &prefix)
            } else {
                thing_name(tree, Some(id), &prefix)
            })
        }
        Target::Page(page) => Some(create_name(
            document,
            match page.kind {
                PageKind::Page => CreateKind::Page,
                PageKind::Template => CreateKind::Template,
            },
            Some(&page.name),
        )),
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

/// VAR names are generated in the complete independent definition subtree
/// (08 §8.7), including nested function and action declarations.
pub(crate) fn var_names(tree: &ThingTree) -> BTreeSet<String> {
    let mut taken = BTreeSet::new();
    for thing in &tree.things {
        for member in thing.properties.iter().map(|(_, member)| member).chain(thing.arguments.values()) {
            var_names_value(&member.value, &mut taken);
        }
    }
    taken
}

/// The variable names a new name at `path` could shadow or be shadowed by
/// (D1001): what the thing's ancestors, the thing itself and the things it
/// contains declare. Another branch of the tree cannot see the name. A line
/// that is being replaced frees what it declared (`except`).
pub(crate) fn var_names_around(tree: &ThingTree, path: &[String], except: &str) -> BTreeSet<String> {
    let mut taken = BTreeSet::new();
    for (id, here) in super::tree::preorder(tree) {
        if !(here.starts_with(path) || path.starts_with(&here)) {
            continue;
        }
        let Some(thing) = tree.get(id) else { continue };
        let own = here == path;
        // An ancestor passes down only what it declares; the action locals
        // and lambda parameters of its own expressions stay inside them.
        let above = !own && path.starts_with(&here);
        let lines =
            thing.properties.iter().filter(|(key, _)| !(own && key == except)).map(|(_, member)| member);
        for member in lines.chain(thing.arguments.values()) {
            if above {
                declared_names_value(&member.value, &mut taken);
            } else {
                var_names_value(&member.value, &mut taken);
            }
        }
    }
    taken
}

/// The names a thing declares for the things below it: its declarations and
/// its `structure.each` aliases.
fn declared_names_value(value: &Value, taken: &mut BTreeSet<String>) {
    use crate::syntax::node::Node;
    super::refs::visit(value, &mut |node| match node {
        Node::Declarations { entries } => taken.extend(entries.iter().map(|entry| entry.name.to_string())),
        Node::Repeat { item, index, .. } => {
            taken.extend(item.iter().chain(index.iter()).map(ToString::to_string))
        }
        _ => {}
    });
}

pub(crate) fn var_names_value(value: &Value, taken: &mut BTreeSet<String>) {
    use crate::syntax::node::Node;
    super::refs::visit(value, &mut |node| match node {
        Node::Declarations { entries } => taken.extend(entries.iter().map(|entry| entry.name.to_string())),
        Node::Lambda { params, .. } => taken.extend(params.iter().map(ToString::to_string)),
        Node::Let { name, .. } => {
            taken.insert(name.to_string());
        }
        Node::Repeat { item, index, .. } => {
            taken.extend(item.iter().chain(index.iter()).map(ToString::to_string))
        }
        Node::Each { item, index, .. } => {
            taken.insert(item.to_string());
            taken.extend(index.iter().map(ToString::to_string));
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn template_names_skip_screen_exports_and_require_a_real_rename_target() {
        let files = [
            ("package.dsn", "desen 1\n\npackage test/names\n  version: \"0.0.0\"\n  engine: \"1.0\"\n"),
            ("pages/work.dsn", "page work\n\nthing template-1\n  structure.screen: true\n"),
            ("templates/template-2.dsn", "thing template-2\n  structure.template: true\n"),
        ]
        .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()));
        let (package, diagnostics) = crate::syntax::parse_package(&files);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        assert!(package.is_some(), "canonical files must produce a package");
        let Some(package) = package else { return };
        assert_eq!(create_name(&package, CreateKind::Template, None), "template-3");
        let missing = Target::Thing(super::super::ThingRef {
            page: Page::template("template-2"),
            path: vec!["missing".to_string()],
        });
        assert_eq!(engine_name(&package, &missing), None);
    }
}
