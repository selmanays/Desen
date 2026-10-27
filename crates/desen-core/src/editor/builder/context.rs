use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use super::BuilderBinding;
use crate::check::{Checker, Cx, EventTy, KeyForm, Model, PackageTypes, Site};
use crate::editor::{Editor, LineRef, Rejection, tree};
use crate::schema::Class;
use crate::syntax::node::{Node, expr};
use crate::types::lower::{NameContext, lower_param};
use crate::types::{Type, TypeEnv};
use crate::value::Value;

#[derive(Debug, Clone)]
pub(super) struct Context {
    pub expected: Type,
    pub bindings: Vec<BuilderBinding>,
    pub types: PackageTypes,
    pub constant: bool,
    pub declarations: bool,
    pub lvalue: bool,
    pub used_names: BTreeSet<String>,
    pub writable: BTreeMap<String, Type>,
}

impl Context {
    pub fn of(editor: &Editor, line: &LineRef) -> Result<Self, Rejection> {
        let files = crate::check::unprinted_file_docs(editor.document().clone());
        let model = Model::new(&files);
        let identity = line.thing.identity();
        let site = model
            .trees
            .iter()
            .enumerate()
            .find_map(|(tree, source)| {
                source
                    .things
                    .iter()
                    .position(|thing| thing.identity == identity)
                    .map(|thing| Site { tree, thing: thing as u32 })
            })
            .ok_or_else(|| Rejection::new(format!("There is no thing `{identity}`.")))?;
        let types = crate::check::package_types(editor.document());
        let text = crate::check::locate::TextMap::empty();
        let mut checker = Checker::new(Some(&model), &types, &text);
        let mut cx = Cx::new(Some(site), EventTy::Missing).reactive(true);
        let (expected, constant, declarations, lvalue) = if line.is_argument() {
            let thing = tree::thing(editor.document(), &line.thing)
                .ok_or_else(|| Rejection::new("The argument has no thing."))?;
            let template = match thing.property("structure.instance").map(|m| &m.value) {
                Some(Value::Symbol(name)) => editor.document().template(name),
                _ => None,
            };
            let parameter = template
                .and_then(|t| t.root())
                .and_then(|root| tree::parameters(root).into_iter().find(|p| *p.name == line.key));
            let ty = parameter
                .and_then(|p| p.ty)
                .and_then(|ty| lower_param(&ty, NameContext::Package).ok())
                .ok_or_else(|| Rejection::new("The argument has no supported declared type."))?;
            (ty.ty, false, false, ty.bind)
        } else {
            let form = crate::check::classify(&line.key).map_err(|e| Rejection::new(e.message))?;
            match form {
                KeyForm::Plain(entry) if entry.class == Class::Declaration => {
                    if entry.path != "state.local" {
                        return Err(Rejection::new(
                            "The value builder currently builds state.local declarations only.",
                        ));
                    }
                    (Type::Any, true, true, false)
                }
                KeyForm::Plain(entry) => {
                    let ty = checker
                        .property_type(entry, Some(site))
                        .ok_or_else(|| Rejection::new("This line has no supported value-builder type."))?;
                    (ty, entry.is_static, false, false)
                }
                KeyForm::Event { entry, .. } => {
                    cx.event = crate::check::payload_of(entry);
                    (Type::Action, false, false, false)
                }
                KeyForm::When { .. } => (Type::Action, false, false, false),
                _ => {
                    return Err(Rejection::new(
                        "This handler's scope is not yet supported by the value builder.",
                    ));
                }
            }
        };
        let source = model.tree(site.tree).ok_or_else(|| Rejection::new("The thing has no source."))?;
        let mut names = Vec::new();
        for thing in source.chain(site.thing).into_iter().filter_map(|id| source.info(id)) {
            if let Some(each) = &thing.each {
                names.extend(each.item.iter().chain(each.index.iter()).cloned());
            }
            names.extend(thing.decls.iter().map(|d| d.name.clone()));
        }
        let mut seen = BTreeSet::new();
        let mut bindings = Vec::new();
        for name in names {
            if seen.insert(name.clone()) && checker.lookup(&name, &cx).is_some() {
                add_binding(&mut checker, &cx, expr(Node::Var { name }), &mut bindings);
            }
        }
        if let EventTy::Fields(fields) = &cx.event {
            let fields = fields.iter().map(|(name, _)| name.clone()).collect::<Vec<_>>();
            for name in fields {
                add_binding(
                    &mut checker,
                    &cx,
                    expr(Node::Member { target: expr(Node::Event), name }),
                    &mut bindings,
                );
            }
        }
        for thing in &source.things {
            add_binding(
                &mut checker,
                &cx,
                expr(Node::Thing { name: Rc::from(thing.thing.name.as_str()), keys: Vec::new() }),
                &mut bindings,
            );
        }
        for collection in editor.document().variables.values() {
            let Some(ty) = crate::types::lower::lower(&collection.ty, NameContext::Package).ok() else {
                continue;
            };
            for entry in &collection.entries {
                let value = expr(Node::Variable {
                    collection: Rc::from(collection.name.as_str()),
                    entry: Rc::from(entry.name.as_str()),
                });
                bindings.push(BuilderBinding {
                    label: format!("var({}.{})", collection.name, entry.name),
                    value,
                    ty: ty.clone(),
                });
            }
        }
        let mut used_names: BTreeSet<_> = source
            .things
            .iter()
            .flat_map(|thing| {
                thing.decls.iter().map(|d| d.name.to_string()).chain(
                    thing
                        .each
                        .iter()
                        .flat_map(|e| e.item.iter().chain(e.index.iter()))
                        .map(ToString::to_string),
                )
            })
            .collect();
        for thing in &source.things {
            for member in
                thing.thing.arguments.values().chain(thing.thing.properties.iter().map(|(_, member)| member))
            {
                collect_names(&member.value, &mut used_names);
            }
        }
        if lvalue {
            bindings.retain(|binding| {
                if !matches!(binding.value.as_node(), Some(Node::Var { .. })) {
                    return false;
                }
                let before = checker.out.len();
                checker.lvalue(&binding.value, &cx);
                let writable = checker.out.len() == before;
                checker.out.truncate(before);
                writable
            });
        }
        Ok(Self {
            expected,
            bindings,
            types,
            constant,
            declarations,
            lvalue,
            used_names,
            writable: BTreeMap::new(),
        })
    }

