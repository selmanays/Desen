//! The editor's readable lexical values, resolved by the same checker as
//! property expressions (08 §8.6, 05 §6.1).

use std::collections::BTreeSet;
use std::rc::Rc;

use super::model::{Model, unprinted_file_docs};
use super::{Checker, Cx, EventTy, Site, TextMap};
use crate::syntax::document::Package;
use crate::syntax::node::{Node, expr};
use crate::types::Type;
use crate::value::Value;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EditorRead {
    pub value: Value,
    pub ty: Type,
    pub test: bool,
}

pub(crate) fn editor_reads(package: &Package, identity: &str) -> Vec<EditorRead> {
    let docs = unprinted_file_docs(package.clone());
    let model = Model::new(&docs);
    let types = super::package_types(package);
    let text = TextMap::empty();
    let mut checker = Checker::new(Some(&model), &types, &text);
    let Some(site) = model.trees.iter().enumerate().find_map(|(tree, doc)| {
        doc.things
            .iter()
            .position(|thing| thing.identity == identity)
            .map(|thing| Site { tree, thing: thing as u32 })
    }) else {
        return Vec::new();
    };
    let Some(tree) = model.tree(site.tree) else { return Vec::new() };
    let mut seen = BTreeSet::new();
    let mut names = Vec::new();
    for id in tree.chain(site.thing) {
        let Some(thing) = tree.info(id) else { continue };
        if let Some(each) = &thing.each {
            for name in [&each.item, &each.index].into_iter().flatten() {
                if seen.insert(name.clone()) {
                    names.push(name.clone());
                }
            }
        }
        for declaration in &thing.decls {
            if seen.insert(declaration.name.clone()) {
                names.push(declaration.name.clone());
            }
        }
    }
    let cx = Cx::new(Some(site), EventTy::Missing).reactive(true);
    let mut out = Vec::new();
    for name in names {
        let value = expr(Node::Var { name: Rc::clone(&name) });
        let before = checker.unresolved;
        checker.quiet += 1;
        let ty = checker.expr(&value, None, &cx);
        checker.quiet -= 1;
        if checker.unresolved != before {
            continue;
        }
        checker.out.clear();
        checker.test(&value, &cx);
        let test = !checker.out.iter().any(|diagnostic| diagnostic.is_error());
        checker.out.clear();
        out.push(EditorRead { value, ty, test });
    }
    out
}
