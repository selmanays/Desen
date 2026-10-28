//! A single native selection owner for things and authored source nodes.
//! Source identities come from the same structural visitor as the line map.

use super::{ThingRef, tree};
use crate::syntax::{document::Package, lines};
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SelectedNode {
    Thing(ThingRef),
    Source(String),
}
impl SelectedNode {
    pub fn identity(&self) -> String {
        match self {
            Self::Thing(thing) => thing.identity(),
            Self::Source(identity) => identity.clone(),
        }
    }
    pub fn thing(&self) -> Option<&ThingRef> {
        match self {
            Self::Thing(thing) => Some(thing),
            Self::Source(_) => None,
        }
    }
    pub(super) fn resolve(document: &Package, identity: &str, index: &NodeIndex) -> Option<Self> {
        if let Some(thing) = tree::thing_at(document, identity) {
            return Some(Self::Thing(thing));
        }
        index.contains(document, identity).then(|| Self::Source(identity.to_string()))
    }
}

/// The immutable editor document owns this lazy per-file index. Editor clones
/// share it; a document change creates a fresh index. No formatting is needed.
#[derive(Debug, Default)]
pub(super) struct NodeIndex {
    files: RefCell<BTreeMap<String, Rc<BTreeSet<String>>>>,
}
impl NodeIndex {
    pub(super) fn in_file(&self, document: &Package, file: &str) -> Option<Rc<BTreeSet<String>>> {
        if let Some(found) = self.files.borrow().get(file) {
            return Some(found.clone());
        }
        let found = Rc::new(lines::node_identities(document, file)?);
        self.files.borrow_mut().insert(file.to_string(), found.clone());
        Some(found)
    }
    fn contains(&self, document: &Package, identity: &str) -> bool {
        let Some((file, _)) = identity.split_once('#') else {
            return false;
        };
        self.in_file(document, file).is_some_and(|found| found.contains(identity))
    }
}

#[cfg(test)]
mod native_ir_tests {
    use super::*;
    use crate::syntax::document::{File, Thing, ThingId};
    fn package() -> Package {
        let files = [
            ("package.dsn".into(), b"desen 1\n\npackage acme/ir\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: home\n".to_vec()),
            ("pages/home.dsn".into(), b"page home\n\nthing home\n  structure.screen: true\n\n  thing child\n    content.text.value: \"Child\"\n".to_vec()),
        ];
        let (package, diagnostics) = crate::syntax::parse_package(&files);
        assert!(diagnostics.is_empty(), "{diagnostics:?}");
        package.unwrap()
    }
    #[test]
    fn native_source_index_reuses_printer_topology_and_lexical_identity_guards() {
        let good = package();
        let identity = "pages/home.dsn#home/child@content.text.value";
        assert!(lines::node_identities(&good, "pages/home.dsn").unwrap().contains(identity));
        assert!(crate::editor::Editor::new(&good).canonical_bytes().is_some());
        for kind in ["shared", "missing-child", "invalid-name", "cycle"] {
            let mut bad = good.clone();
            let tree = &mut bad.pages.get_mut("home").unwrap().trees[0];
            match kind {
                "cycle" => tree.things[1].children.push(tree.root),
                "shared" => tree.things[0].children.push(ThingId(1)),
                "missing-child" => tree.things[0].children.push(ThingId(u32::MAX)),
                _ => tree.things[1].name = "bad/name".into(),
            }
            assert!(crate::syntax::printer::format_file(&File::Page(bad.pages["home"].clone())).is_none());
            assert!(lines::node_identities(&bad, "pages/home.dsn").is_none(), "{kind}");
            let editor = crate::editor::Editor::new(&bad);
            assert!(editor.apply(&crate::editor::Command::SelectNode(identity.into())).is_err(), "{kind}");
        }
    }
    #[test]
    fn native_source_index_keeps_the_existing_authored_depth_limit() {
        let mut document = package();
        let tree = &mut document.pages.get_mut("home").unwrap().trees[0];
        tree.things.truncate(1);
        tree.things[0].children.clear();
        for depth in 1..=crate::syntax::lexer::MAX_NESTING {
            let next = ThingId(tree.things.len() as u32);
            tree.things[depth - 1].children.push(next);
            tree.things.push(Thing::new(&format!("node{depth}")));
        }
        assert!(crate::syntax::printer::format_file(&File::Page(document.pages["home"].clone())).is_some());
        assert!(lines::node_identities(&document, "pages/home.dsn").is_some());
        let tree = &mut document.pages.get_mut("home").unwrap().trees[0];
        let next = ThingId(tree.things.len() as u32);
        tree.things.last_mut().unwrap().children.push(next);
        tree.things.push(Thing::new("too-deep"));
        assert!(crate::syntax::printer::format_file(&File::Page(document.pages["home"].clone())).is_none());
        assert!(lines::node_identities(&document, "pages/home.dsn").is_none());
    }
}
