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

/// A navigation choice may be a schema group, which is not itself a
/// readable value. Only a terminal read has a type and can fill a hole.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EditorMember {
    pub value: Value,
    pub read: Option<EditorRead>,
}

fn in_scope<R>(
    package: &Package,
    identity: &str,
    key: Option<&str>,
    guards: &[(Value, bool)],
    action: impl FnOnce(&mut Checker<'_>, &Cx, &Model<'_>, Site) -> R,
) -> Option<R> {
    let types = super::package_types(package);
    in_scope_with_types(package, &types, identity, key, guards, action)
}

fn in_scope_with_types<R>(
    package: &Package,
    types: &super::PackageTypes,
    identity: &str,
    key: Option<&str>,
    guards: &[(Value, bool)],
    action: impl FnOnce(&mut Checker<'_>, &Cx, &Model<'_>, Site) -> R,
) -> Option<R> {
    let docs = unprinted_file_docs(package.clone());
    let model = Model::new(&docs);
    let text = TextMap::empty();
    let mut checker = Checker::new(Some(&model), types, &text);
    let site = model.trees.iter().enumerate().find_map(|(tree, doc)| {
        doc.things
            .iter()
            .position(|thing| thing.identity == identity)
            .map(|thing| Site { tree, thing: thing as u32 })
    })?;
    let mut cx = match key {
        Some(key) if key.contains('.') => checker.value_context(key, Some(site))?,
        Some(_) => {
            let mut cx = Cx::new(Some(site), EventTy::Missing).reactive(true);
            cx.limits.own = Some((site, "An instance argument"));
            cx
        }
        None => Cx::new(Some(site), EventTy::Missing).reactive(true),
    };
    if checker.out.iter().any(crate::diag::Diagnostic::is_error) {
        return None;
    }
    for (guard, positive) in guards {
        let facts = checker.facts(guard, &cx);
        cx = cx.with_facts(if *positive { &facts.pos } else { &facts.neg });
    }
    Some(action(&mut checker, &cx, &model, site))
}

fn read(checker: &mut Checker<'_>, cx: &Cx, value: Value) -> Option<EditorRead> {
    checker.out.clear();
    let before = checker.unresolved;
    let ty = checker.expr(&value, None, cx);
    if checker.unresolved != before || checker.out.iter().any(crate::diag::Diagnostic::is_error) {
        return None;
    }
    checker.out.clear();
    checker.test(&value, cx);
    let test = !checker.out.iter().any(crate::diag::Diagnostic::is_error);
    checker.out.clear();
    Some(EditorRead { value, ty, test })
}

pub(crate) fn editor_reads_for(
    package: &Package,
    identity: &str,
    key: Option<&str>,
    guards: &[(Value, bool)],
) -> Vec<EditorRead> {
    in_scope(package, identity, key, guards, |checker, cx, model, site| {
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
        let mut out = Vec::new();
        for name in names {
            let value = expr(Node::Var { name: Rc::clone(&name) });
            if let Some(read) = read(checker, cx, value) {
                out.push(read);
            }
        }
        out
    })
    .unwrap_or_default()
}

pub(crate) fn editor_read_roots(
    package: &Package,
    identity: &str,
    key: &str,
    guards: &[(Value, bool)],
) -> Vec<EditorRead> {
    let mut roots = editor_reads_for(package, identity, Some(key), guards);
    roots.extend(
        in_scope(package, identity, Some(key), guards, |checker, cx, model, site| {
            let mut values = vec![expr(Node::SelfRef), expr(Node::Parent), expr(Node::Event)];
            if let Some(tree) = model.tree(site.tree) {
                values.extend(tree.things.iter().map(|thing| {
                    expr(Node::Thing { name: thing.thing.name.clone().into(), keys: Vec::new() })
                }));
            }
            values.into_iter().filter_map(|value| read(checker, cx, value)).collect::<Vec<_>>()
        })
        .unwrap_or_default(),
    );
    roots
}

