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
        CreateKind::Type | CreateKind::ContractType => numbered("Type", 1, |name| {
            document
                .types
                .iter()
                .flat_map(|f| &f.types)
                .chain(document.contract.iter().flat_map(|c| &c.types))
                .any(|t| Some(t.name.as_str()) != ignore && t.name == name)
        }),
        CreateKind::ActionMember | CreateKind::DataMember => numbered("member", 1, |name| {
            document
                .contract
                .iter()
                .flat_map(|c| c.data.iter().chain(&c.actions))
                .any(|m| Some(m.name.as_str()) != ignore && m.name == name)
        }),
        CreateKind::Collection => numbered("collection", 1, |name| {
            document
                .variables
                .keys()
                .any(|taken| Some(taken.as_str()) != ignore && taken.eq_ignore_ascii_case(name))
        }),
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
        let Some(tree) = document.template(&name) else { continue };
        for (id, _) in super::tree::preorder(tree) {
            let instance = tree.get(id).and_then(|t| t.property("structure.instance"));
            if let Some(Value::Symbol(target)) = instance.map(|m| &m.value) {
                stack.push(target.to_string());
            }
        }
    }
    false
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
