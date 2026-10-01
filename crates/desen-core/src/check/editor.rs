//! The editor's readable lexical values, resolved by the same checker as
//! property expressions (08 §8.6, 05 §6.1).

use std::collections::BTreeSet;
use std::rc::Rc;

use super::model::{Model, unprinted_file_docs};
use super::{Checker, Cx, EventTy, LocalKind, Site, TextMap};
use crate::syntax::document::Package;
use crate::syntax::node::{MatchArm, MatchSubject, NameOrHole, Node, expr, hole};
use crate::types::Type;
use crate::value::Value;

/// Facts and lexical locals introduced by an unfinished expression.
#[derive(Debug, Clone, Default, PartialEq)]
pub(crate) struct EditorScope {
    pub steps: Vec<EditorScopeStep>,
    pub document: Option<Rc<Package>>,
    pub declaration: Option<EditorDeclaration>,
    pub repeat_key: bool,
    /// Key arguments are reactive and have no event binding. The flag
    /// says whether the whole argument is a test (`logic.when(c)`).
    pub key_argument: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EditorDeclaration {
    pub index: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum EditorScopeStep {
    Guard(Value, bool),
    Locals(Vec<(Rc<str>, Type)>),
    ActionPrefix(Vec<Value>),
    MatchArm { subject: MatchSubject, patterns: Vec<Value>, index: usize },
}

impl EditorScope {
    pub fn push(&mut self, guard: (Value, bool)) {
        self.steps.push(EditorScopeStep::Guard(guard.0, guard.1));
    }
    pub fn pop(&mut self) {
        self.steps.pop();
    }
    pub fn push_locals(&mut self, locals: &[(Rc<str>, Type)]) {
        self.steps.push(EditorScopeStep::Locals(locals.to_vec()));
    }
    pub fn push_actions(&mut self, values: Vec<Value>) {
        self.steps.push(EditorScopeStep::ActionPrefix(values));
    }
    pub fn push_match(&mut self, subject: MatchSubject, patterns: Vec<Value>, index: usize) {
        self.steps.push(EditorScopeStep::MatchArm { subject, patterns, index });
    }
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EditorRead {
    pub value: Value,
    pub ty: Type,
    pub test: bool,
}

/// A named contract action and its ordered, resolved parameter types.
pub(crate) type EditorInvocation = (Rc<str>, Vec<(Rc<str>, Type)>);

/// A navigation choice may be a schema group, which is not itself a
/// readable value. Only a terminal read has a type and can fill a hole.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct EditorMember {
    pub value: Value,
    pub read: Option<EditorRead>,
    pub callable: bool,
}

#[cfg(test)]
thread_local! {
    pub(crate) static EDITOR_MODELS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// An immutable model and type environment shared by one value query.
/// Every scoped operation still uses a fresh checker, so facts and locals
/// cannot escape the expression that introduced them.
pub(crate) struct EditorContext<'d> {
    model: Model<'d>,
    types: super::PackageTypes,
    sites: std::collections::BTreeMap<String, Site>,
}

impl std::ops::Deref for EditorContext<'_> {
    type Target = super::PackageTypes;

    fn deref(&self) -> &Self::Target {
        &self.types
    }
}

impl crate::types::TypeEnv for EditorContext<'_> {
    fn named(&self, name: &crate::types::TypeName) -> Option<&crate::types::NamedType> {
        crate::types::TypeEnv::named(&self.types, name)
    }
}