pub(crate) fn editor_infer(
    package: &Package,
    identity: &str,
    key: &str,
    guards: &[(Value, bool)],
    value: &Value,
) -> Option<EditorRead> {
    in_scope(package, identity, Some(key), guards, |checker, cx, _, _| read(checker, cx, value.clone()))
        .flatten()
}

pub(crate) fn editor_read_members(
    package: &Package,
    identity: &str,
    key: &str,
    guards: &[(Value, bool)],
    value: &Value,
) -> Vec<EditorMember> {
    in_scope(package, identity, Some(key), guards, |checker, cx, _, _| {
        let mut base = value;
        let mut segments = Vec::new();
        while let Some(Node::Member { target, name }) = base.as_node() {
            segments.push(name.clone());
            base = target;
        }
        segments.reverse();
        let path = segments.iter().map(|name| &**name).collect::<Vec<_>>().join(".");
        let base_read = read(checker, cx, base.clone());
        let capability = base_read.as_ref().is_some_and(|r| checker.is_thing(&r.ty))
            && (path.is_empty() || crate::schema::children(&path).next().is_some());
        if capability {
            return crate::schema::children(&path)
                .map(|entry| {
                    let value = expr(Node::Member { target: value.clone(), name: entry.name().into() });
                    let read = read(checker, cx, value.clone());
                    EditorMember { value, read }
                })
                .filter(|m| {
                    m.read.is_some() || {
                        let Some(Node::Member { name, .. }) = m.value.as_node() else { return false };
                        let child = if path.is_empty() { name.to_string() } else { format!("{path}.{name}") };
                        crate::schema::children(&child).next().is_some()
                    }
                })
                .collect();
        }
        let Some(current) = read(checker, cx, value.clone()) else { return Vec::new() };
        let names: Vec<Rc<str>> = match checker.expand(&current.ty.non_optional()) {
            Type::Record(fields) => fields.iter().map(|field| field.name.clone()).collect(),
            Type::Source(_) => ["value", "status", "error", "more", "reloading", "paging"]
                .into_iter()
                .map(Rc::from)
                .collect(),
            Type::Handle(_) => {
                ["id", "status", "progress", "result", "last", "error"].into_iter().map(Rc::from).collect()
            }
            Type::File => ["name", "type", "size", "image"].into_iter().map(Rc::from).collect(),
            _ => return Vec::new(),
        };
        names
            .into_iter()
            .filter_map(|name| {
                let value = expr(Node::Member { target: value.clone(), name });
                read(checker, cx, value.clone()).map(|read| EditorMember { value, read: Some(read) })
            })
            .collect()
    })
    .unwrap_or_default()
}

/// Checks a candidate expression in its real line scope. An unfinished
/// operand may be a hole; every diagnostic other than D6203 still rules
/// out that candidate before the editor tries a whole-package completion.
pub(crate) fn editor_expression_valid(
    package: &Package,
    types: &super::PackageTypes,
    identity: &str,
    key: &str,
    guards: &[(Value, bool)],
    value: &Value,
    expected: (&Type, bool),
) -> bool {
    in_scope_with_types(package, types, identity, Some(key), guards, |checker, cx, _, _| {
        if expected.1 {
            checker.test(value, cx);
        } else {
            checker.expr(value, Some(expected.0), cx);
        }
        !checker.out.iter().any(|d| d.is_error() && d.code != "D6203")
    })
    .unwrap_or(false)
}

pub(crate) fn editor_infer_with_types(
    package: &Package,
    types: &super::PackageTypes,
    identity: &str,
    key: &str,
    guards: &[(Value, bool)],
    value: &Value,
) -> Option<EditorRead> {
    in_scope_with_types(package, types, identity, Some(key), guards, |checker, cx, _, _| {
        read(checker, cx, value.clone())
    })
    .flatten()
}