    pub fn expand(&self, ty: &Type, depth: u32) -> Type {
        if depth < 32
            && let Type::Named(name) = ty
            && let Some(named) = self.types.named(name)
        {
            return self.expand(&named.definition, depth + 1);
        }
        ty.clone()
    }
}

fn collect_names(value: &Value, names: &mut BTreeSet<String>) {
    match value {
        Value::List(items) => items.iter().for_each(|value| collect_names(value, names)),
        Value::Record(record) => record.iter().for_each(|(_, value)| collect_names(value, names)),
        Value::Expr(node) => {
            match &**node {
                Node::Let { name, .. } => {
                    names.insert(name.to_string());
                }
                Node::Lambda { params, .. } => names.extend(params.iter().map(ToString::to_string)),
                Node::Each { item, index, .. } => {
                    names.extend(std::iter::once(item).chain(index.iter()).map(ToString::to_string))
                }
                Node::Repeat { item, index, .. } => {
                    names.extend(item.iter().chain(index.iter()).map(ToString::to_string))
                }
                _ => {}
            }
            crate::syntax::normal::for_each_child(node, &mut |value| collect_names(value, names));
        }
        _ => {}
    }
}

fn add_binding(checker: &mut Checker<'_>, cx: &Cx, value: Value, out: &mut Vec<BuilderBinding>) {
    let before = checker.out.len();
    let ty = checker.expr(&value, None, cx);
    if checker.out.len() == before
        && let Some(label) = crate::syntax::format_value("value", &value, true)
    {
        out.push(BuilderBinding { label, value, ty });
    }
    checker.out.truncate(before);
}