pub(crate) fn with_editor_context<R>(package: &Package, action: impl FnOnce(&EditorContext<'_>) -> R) -> R {
    let docs = unprinted_file_docs(package.clone());
    #[cfg(test)]
    EDITOR_MODELS.with(|count| count.set(count.get() + 1));
    let model = Model::new(&docs);
    let mut sites = std::collections::BTreeMap::new();
    for (tree, doc) in model.trees.iter().enumerate() {
        for (thing, info) in doc.things.iter().enumerate() {
            sites.entry(info.identity.clone()).or_insert(Site { tree, thing: thing as u32 });
        }
    }
    let context = EditorContext { model, types: super::package_types(package), sites };
    action(&context)
}

/// The same value-independent placement rules used by package checking.
pub(crate) fn editor_line_allowed(context: &EditorContext<'_>, identity: &str, key: &str) -> bool {
    let Some(&site) = context.sites.get(identity) else { return false };
    let Some(tree) = context.model.tree(site.tree) else { return false };
    let Some(info) = tree.info(site.thing) else { return false };
    let text = TextMap::empty();
    let mut checker = Checker::new(Some(&context.model), &context.types, &text);
    let target = super::model::member_id(info, key);
    checker.identity = Some(target.clone());
    checker.line_roles(info, tree.kind, site.thing == tree.root(), Some(key));
    !checker.out.iter().any(|d| d.is_error() && d.identity.as_ref() == Some(&target))
}

/// Check the local type itself before searching its initializer.
pub(crate) fn editor_local_type_allowed(context: &EditorContext<'_>, value: &Value) -> bool {
    let text = TextMap::empty();
    let mut checker = Checker::new(None, &context.types, &text);
    checker.local_written_type(value);
    !checker.out.iter().any(crate::diag::Diagnostic::is_error)
}

fn in_scope<R>(
    context: &EditorContext<'_>,
    identity: &str,
    key: Option<&str>,
    scope: &EditorScope,
    action: impl FnOnce(&mut Checker<'_>, &Cx, &Model<'_>, Site) -> R,
) -> Option<R> {
    if let Some(package) = scope.document.as_deref() {
        let docs = unprinted_file_docs(package.clone());
        #[cfg(test)]
        EDITOR_MODELS.with(|count| count.set(count.get() + 1));
        let model = Model::new(&docs);
        let site = model.trees.iter().enumerate().find_map(|(tree, doc)| {
            doc.things
                .iter()
                .position(|thing| thing.identity == identity)
                .map(|thing| Site { tree, thing: thing as u32 })
        })?;
        return in_model(&model, &context.types, site, key, scope, action);
    }
    let site = *context.sites.get(identity)?;
    in_model(&context.model, &context.types, site, key, scope, action)
}

fn in_model<R>(
    model: &Model<'_>,
    types: &super::PackageTypes,
    site: Site,
    key: Option<&str>,
    scope: &EditorScope,
    action: impl FnOnce(&mut Checker<'_>, &Cx, &Model<'_>, Site) -> R,
) -> Option<R> {
    let text = TextMap::empty();
    let mut checker = Checker::new(Some(model), types, &text);
    let mut cx = match key {
        Some("structure.each") if scope.repeat_key => Checker::repeat_context(Some(site), false),
        _ if scope.key_argument.is_some() => Cx::new(Some(site), EventTy::Missing).reactive(true),
        Some("state.local") if scope.declaration.is_some() => {
            let entry = scope.declaration.as_ref()?;
            let thing = model.thing(site.tree, site.thing)?;
            let names: Vec<_> = thing
                .decls
                .iter()
                .filter(|decl| decl.kind == super::model::DeclKind::Local)
                .map(|decl| decl.name.clone())
                .collect();
            Checker::local_default_context(Some(site), entry.index, &names)
        }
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
    for step in &scope.steps {
        match step {
            EditorScopeStep::Locals(locals) => {
                for (name, ty) in locals {
                    checker.push_local(name.clone(), ty.clone(), LocalKind::Lambda, false);
                }
            }
            EditorScopeStep::Guard(guard, positive) => {
                let facts = checker.facts(guard, &cx);
                cx = cx.with_facts(if *positive { &facts.pos } else { &facts.neg });
            }
            EditorScopeStep::ActionPrefix(values) => {
                let slot = checker.value_slot(key?, Some(site))?;
                for value in values {
                    checker.action(value, slot, &mut cx, true);
                }
            }
            EditorScopeStep::MatchArm { subject, patterns, index } => {
                let mut arms: Vec<_> = patterns
                    .iter()
                    .map(|pattern| MatchArm { pattern: pattern.clone(), value: hole() })
                    .collect();
                // The unfinished suffix has no arm facts. A wildcard only
                // closes this metadata probe; it never enters the draft.
                arms.push(MatchArm { pattern: expr(Node::Wild), value: hole() });
                let at = expr(Node::Match { subject: subject.clone(), arms: arms.clone() });
                cx = checker.match_arms(&at, subject, &arms, &cx, false).get(*index)?.clone();
            }
        }
        if checker.out.iter().any(|d| d.is_error() && d.code != "D6203") {
            return None;
        }
        checker.out.clear();
    }
    Some(action(&mut checker, &cx, model, site))
}

/// Each possible partial result is checked in its complete surrounding
/// expression. A fresh checker keeps inferred facts and call statics local
/// to that attempt; the domain comes from the ordinary arithmetic relation.
fn in_completion_scope(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    mut action: impl FnMut(&mut Checker<'_>, &Cx, &Model<'_>, Site) -> bool,
) -> Option<bool> {
    let mut attempts = vec![std::collections::BTreeMap::new()];
    while let Some(chosen) = attempts.pop() {
        let (accepted, pending) =
            in_scope(context, identity, Some(key), scope, |checker, cx, model, site| {
                checker.completion_probe = true;
                checker.completion_results =
                    Some(super::CompletionResults { chosen: chosen.clone(), pending: None });
                let accepted = action(checker, cx, model, site);
                let pending = checker.completion_results.take().and_then(|results| results.pending);
                (accepted, pending)
            })?;
        if let Some((address, value, possible)) = pending {
            for ty in possible.into_iter().rev() {
                let mut next = chosen.clone();
                next.insert(address, (value.clone(), ty));
                attempts.push(next);
            }
        } else if accepted {
            return Some(true);
        }
    }
    Some(false)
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
    context: &EditorContext<'_>,
    identity: &str,
    key: Option<&str>,
    scope: &EditorScope,
) -> Vec<EditorRead> {
    in_scope(context, identity, key, scope, |checker, cx, model, site| {
        let Some(tree) = model.tree(site.tree) else { return Vec::new() };
        let mut seen = BTreeSet::new();
        let mut names: Vec<_> = checker.locals.iter().rev().map(|local| local.name.clone()).collect();
        seen.extend(names.iter().cloned());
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

/// Candidates are resolved by the ordinary listener/custom-event rules;
/// enumerating written names does not establish their visibility.
pub(crate) fn editor_key_names(
    context: &EditorContext<'_>,
    identity: &str,
    listened: Option<&str>,
    things: bool,
) -> Vec<String> {
    in_scope(context, identity, None, &EditorScope::default(), |checker, _, model, site| {
        let Some(tree) = model.tree(site.tree) else { return Vec::new() };
        let member = crate::syntax::document::Member::new(hole());
        if things {
            let mut seen = BTreeSet::new();
            let mut names = Vec::new();
            for info in &tree.things {
                let name = &info.thing.name;
                checker.out.clear();
                if checker.listened(Some(site), name, &member).is_some()
                    && !checker.out.iter().any(crate::diag::Diagnostic::is_error)
                    && seen.insert(name.clone())
                {
                    names.push(name.to_string());
                }
            }
            return names;
        }
        let target = match listened {
            Some(name) => checker.listened(Some(site), name, &member),
            None => Some(site),
        };
        let Some(target) = target else { return Vec::new() };
        if checker.out.iter().any(crate::diag::Diagnostic::is_error) {
            return Vec::new();
        }
        let names: BTreeSet<_> = model
            .trees
            .iter()
            .flat_map(|tree| &tree.things)
            .flat_map(|info| &info.events)
            .map(|event| event.name.to_string())
            .collect();
        names
            .into_iter()
            .filter(|name| {
                checker.out.clear();
                checker.custom_event(target, name, true, super::At::Key(&member)).is_some()
                    && !checker.out.iter().any(crate::diag::Diagnostic::is_error)
            })
            .collect()
    })
    .unwrap_or_default()
}

/// Emit names resolve only on the site and its ancestors, unlike handler
/// names which may also resolve a unique descendant declaration.
pub(crate) fn editor_emissions(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
) -> Vec<(Rc<str>, Option<Type>)> {
    in_scope(context, identity, Some(key), scope, |checker, _, model, site| {
        let names: BTreeSet<_> = model
            .trees
            .iter()
            .flat_map(|tree| &tree.things)
            .flat_map(|info| &info.events)
            .map(|event| event.name.to_string())
            .collect();
        names
            .into_iter()
            .filter_map(|name| {
                checker.out.clear();
                let event = checker.custom_event(site, &name, false, super::At::Line)?;
                let ty = checker.event_payload(&event);
                (!checker.out.iter().any(crate::diag::Diagnostic::is_error)).then(|| (name.into(), ty))
            })
            .collect()
    })
    .unwrap_or_default()
}

pub(crate) fn editor_filter_type(argument: &crate::schema::SchemaArgument) -> Option<Type> {
    super::sig::plain_type(argument.ty)
}

pub(crate) fn editor_read_roots(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
) -> Vec<EditorRead> {
    let mut roots = editor_reads_for(context, identity, Some(key), scope);
    roots.extend(
        in_scope(context, identity, Some(key), scope, |checker, cx, model, site| {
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
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    value: &Value,
) -> Option<EditorRead> {
    in_scope(context, identity, Some(key), scope, |checker, cx, _, _| read(checker, cx, value.clone()))
        .flatten()
}

pub(crate) fn editor_read_members(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    value: &Value,
) -> Vec<EditorMember> {
    in_scope(context, identity, Some(key), scope, |checker, cx, _, _| read_members(checker, cx, value))
        .unwrap_or_default()
}

fn read_members(checker: &mut Checker<'_>, cx: &Cx, value: &Value) -> Vec<EditorMember> {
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
                {
                    let callable = callable(checker, cx, &value);
                    EditorMember { value, read, callable }
                }
            })
            .filter(|m| {
                m.read.is_some() || m.callable || {
                    let Some(Node::Member { name, .. }) = m.value.as_node() else { return false };
                    let child = if path.is_empty() { name.to_string() } else { format!("{path}.{name}") };
                    crate::schema::children(&child).next().is_some()
                }
            })
            .collect();
    }
    let Some(current) = read(checker, cx, value.clone()) else { return Vec::new() };
    let names: Vec<Rc<str>> =
        if let (Some(Node::Event), EventTy::Fields(fields)) = (value.as_node(), &cx.event) {
            fields.iter().map(|(name, _)| name.clone()).collect()
        } else {
            read_field_names(checker, &current.ty)
        };
    names
        .into_iter()
        .filter_map(|name| {
            let value = expr(Node::Member { target: value.clone(), name });
            {
                let callable = callable(checker, cx, &value);
                let read = read(checker, cx, value.clone());
                (callable || read.is_some()).then_some(EditorMember { value, read, callable })
            }
        })
        .collect()
}

fn read_field_names(checker: &Checker<'_>, ty: &Type) -> Vec<Rc<str>> {
    let mut seen = BTreeSet::new();
    let mut names = Vec::new();
    for member in checker.members(&ty.non_optional()) {
        let fields: Vec<Rc<str>> = match checker.expand(&member) {
            Type::Record(fields) => fields.iter().map(|field| field.name.clone()).collect(),
            Type::Source(_) => ["value", "status", "error", "more", "reloading", "paging"]
                .into_iter()
                .map(Rc::from)
                .collect(),
            Type::Handle(_) => {
                ["id", "status", "progress", "result", "last", "error"].into_iter().map(Rc::from).collect()
            }
            Type::File => ["name", "type", "size", "image"].into_iter().map(Rc::from).collect(),
            _ => Vec::new(),
        };
        for name in fields {
            if seen.insert(name.clone()) {
                names.push(name);
            }
        }
    }
    names
}

/// Reject only receiver results whose inferred type has no member paths.
/// Unknown generic results stay possible; complete values still use reads.
pub(crate) fn editor_receiver_result_has_members(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    result: &Type,
    expected: (&Type, bool, bool),
    build: impl FnOnce(Value) -> Value,
) -> bool {
    let mut build = Some(build);
    let mut value = None;
    in_completion_scope(context, identity, key, scope, |checker, cx, _, _| {
        let witness = result_witness(checker, cx, scope, result, true, None);
        if let Some(build) = build.take() {
            value = Some(build(witness));
        }
        let Some(value) = &value else { return false };
        if expected.2 && !super::is_bind_target(value) {
            return false;
        }
        checker.completion_probe = true;
        checker.constant_result_probe = true;
        let ty = checker.expr(value, None, cx);
        if checker.out.iter().any(|d| d.is_error() && d.code != "D6203") {
            return false;
        }
        if checker.members(&ty.non_optional()).iter().any(|member| checker.expand(member) == Type::Any) {
            return true;
        }
        let typed = result_witness(checker, cx, scope, &ty, true, None);
        let mut pending = vec![typed];
        let mut seen = Vec::new();
        while let Some(value) = pending.pop() {
            let mut members = read_members(checker, cx, &value);
            if read(checker, cx, value.clone()).is_some_and(|read| {
                matches!(checker.expand(&read.ty.non_optional()), Type::Map(_) | Type::Any)
            }) {
                let value = expr(Node::Member { target: value, name: "field-1".into() });
                if let Some(read) = read(checker, cx, value.clone()) {
                    members.push(EditorMember { value, read: Some(read), callable: false });
                }
            }
            for member in members {
                if member.callable && !expected.2 {
                    return true;
                }
                if let Some(read) = member.read {
                    if if expected.2 {
                        let declared = checker.lvalue_type(&read.value, cx);
                        crate::types::assignable(&declared, expected.0, checker.types)
                    } else if expected.1 {
                        read.test
                    } else {
                        crate::types::assignable(&read.ty, expected.0, checker.types)
                    } {
                        return true;
                    }
                    if seen.contains(&read.ty) {
                        continue;
                    }
                    seen.push(read.ty);
                }
                pending.push(member.value);
            }
        }
        false
    })
    .unwrap_or(true)
}

/// Whether a call with all the arguments written so far checks without an
/// error in its real line scope. The expected type of the call is not part of
/// the question: an error here belongs to the call or its arguments, and
/// writing more arguments cannot remove it.
pub(crate) fn editor_call_valid(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    call: &Value,
) -> bool {
    in_scope(context, identity, Some(key), scope, |checker, cx, _, _| {
        checker.out.clear();
        checker.expr(call, None, cx);
        !checker.out.iter().any(crate::diag::Diagnostic::is_error)
    })
    .unwrap_or(true)
}

/// Checks a candidate expression in its real line scope. An unfinished
/// operand may be a hole; every diagnostic other than D6203 still rules
/// out that candidate before the editor tries a whole-package completion.
pub(crate) fn editor_expression_valid(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    value: &Value,
    expected: (&Type, bool, bool),
) -> bool {
    in_completion_scope(context, identity, key, scope, |checker, cx, _, _| {
        if expected.1 {
            checker.test(value, cx);
        } else {
            checker.expr(value, Some(expected.0), cx);
        }
        (!expected.2 || super::members::is_constant(value, true, checker.types, &checker.statics))
            && !checker.out.iter().any(|d| d.is_error() && d.code != "D6203")
    })
    .unwrap_or(false)
}

pub(crate) fn editor_write_value_valid(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    value: &Value,
    expected: &Type,
) -> bool {
    in_completion_scope(context, identity, key, scope, |checker, cx, _, _| {
        checker.write_value(value, expected, &mut cx.clone());
        !checker.out.iter().any(|d| d.is_error() && d.code != "D6203")
    })
    .unwrap_or(false)
}

pub(crate) fn editor_action_valid(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    value: &Value,
) -> bool {
    in_completion_scope(context, identity, key, scope, |checker, cx, _, site| {
        let Some(slot) = checker.value_slot(key, Some(site)) else { return false };
        checker.action_value(value, slot, cx);
        !checker.out.iter().any(|d| d.is_error() && d.code != "D6203")
    })
    .unwrap_or(false)
}

/// Contract metadata and scope come from the ordinary invoke checker.
/// Required argument holes belong only to this private completion probe.
pub(crate) fn editor_invocations(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
) -> Vec<EditorInvocation> {
    in_scope(context, identity, Some(key), scope, |checker, cx, model, site| {
        let Some(contract) = model.contract else { return Vec::new() };
        let Some(slot) = checker.value_slot(key, Some(site)) else { return Vec::new() };
        contract
            .actions
            .iter()
            .filter_map(|member| {
                checker.out.clear();
                let called = checker.called(&member.name, false)?;
                let probe = expr(Node::Invoke {
                    target: NameOrHole::Name(member.name.as_str().into()),
                    arguments: called
                        .params
                        .iter()
                        .filter(|(_, ty)| !checker.expand(ty).is_optional())
                        .map(|(name, _)| (name.clone(), hole()))
                        .collect(),
                });
                checker.action(&probe, slot, &mut cx.clone(), false);
                (!checker.out.iter().any(|d| d.is_error() && d.code != "D6203"))
                    .then(|| (Rc::from(member.name.as_str()), called.params))
            })
            .collect()
    })
    .unwrap_or_default()
}

pub(crate) fn editor_reload_sources(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
) -> Vec<Value> {
    let reads = editor_reads_for(context, identity, Some(key), scope);
    in_scope(context, identity, Some(key), scope, |checker, cx, _, _| {
        reads
            .into_iter()
            .filter_map(|read| {
                let Some(Node::Var { name }) = read.value.as_node() else { return None };
                matches!(
                    checker.lookup(name, cx),
                    Some(super::names::Binding::Decl { kind: super::model::DeclKind::Source, .. })
                )
                .then_some(read.value)
            })
            .collect()
    })
    .unwrap_or_default()
}

pub(crate) fn editor_write_targets(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
) -> Vec<EditorRead> {
    let reads = editor_reads_for(context, identity, Some(key), scope);
    in_scope(context, identity, Some(key), scope, |checker, cx, _, _| {
        reads
            .into_iter()
            .filter_map(|read| {
                checker.out.clear();
                let ty = checker.lvalue(&read.value, cx);
                (!checker.out.iter().any(crate::diag::Diagnostic::is_error))
                    .then_some(EditorRead { ty, ..read })
            })
            .collect()
    })
    .unwrap_or_default()
}

pub(crate) fn editor_lvalue_type(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    value: &Value,
) -> Option<Type> {
    in_scope(context, identity, Some(key), scope, |checker, cx, _, _| {
        let ty = checker.bind_target_type(value, cx)?;
        (!checker.out.iter().any(crate::diag::Diagnostic::is_error)).then_some(ty)
    })
    .flatten()
}

pub(crate) fn editor_open_read_member(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    value: &Value,
) -> bool {
    in_scope(context, identity, Some(key), scope, |checker, cx, _, _| {
        let Some(read) = read(checker, cx, value.clone()) else { return false };
        matches!(checker.expand(&read.ty.non_optional()), Type::Any | Type::Map(_))
    })
    .unwrap_or(false)
}

pub(crate) fn editor_match_patterns_valid(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    subject: &MatchSubject,
    patterns: &[Value],
) -> bool {
    in_scope(context, identity, Some(key), scope, |checker, cx, _, _| {
        let mut arms: Vec<_> =
            patterns.iter().map(|pattern| MatchArm { pattern: pattern.clone(), value: hole() }).collect();
        arms.push(MatchArm { pattern: expr(Node::Wild), value: hole() });
        let at = expr(Node::Match { subject: subject.clone(), arms: arms.clone() });
        checker.match_arms(&at, subject, &arms, cx, false);
        !checker.out.iter().any(|d| d.is_error() && d.code != "D6203")
    })
    .unwrap_or(false)
}

fn callable(checker: &mut Checker<'_>, cx: &Cx, value: &Value) -> bool {
    checker.out.clear();
    let result = matches!(checker.read(value, cx), super::expr::Read::Call { .. });
    result && !checker.out.iter().any(crate::diag::Diagnostic::is_error)
}

pub(crate) fn editor_lambda_names(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    indexed: bool,
) -> Vec<Rc<str>> {
    in_scope(context, identity, Some(key), scope, |checker, cx, _, _| {
        for n in 1.. {
            let names: Vec<Rc<str>> = if indexed {
                vec![format!("x{n}").into(), format!("i{n}").into()]
            } else {
                vec![format!("x{n}").into()]
            };
            if names.iter().all(|name| !checker.visible(name, cx)) {
                return names;
            }
        }
        unreachable!()
    })
    .unwrap_or_default()
}

pub(crate) fn editor_call_parameters(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    call: &Value,
) -> super::calls::CallParameters {
    in_scope(context, identity, Some(key), scope, |checker, cx, _, _| {
        let (overloads, args, tree) = match call.as_node() {
            Some(Node::Call { function, args }) => {
                let Some(entry) = crate::schema::function(function) else { return Default::default() };
                let Some(mut overloads) = entry.ty.and_then(super::sig::signatures) else {
                    return Default::default();
                };
                for facet in entry.options.split(';') {
                    let Some((name, format)) = facet.trim().split_once(": text format ") else { continue };
                    let Some(format) = crate::value::TextFormat::parse(format) else { continue };
                    for overload in &mut overloads {
                        for param in &mut overload.params {
                            if param.name.as_ref() == name && !param.input_formats.contains(&format) {
                                param.input_formats.push(format);
                            }
                        }
                    }
                }
                (overloads, args, entry.path.starts_with("logic.functions.data.tree-"))
            }
            Some(Node::Apply { target, args }) => {
                let super::expr::Read::Call { overloads, .. } = checker.read(target, cx) else {
                    return Default::default();
                };
                if checker.out.iter().any(crate::diag::Diagnostic::is_error) {
                    return Default::default();
                }
                (overloads, args, false)
            }
            _ => return Default::default(),
        };
        let mut parameters = checker.call_parameters(&overloads, args, tree, cx);
        if let Some(Node::Call { function, .. }) = call.as_node() {
            parameters.result_domain = crate::eval::data_result_kinds(function).to_vec();
            parameters.text_domain = crate::eval::function_text_domain(function);
            parameters.unfoldable = crate::eval::unimplemented_function(function)
                || parameters.finish
                    && args.len() >= parameters.extent
                    && crate::eval::unimplemented_call(function, args).is_some();
            parameters.constant_arguments &= !crate::eval::owner_dependent_function(function)
                && super::members::potential_constant_form(call, &checker.result_foldable_names);
        }
        parameters
    })
    .unwrap_or_default()
}

/// A call's known result type can rule out an impossible surrounding
/// expression before enumerating its arguments. The typed local is only
/// a checker witness; it never becomes a source value or draft step.
pub(crate) fn editor_result_fits(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    result: &Type,
    build: impl FnOnce(Value) -> Value,
) -> bool {
    editor_result_fits_with_fold(context, identity, key, scope, result, true, None, build)
}

/// A known unsupported function cannot supply a value to an enclosing fold.
/// Its declared result type remains usable without such a fold.
#[allow(clippy::too_many_arguments)]
pub(crate) fn editor_result_fits_with_fold(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    result: &Type,
    may_fold: bool,
    text_domain: Option<crate::value::TextDomain>,
    build: impl FnOnce(Value) -> Value,
) -> bool {
    result_probe(context, identity, key, scope, result, false, may_fold, text_domain, build)
}

/// An unknown tree result is an object, without a known record shape.
/// Only kind conflicts can disprove this conservative result domain.
pub(crate) fn editor_object_result_fits(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    build: impl FnOnce(Value) -> Value,
) -> bool {
    result_probe(
        context,
        identity,
        key,
        scope,
        &Type::optional(Type::map(Type::Any)),
        true,
        true,
        None,
        build,
    )
}

#[allow(clippy::too_many_arguments)]
fn result_probe(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    result: &Type,
    kind_only: bool,
    may_fold: bool,
    text_domain: Option<crate::value::TextDomain>,
    build: impl FnOnce(Value) -> Value,
) -> bool {
    // The complete property introduces its own nested scopes. Only the
    // declaration's private document and initializer position come from
    // the active hole; its lambda locals and branch facts would be doubled.
    let property_scope = EditorScope {
        document: scope.document.clone(),
        declaration: scope.declaration.clone(),
        key_argument: scope.key_argument,
        ..EditorScope::default()
    };
    let mut build = Some(build);
    let mut value = None;
    in_completion_scope(context, identity, key, &property_scope, |checker, cx, model, site| {
        let witness = result_witness(checker, cx, scope, result, may_fold, text_domain);
        if let Some(build) = build.take() {
            value = Some(build(witness));
        }
        let Some(value) = &value else { return false };
        checker.completion_probe = true;
        checker.constant_result_probe = true;
        checker.result_kind_probe = kind_only;
        match scope.key_argument {
            Some(true) => {
                checker.test(value, cx);
            }
            Some(false) => {
                checker.expr(value, None, cx);
            }
            None if key.contains('.') => {
                checker.property(key, &crate::syntax::document::Member::new(value.clone()), Some(site));
            }
            None => {
                let template = model
                    .thing(site.tree, site.thing)
                    .and_then(|info| info.instance.as_ref())
                    .and_then(|name| model.template(name));
                let Some((tree, template)) = template else { return false };
                let root = Site { tree, thing: template.root() };
                let parameter = model.thing(root.tree, root.thing).and_then(|info| {
                    info.decls.iter().enumerate().find(|(_, decl)| {
                        decl.kind == super::model::DeclKind::Parameter && decl.name.as_ref() == key
                    })
                });
                let Some((index, parameter)) = parameter else { return false };
                let bind =
                    matches!(parameter.entry.ty.as_ref().and_then(Value::as_node), Some(Node::TBind { .. }));
                if checker.whole_none(value, "argument") {
                    return false;
                }
                let ty = checker.decl_type(root, index);
                checker.argument_value(key, value, &ty, bind, parameter.entry.value.is_some(), cx);
            }
        }
        // Each unfinished call defers only its own compatible form error.
        // Independent errors in the enclosing property remain blocking.
        if kind_only {
            !checker.result_kind_conflict
        } else {
            !checker.out.iter().any(|d| d.is_error() && d.code != "D6203")
        }
    })
    .unwrap_or(true)
}

fn result_witness(
    checker: &mut Checker<'_>,
    cx: &Cx,
    scope: &EditorScope,
    result: &Type,
    may_fold: bool,
    text_domain: Option<crate::value::TextDomain>,
) -> Value {
    let mut names_cx = cx.clone();
    names_cx.limits = Default::default();
    let mut n = 1;
    let name: Rc<str> = loop {
        let name = format!("result-check{n}");
        if !checker.visible(&name, &names_cx)
            && !scope.steps.iter().any(|step| match step {
                EditorScopeStep::Locals(locals) => locals.iter().any(|(local, _)| local.as_ref() == name),
                _ => false,
            })
        {
            break name.into();
        }
        n += 1;
    };
    // The type is known. Constant-value availability has separate private
    // metadata; it must not make a generic parent forget the known type.
    checker.push_local(name.clone(), result.clone(), LocalKind::Lambda, false);
    if let Some(domain) = text_domain {
        checker.result_text_domains.push((name.clone(), domain));
    }
    if may_fold {
        checker.result_foldable_names.push(name.clone());
    } else {
        checker.result_unfoldable_names.push(name.clone());
    }
    expr(Node::Var { name })
}

/// The same typed witness can test an enclosing expression's own context,
/// before a still-open outer branch broadens the whole property's type.
#[allow(clippy::too_many_arguments)]
pub(crate) fn editor_expression_result_fits(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    result: &Type,
    expected: (&Type, bool),
    may_fold: bool,
    text_domain: Option<crate::value::TextDomain>,
    build: impl FnOnce(Value) -> Value,
) -> bool {
    let mut build = Some(build);
    let mut value = None;
    in_completion_scope(context, identity, key, scope, |checker, cx, _, _| {
        let witness = result_witness(checker, cx, scope, result, may_fold, text_domain);
        if let Some(build) = build.take() {
            value = Some(build(witness));
        }
        let Some(value) = &value else { return false };
        checker.completion_probe = true;
        checker.constant_result_probe = true;
        if expected.1 {
            checker.test(value, cx);
        } else {
            checker.expr(value, Some(expected.0), cx);
        }
        !checker.out.iter().any(|d| d.is_error() && d.code != "D6203")
    })
    .unwrap_or(true)
}

/// Atomic handle choices use exactly the request signatures the checker reads.
pub(crate) fn editor_request_results() -> Vec<Type> {
    crate::schema::entries()
        .iter()
        .filter(|entry| entry.class == crate::schema::Class::Request)
        .filter_map(|entry| {
            entry
                .ty
                .and_then(super::sig::signatures)
                .and_then(|mut overloads| overloads.pop())
                .map(|overload| overload.result)
        })
        .collect()
}

pub(crate) fn editor_index_types(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    target: &Value,
) -> Option<(Type, Type)> {
    in_scope(context, identity, Some(key), scope, |checker, cx, _, _| {
        let target = read(checker, cx, target.clone())?;
        checker.index_types(&target.ty)
    })
    .flatten()
}

pub(crate) fn editor_interpolation_type() -> Type {
    Type::optional(Type::Union(super::expr::INTERPOLATION_TYPES.into()))
}

pub(crate) fn editor_repeat_key_type() -> Type {
    Type::Union(super::members::REPEAT_KEY_TYPES.into())
}

pub(crate) struct EditorRepeatSource {
    pub default_key: bool,
}

pub(crate) fn editor_repeat_source(
    context: &EditorContext<'_>,
    identity: &str,
    key: &str,
    scope: &EditorScope,
    source: &Value,
) -> Option<EditorRepeatSource> {
    in_scope(context, identity, Some(key), scope, |checker, cx, _, _| {
        let source = read(checker, cx, source.clone())?;
        let is_map = match source.ty.non_optional_in(checker.types) {
            Some(Type::List(_) | Type::Any) | None => false,
            Some(Type::Map(_)) => true,
            _ => return None,
        };
        let (element, _) = checker.element_types(&source.ty);
        Some(EditorRepeatSource { default_key: checker.default_key(&element, is_map).is_some() })
    })
    .flatten()
}
