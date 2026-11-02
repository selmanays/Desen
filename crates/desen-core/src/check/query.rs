//! A focused editor read of the actual checker's context. The normal
//! runtime walk records no scopes; one query keeps only its target.

use std::collections::BTreeSet;
use std::rc::Rc;

pub(crate) use super::calls::{CallbackPrototype, ConstructionArgument, ConstructionPlan};
use super::expr::Read;
use super::sig::{Overload, PayloadField};
use super::{Checker, Context, Cx, EventTy, Local, LocalKind, Model, Site, Slot};
use crate::syntax::document::Package;
use crate::syntax::node::{Node, expr};
use crate::types::Type;
use crate::value::Value;

#[derive(Clone, PartialEq)]
struct Bound {
    name: Rc<str>,
    ty: Type,
    kind: LocalKind,
    unresolved: bool,
}

#[derive(Clone)]
struct Capture {
    expected: Option<Type>,
    cx: Cx,
    locals: Vec<Bound>,
    slot: Option<Slot>,
}

pub(crate) enum Probe {
    Scope { address: usize, identity: String, site: Site, capture: Box<Captured> },
    Holes(Vec<(usize, Captured)>),
}

#[derive(Default)]
pub(crate) struct Captured {
    found: Option<Capture>,
    ambiguous: bool,
}

impl Captured {
    fn observe(&mut self, next: Capture) {
        if let Some(prior) = &mut self.found {
            if prior.cx != next.cx || prior.locals != next.locals || prior.slot != next.slot {
                self.ambiguous = true;
            } else if prior.expected.is_none() {
                prior.expected = next.expected;
            } else if next.expected.is_some() && prior.expected != next.expected {
                self.ambiguous = true;
            }
        } else {
            self.found = Some(next);
        }
    }
}

pub(crate) struct Binding {
    pub value: Value,
    pub ty: Type,
    pub writable: Option<Type>,
}

pub(crate) struct Scope {
    pub expected: Option<Type>,
    pub bindings: Vec<Binding>,
    pub current: Option<Binding>,
    pub operations: Vec<ReferenceOperation>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum ReferenceOperation {
    ThingId,
    Index { expected: Type },
    Select { field: Rc<str>, compared: Type, tree: bool },
    Call { target: CallTarget, signature: String, arity: usize, prefilled: Option<Vec<Value>> },
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum CallTarget {
    Function(Rc<str>),
    Thing(Rc<str>),
    Readout(Value),
}

impl CallTarget {
    pub fn expression(&self, args: Vec<Value>) -> Value {
        expr(match self {
            Self::Function(function) => Node::Call { function: function.clone(), args },
            Self::Thing(name) => Node::Thing { name: name.clone(), keys: args },
            Self::Readout(target) => Node::Apply { target: target.clone(), args },
        })
    }

    pub fn split(value: &Value) -> Option<(Self, &[Value])> {
        match value.as_node()? {
            Node::Call { function, args } => Some((Self::Function(function.clone()), args)),
            Node::Thing { name, keys } => Some((Self::Thing(name.clone()), keys)),
            Node::Apply { target, args } => Some((Self::Readout(target.clone()), args)),
            _ => None,
        }
    }

    pub fn argument_offset(&self) -> usize {
        usize::from(matches!(self, Self::Readout(_)))
    }
}

/// Declaration prototype helpers delegate to the same native literal/range rules.
pub(crate) fn scalar_initializer(value: &Value) -> bool {
    super::names::scalar_literal_type(value).is_some()
}

pub(crate) fn parameter_literal_seeds(text: &str, seeds: &[Value]) -> Vec<Value> {
    let Some(range) = super::variables::parameter_range(text) else { return Vec::new() };
    let mut out = seeds.to_vec();
    for seed in seeds {
        for (bound, _) in range.min.into_iter().chain(range.max) {
            for number in [bound, bound.ceil(), bound.floor()] {
                if !number.is_finite() {
                    continue;
                }
                let value = match seed {
                    Value::Number(_) => Value::number(number),
                    Value::Length { .. } => Value::length(number, 0.0),
                    Value::Duration(_) => Some(Value::Duration(number)),
                    Value::Angle(_) => Some(Value::Angle(number)),
                    _ => None,
                };
                if let Some(value) = value
                    && !out.contains(&value)
                {
                    out.push(value);
                }
            }
        }
    }
    out.retain(|value| super::formats::range_error(&range, text, value).is_none());
    out
}

/// Written type atoms come from the native checker/environment catalog. The
/// complete destination command decides placement, recursion and union fit.
pub(crate) fn written_type_atoms(document: &Package, types: &super::PackageTypes) -> Vec<Value> {
    let mut out = Vec::new();
    for name in super::types::BUILTIN_SIMPLE {
        let value = expr(Node::TBuiltin { name: name.into(), args: Vec::new() });
        if !out.contains(&value) {
            out.push(value);
        }
    }
    for name in types.local_names() {
        out.push(expr(Node::TNamed { package: None, name: name.into() }));
    }
    for name in types.engine().names() {
        out.push(expr(Node::TNamed { package: Some("desen".into()), name: name.into() }));
    }
    for collection in document.variables.keys() {
        out.push(expr(Node::TToken { collection: collection.as_str().into() }));
    }
    out
}

/// Names already in a written symbol group, through the same native type
/// lowering/member query used by expression checks. Used only for fresh names.
pub(crate) fn written_symbol_names(value: &Value, types: &super::PackageTypes) -> Vec<Rc<str>> {
    let text = super::locate::TextMap::empty();
    let mut checker = Checker::new(None, types, &text);
    let ty = checker.written_type(value, super::types::Place::Derived);
    checker.symbol_members(&ty).unwrap_or_default()
}

impl Checker<'_> {
    pub(super) fn observe_scope(
        &mut self,
        value: &Value,
        expected: Option<&Type>,
        cx: &Cx,
        slot: Option<Slot>,
    ) {
        if self.quiet != 0 {
            return;
        }
        let Some(probe) = &mut self.probe else { return };
        let address = value as *const Value as usize;
        let capture = match &mut **probe {
            Probe::Scope { address: target, identity: owner, site, capture } => {
                let identity = self.identity.as_deref().unwrap_or("");
                if *target != address
                    || cx.site != Some(*site)
                    || !(identity == owner
                        || identity.strip_prefix(&**owner).is_some_and(|s| s.starts_with(':')))
                {
                    return;
                }
                &mut **capture
            }
            Probe::Holes(targets) => {
                let Some((_, capture)) = targets.iter_mut().find(|(target, _)| *target == address) else {
                    return;
                };
                capture
            }
        };
        let next = Capture {
            expected: expected.cloned(),
            cx: cx.clone(),
            locals: self
                .locals
                .iter()
                .map(|l| Bound {
                    name: l.name.clone(),
                    ty: l.ty.clone(),
                    kind: l.kind,
                    unresolved: l.unresolved,
                })
                .collect(),
            slot,
        };
        capture.observe(next);
    }
}

fn children(value: &Value) -> Vec<&Value> {
    match value {
        Value::List(items) => items.iter().collect(),
        Value::Record(record) => record.iter().map(|(_, value)| value).collect(),
        Value::Expr(node) => {
            let mut out = Vec::new();
            crate::syntax::normal::for_each_child(node, &mut |child| out.push(child));
            out
        }
        _ => Vec::new(),
    }
}

fn occurrences(value: &Value, address: usize) -> usize {
    usize::from(value as *const Value as usize == address)
        + children(value).into_iter().map(|v| occurrences(v, address)).sum::<usize>()
}

/// `path` indexes the language's existing child traversal, not a printed
/// source offset. Target addresses are resolved and consumed in this
/// same model. A shared child appearing twice in the line is ambiguous.
fn with_scope<R>(
    package: &Package,
    context: &Context,
    owner: &str,
    key: &str,
    path: &[usize],
    query: impl FnOnce(&mut Checker<'_>, Capture) -> R,
) -> Option<R> {
    let docs = super::unprinted_file_docs(package.clone());
    let model = Model::new(&docs).with_context(context);
    let site = model.trees.iter().enumerate().find_map(|(tree, doc)| {
        doc.things
            .iter()
            .position(|info| info.identity == owner)
            .map(|thing| Site { tree, thing: thing as u32 })
    })?;
    let info = model.thing(site.tree, site.thing)?;
    let member = info.thing.property(key).or_else(|| info.thing.arguments.get(key))?;
    let mut value = &member.value;
    for index in path {
        value = *children(value).get(*index)?;
    }
    let address = value as *const Value as usize;
    if occurrences(&member.value, address) != 1 {
        return None;
    }
    let types = super::package_types(package);
    let text = super::locate::TextMap::empty();
    let mut checker = Checker::new(Some(&model), &types, &text);
    checker.probe = Some(Box::new(Probe::Scope {
        address,
        identity: super::locate::member_identity(owner, key),
        site,
        capture: Box::default(),
    }));
    checker.tree(site.tree);
    // Lazy binding reads below cannot overwrite the requested capture.
    let Probe::Scope { capture, .. } = *checker.probe.take()? else { return None };
    if capture.ambiguous {
        return None;
    }
    let captured = capture.found?;
    checker.locals = captured
        .locals
        .iter()
        .map(|l| Local {
            name: l.name.clone(),
            ty: l.ty.clone(),
            kind: l.kind,
            read: false,
            at: None,
            unresolved: l.unresolved,
        })
        .collect();
    Some(query(&mut checker, captured))
}

pub(crate) fn scope(
    package: &Package,
    context: &Context,
    owner: &str,
    key: &str,
    path: &[usize],
    prefix: Option<&Value>,
) -> Option<Scope> {
    with_scope(package, context, owner, key, path, |checker, captured| {
        if matches!(super::classify(key), Ok(super::KeyForm::Plain(entry))
            if (entry.is_static || entry.path == "structure.slot")
                && (entry.path != "structure.example" || path.is_empty()))
        {
            return Scope {
                expected: captured.expected,
                bindings: Vec::new(),
                current: None,
                operations: Vec::new(),
            };
        }
        let mut current = None;
        let mut operations = Vec::new();
        let bindings = if let Some(prefix) = prefix {
            let mut bindings = Vec::new();
            let mut visited = BTreeSet::new();
            if let Some(ty) = add_binding(checker, &captured.cx, prefix.clone(), &mut visited, &mut bindings)
            {
                current = bindings.pop();
                operations = reference_operations(checker, &ty);
                extend_members(checker, &captured.cx, prefix, &ty, &mut visited, &mut bindings, true);
                readout_operations(checker, &captured.cx, prefix, &ty, &mut operations);
                append_call_operation(checker, &captured.cx, prefix, &mut operations);
            }
            bindings
        } else {
            operations.push(ReferenceOperation::ThingId);
            for entry in
                crate::schema::entries().iter().filter(|entry| entry.class == crate::schema::Class::Function)
            {
                if let Some(forms) = entry.ty.and_then(super::sig::signatures) {
                    call_operations(CallTarget::Function(Rc::from(entry.name())), &forms, &mut operations);
                }
            }
            named_thing_operations(checker, &captured.cx, &mut operations);
            visible_bindings(checker, &captured.cx)
        };
        Scope { expected: captured.expected, bindings, current, operations }
    })
}

pub(crate) fn construction<R>(
    package: &Package,
    context: &Context,
    owner: &str,
    key: &str,
    path: &[usize],
    call: (&CallTarget, &[ConstructionArgument]),
    mut accept: impl FnMut(ConstructionPlan) -> Option<R>,
) -> Option<R> {
    let (target, arguments) = call;
    with_scope(package, context, owner, key, path, |checker, captured| {
        let call = describe_call(checker, &captured.cx, target)?;
        if let Some(plan) =
            checker.construction(&call.forms, arguments, call.tree, call.witness.as_ref(), &captured.cx, None)
            && let Some(result) = accept(plan)
        {
            return Some(result);
        }
        // A plan may exist yet have no whole tuple the caller can use.
        // Discover native root witnesses only after that real rejection.
        let bindings = visible_bindings(checker, &captured.cx);
        for binding in &bindings {
            if let Some(plan) = checker.construction(
                &call.forms,
                arguments,
                call.tree,
                call.witness.as_ref(),
                &captured.cx,
                Some((binding, &bindings)),
            ) && let Some(result) = accept(plan)
            {
                return Some(result);
            }
        }
        // The native tree constraint has a record/list inhabitant even when
        // no such binding is visible. This stays a private completion witness;
        // the author still answers every field of the finished literal.
        if call.tree {
            let node = Value::record(crate::value::Record::from_iter([(
                Rc::from("children"),
                Value::list(Vec::new()),
            )]));
            let value = Value::record(crate::value::Record::from_iter([(
                Rc::from("children"),
                Value::list(vec![node]),
            )]));
            let before = checker.out.len();
            let (ty, unresolved) = checker.operand(&value, &captured.cx);
            let valid = !unresolved
                && !checker.out[before..].iter().any(|diagnostic| diagnostic.is_error())
                && checker.tree_node(&ty).is_some();
            checker.out.truncate(before);
            if valid {
                let binding = Binding { value, ty, writable: None };
                if let Some(plan) = checker.construction(
                    &call.forms,
                    arguments,
                    call.tree,
                    call.witness.as_ref(),
                    &captured.cx,
                    Some((&binding, &bindings)),
                ) && let Some(result) = accept(plan)
                {
                    return Some(result);
                }
            }
        }
        None
    })
    .flatten()
}

struct CallDescription {
    forms: Vec<Overload>,
    tree: bool,
    witness: Option<crate::eval::ConstructionWitness>,
}

fn describe_call(checker: &mut Checker<'_>, cx: &Cx, target: &CallTarget) -> Option<CallDescription> {
    match target {
        CallTarget::Function(name) => {
            let entry = crate::schema::function(name)?;
            Some(CallDescription {
                forms: entry.ty.and_then(super::sig::signatures)?,
                tree: entry.path.starts_with("logic.functions.data.tree-"),
                witness: crate::eval::construction_witness(name),
            })
        }
        CallTarget::Thing(name) => {
            let value = expr(Node::Thing { name: name.clone(), keys: Vec::new() });
            checker.named_thing_signature(&value, name, cx).map(|form| CallDescription {
                forms: vec![form],
                tree: false,
                witness: None,
            })
        }
        CallTarget::Readout(value) => match checker.read(value, cx) {
            Read::Call { overloads, .. } => {
                Some(CallDescription { forms: overloads, tree: false, witness: None })
            }
            _ => None,
        },
    }
}

fn append_call_operation(
    checker: &mut Checker<'_>,
    cx: &Cx,
    prefix: &Value,
    out: &mut Vec<ReferenceOperation>,
) {
    let Some((target, arguments)) = CallTarget::split(prefix) else {
        return;
    };
    let Some(call) = describe_call(checker, cx, &target) else {
        return;
    };
    let Some(arity) = arguments.len().checked_add(1) else {
        return;
    };
    let forms: Vec<_> = call.forms.iter().filter(|form| form.accepts_count(arity)).collect();
    if forms.is_empty() {
        return;
    }
    let signature = forms.iter().map(|form| form.text()).collect::<Vec<_>>().join("; ");
    out.push(ReferenceOperation::Call { target, signature, arity, prefilled: Some(arguments.to_vec()) });
}

pub(super) struct PartialArgument {
    pub ty: Type,
    pub holes: Vec<(Type, Option<Value>)>,
    witness_types: Vec<Option<Type>>,
}

impl<'a> Checker<'a> {
    pub(super) fn construction_checker(&self) -> Self {
        let mut next = Self::new(self.model, self.types, self.text);
        next.file = self.file.clone();
        next.identity = self.identity.clone();
        next.line = self.line;
        next.locals = self
            .locals
            .iter()
            .map(|local| Local {
                name: local.name.clone(),
                ty: local.ty.clone(),
                kind: local.kind,
                read: false,
                at: None,
                unresolved: local.unresolved,
            })
            .collect();
        next.token_modes = self.token_modes.clone();
        next
    }

    pub(super) fn partial_argument(
        &mut self,
        value: &Value,
        expected: &Type,
        paths: &[Vec<usize>],
        seeds: &[Vec<Value>],
        hints: &[Option<Type>],
        cx: &Cx,
    ) -> Option<PartialArgument> {
        self.partial_walk(value, paths, seeds, hints, |checker| checker.expr(value, Some(expected), cx))
    }

    /// Synthesizes an authored skeleton with private native hole types, then
    /// lets the ordinary argument matcher bind its resulting composite type.
    pub(super) fn prototype_argument(
        &mut self,
        value: &Value,
        expected: &Type,
        paths: &[Vec<usize>],
        seeds: &[Vec<Value>],
        hints: &[Option<Type>],
        cx: &Cx,
    ) -> Option<PartialArgument> {
        let discovery = self.partial_argument(value, expected, paths, seeds, hints, cx)?;
        let private_hints = hints
            .iter()
            .zip(&discovery.holes)
            .zip(&discovery.witness_types)
            .map(|((hint, (expected, _)), actual)| {
                hint.clone()
                    .or_else(|| if *expected == Type::Any { actual.clone() } else { Some(expected.clone()) })
            })
            .collect::<Vec<_>>();
        self.partial_walk(value, paths, seeds, &private_hints, |checker| checker.expr(value, None, cx))
    }

    pub(super) fn partial_walk(
        &mut self,
        value: &Value,
        paths: &[Vec<usize>],
        seeds: &[Vec<Value>],
        hints: &[Option<Type>],
        walk: impl FnOnce(&mut Self) -> Type,
    ) -> Option<PartialArgument> {
        let mut targets = Vec::new();
        for path in paths {
            let mut hole = value;
            for index in path {
                hole = *children(hole).get(*index)?;
            }
            if !matches!(hole.as_node(), Some(Node::Hole)) {
                return None;
            }
            let address = hole as *const Value as usize;
            if occurrences(value, address) != 1 || targets.iter().any(|(at, _)| *at == address) {
                return None;
            }
            targets.push((address, Captured::default()));
        }
        if hints.len() != targets.len() {
            return None;
        }
        self.construction_holes =
            Some(targets.iter().zip(hints).map(|((at, _), hint)| (*at, hint.clone())).collect());
        self.probe = Some(Box::new(Probe::Holes(targets)));
        let before = self.out.len();
        let ty = walk(self);
        self.construction_holes = None;
        let Probe::Holes(targets) = *self.probe.take()? else { return None };
        if self.out[before..].iter().any(|d| d.is_error()) {
            return None;
        }
        if targets.len() != seeds.len() {
            return None;
        }
        let original_locals = std::mem::take(&mut self.locals);
        let types = targets
            .into_iter()
            .zip(seeds)
            .map(|((_, capture), seeds)| {
                if capture.ambiguous {
                    return None;
                }
                let found = capture.found?;
                let expected = found.expected.unwrap_or(Type::Any);
                self.locals = found
                    .locals
                    .into_iter()
                    .map(|local| Local {
                        name: local.name,
                        ty: local.ty,
                        kind: local.kind,
                        read: false,
                        at: None,
                        unresolved: local.unresolved,
                    })
                    .collect();
                let selected = seeds.iter().find_map(|seed| {
                    let before = self.out.len();
                    let unresolved = self.unresolved;
                    let (actual, unknown) = self.operand(seed, &found.cx);
                    // Contextual literal conversion and numeric assignability
                    // do not preserve a generic variable’s exact domain.
                    let fits = !unknown
                        && !self.out[before..].iter().any(|d| d.is_error())
                        && (expected == Type::Any
                            || crate::types::equivalent(&actual, &expected, self.types))
                        && self.fits(seed, &expected, &found.cx);
                    self.out.truncate(before);
                    self.unresolved = unresolved;
                    fits.then(|| (seed.clone(), actual))
                });
                let (seed, witness_type) = match selected {
                    Some((seed, ty)) => (Some(seed), Some(ty)),
                    None => (None, None),
                };
                Some(((expected, seed), witness_type))
            })
            .collect::<Option<Vec<_>>>();
        self.locals = original_locals;
        let (holes, witness_types) = types?.into_iter().unzip();
        Some(PartialArgument { ty, holes, witness_types })
    }
}

/// Repeated declarations need keys before they are legal reference roots.
/// Native name resolution and key arity remain owned by the names checker.
fn named_thing_operations(checker: &mut Checker<'_>, cx: &Cx, out: &mut Vec<ReferenceOperation>) {
    let Some(source) = cx.site.and_then(|site| checker.model?.tree(site.tree)) else { return };
    let names: BTreeSet<_> = source.things.iter().map(|info| info.thing.name.as_str()).collect();
    for name in names {
        let value = expr(Node::Thing { name: name.into(), keys: Vec::new() });
        let mark = checker.out.len();
        let unresolved = checker.unresolved;
        let form = checker.named_thing_signature(&value, name, cx);
        let valid = checker.out.len() == mark;
        checker.out.truncate(mark);
        checker.unresolved = unresolved;
        if valid
            && let Some(form) = form
            && !form.params.is_empty()
        {
            call_operations(CallTarget::Thing(name.into()), &[form], out);
        }
    }
}

fn call_operations(target: CallTarget, forms: &[Overload], out: &mut Vec<ReferenceOperation>) {
    let arities: BTreeSet<_> = forms.iter().map(Overload::min_args).collect();
    for arity in arities {
        let signature = forms
            .iter()
            .filter(|form| form.accepts_count(arity))
            .map(Overload::text)
            .collect::<Vec<_>>()
            .join("; ");
        out.push(ReferenceOperation::Call { target: target.clone(), signature, arity, prefilled: None });
    }
}

fn readout_operations(
    checker: &mut Checker<'_>,
    cx: &Cx,
    prefix: &Value,
    ty: &Type,
    out: &mut Vec<ReferenceOperation>,
) {
    if prefix.nesting() >= crate::syntax::lexer::MAX_NESTING {
        return;
    }
    let mut targets = Vec::new();
    if ty.receiver_in(checker.types).is_some_and(|view| view.base == Type::Thing) {
        for entry in
            crate::schema::entries().iter().filter(|entry| entry.ty.is_some_and(super::sig::is_signature))
        {
            if prefix.nesting().saturating_add(entry.path.split('.').count())
                < crate::syntax::lexer::MAX_NESTING
            {
                targets.push(entry.path.split('.').fold(prefix.clone(), |target, name| {
                    expr(Node::Member { target, name: Rc::from(name) })
                }));
            }
        }
    }
    if matches!(prefix.as_node(), Some(Node::Event))
        && let EventTy::Fields(fields) = &cx.event
    {
        targets.extend(
            fields
                .iter()
                .filter(|(_, field)| matches!(field, PayloadField::Call(_)))
                .map(|(name, _)| expr(Node::Member { target: prefix.clone(), name: name.clone() })),
        );
    }
    for target in targets {
        let mark = checker.out.len();
        let unresolved = checker.unresolved;
        let read = checker.read(&target, cx);
        let valid = checker.out.len() == mark;
        checker.out.truncate(mark);
        checker.unresolved = unresolved;
        if valid && let Read::Call { overloads, .. } = read {
            call_operations(CallTarget::Readout(target), &overloads, out);
        }
    }
}

fn reference_operations(checker: &Checker<'_>, ty: &Type) -> Vec<ReferenceOperation> {
    let Some(view) = ty.receiver_in(checker.types) else { return Vec::new() };
    let mut out = Vec::new();
    if let Some((expected, _)) = super::types::index_shape(&view.base) {
        out.push(ReferenceOperation::Index { expected });
    }
    for tree in [false, true] {
        if let Some(element) = checker.selection_element(&view.base, tree)
            && let Some(fields) = checker.record_fields(&element)
        {
            out.extend(fields.iter().map(|field| ReferenceOperation::Select {
                field: field.name.clone(),
                compared: Type::optional(field.ty.clone()),
                tree,
            }));
        }
    }
    out
}

/// Visible roots and their immediate fields, read and write typed by
/// the same checker for initial and nested builder questions.
pub(crate) fn visible_bindings(checker: &mut Checker<'_>, cx: &Cx) -> Vec<Binding> {
    let Some(site) = cx.site else { return Vec::new() };
    let Some(source) = checker.model.and_then(|model| model.tree(site.tree)) else {
        return Vec::new();
    };
    let mut names = Vec::new();
    for info in source.chain(site.thing).into_iter().filter_map(|id| source.info(id)) {
        if let Some(each) = &info.each {
            names.extend(each.item.iter().chain(each.index.iter()).cloned());
        }
        names.extend(info.decls.iter().map(|d| d.name.clone()));
    }
    names.extend(checker.locals.iter().map(|l| l.name.clone()));
    let mut values = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for name in names {
        if seen.insert(name.clone()) && checker.lookup(&name, cx).is_some() {
            values.push(expr(Node::Var { name }));
        }
    }
    values.push(expr(Node::Event));
    values.push(expr(Node::SelfRef));
    values.push(expr(Node::Parent));
    let fields: Vec<Rc<str>> = match &cx.event {
        EventTy::Fields(fields) => fields.iter().map(|(name, _)| name.clone()).collect(),
        EventTy::Record(ty) => match checker.expand(ty) {
            Type::Record(fields) => fields.iter().map(|f| f.name.clone()).collect(),
            _ => Vec::new(),
        },
        _ => Vec::new(),
    };
    values.extend(fields.into_iter().map(|name| expr(Node::Member { target: expr(Node::Event), name })));
    values.extend(
        source
            .things
            .iter()
            .map(|info| expr(Node::Thing { name: Rc::from(info.thing.name.as_str()), keys: Vec::new() })),
    );
    let mut bindings = Vec::new();
    let mut visited = BTreeSet::new();
    for value in values {
        let Some(ty) = add_binding(checker, cx, value.clone(), &mut visited, &mut bindings) else {
            continue;
        };
        extend_members(checker, cx, &value, &ty, &mut visited, &mut bindings, false);
    }
    bindings
}

fn extend_members(
    checker: &mut Checker<'_>,
    cx: &Cx,
    value: &Value,
    ty: &Type,
    visited: &mut BTreeSet<String>,
    bindings: &mut Vec<Binding>,
    capabilities: bool,
) {
    // Check the language's source limit before constructing, formatting
    // or checking another Member node.
    if value.nesting() >= crate::syntax::lexer::MAX_NESTING {
        return;
    }
    let Some(view) = ty.receiver_in(checker.types) else { return };
    if view.base == Type::Thing {
        // Thing capabilities are discovered only for an explicitly
        // opened prefix, never for every thing in the visible scope.
        if capabilities {
            extend_declared_readouts(checker, cx, value, visited, bindings);
            for entry in crate::schema::entries() {
                let count = entry.path.split('.').count();
                if value.nesting().saturating_add(count) > crate::syntax::lexer::MAX_NESTING {
                    continue;
                }
                let next = entry
                    .path
                    .split('.')
                    .fold(value.clone(), |target, name| expr(Node::Member { target, name: Rc::from(name) }));
                add_binding(checker, cx, next, visited, bindings);
            }
        }
        return;
    }
    if let Some(fields) = checker.readable_fields(&view.base) {
        for field in fields.iter() {
            add_binding(
                checker,
                cx,
                expr(Node::Member { target: value.clone(), name: field.name.clone() }),
                visited,
                bindings,
            );
        }
    }
}

/// Only a static @name in this source layer can read .$declaration. Resolve
/// the receiver with the native lookup; instance template internals stay closed.
fn extend_declared_readouts(
    checker: &mut Checker<'_>,
    cx: &Cx,
    value: &Value,
    visited: &mut BTreeSet<String>,
    bindings: &mut Vec<Binding>,
) {
    let Some(Node::Thing { name, .. }) = value.as_node() else { return };
    let (Some(site), Some(model)) = (cx.site, checker.model) else { return };
    let Some(tree) = model.tree(site.tree) else { return };
    let mark = checker.out.len();
    let unresolved = checker.unresolved;
    let target = checker.resolve_thing(value, tree, site.thing, name);
    let valid = checker.out.len() == mark;
    checker.out.truncate(mark);
    checker.unresolved = unresolved;
    let Some(info) = target.filter(|_| valid).and_then(|id| tree.info(id)) else { return };
    let names = info.decls.iter().map(|decl| decl.name.clone()).collect::<Vec<_>>();
    for name in names {
        add_binding(checker, cx, expr(Node::StateOf { target: value.clone(), name }), visited, bindings);
    }
}

/// Adds one reference at this path step. Descendant paths are not eagerly
/// flattened: a small shared type DAG can contain exponentially many.
fn add_binding(
    checker: &mut Checker<'_>,
    cx: &Cx,
    value: Value,
    visited: &mut BTreeSet<String>,
    bindings: &mut Vec<Binding>,
) -> Option<Type> {
    if value.nesting() > crate::syntax::lexer::MAX_NESTING {
        return None;
    }
    let label = crate::syntax::format_value("value", &value, true)?;
    if !visited.insert(label) {
        return None;
    }
    let mark = checker.out.len();
    let ty = checker.expr(&value, None, cx);
    let valid = checker.out.len() == mark;
    checker.out.truncate(mark);
    if !valid {
        return None;
    }
    let writable = if super::members::is_lvalue(&value) {
        let mark = checker.out.len();
        let ty = checker.lvalue(&value, cx);
        let valid = checker.out.len() == mark;
        checker.out.truncate(mark);
        valid.then_some(ty)
    } else {
        None
    };
    bindings.push(Binding { value, ty: ty.clone(), writable });
    Some(ty)
}

pub(crate) struct PatternOptions {
    pub values: Vec<Value>,
    pub literals: Vec<Type>,
    pub named_literal: bool,
}

/// Pattern prototypes are judged by the normal checker and native grammar.
/// Tuple components are requested separately; no Cartesian menu is built.
pub(crate) fn pattern_options(types: &super::PackageTypes, subject: &Type) -> PatternOptions {
    let text = super::locate::TextMap::empty();
    let mut checker = Checker::new(None, types, &text);
    let mut values = Vec::new();
    if subject.is_optional_in(types) {
        values.push(Value::None);
    }
    if checker.overlaps(subject, &Type::Boolean) {
        values.extend([Value::Boolean(true), Value::Boolean(false)]);
    }
    if let Some(symbols) = checker.symbol_members(subject) {
        values.extend(symbols.into_iter().map(Value::Symbol));
    }
    for name in [
        "boolean", "number", "length", "duration", "angle", "color", "time", "text", "symbol", "path",
        "thing", "file", "image", "vector", "font", "expr", "list", "map", "source", "handle", "any",
    ] {
        values.push(expr(Node::TypeTest {
            ty: expr(Node::TBuiltin { name: Rc::from(name), args: Vec::new() }),
        }));
    }
    for (package, name) in types
        .local_names()
        .map(|name| (None, name))
        .chain(types.engine().names().map(|name| (Some(Rc::from("desen")), name)))
    {
        values.push(expr(Node::TypeTest { ty: expr(Node::TNamed { package, name: Rc::from(name) }) }));
    }
    values.retain(|value| {
        crate::syntax::format_pattern(value).is_some() && checker.pattern_allowed(value, subject)
    });
    let mut literals = Vec::new();
    for ty in [Type::Text, Type::Number, Type::Length, Type::Duration, Type::Angle, Type::Color] {
        if checker.overlaps(subject, &ty) {
            literals.push(ty);
        }
    }
    let named_literal = [Type::Symbol, Type::Path, Type::Image, Type::Vector, Type::Font]
        .iter()
        .any(|ty| checker.overlaps(subject, ty));
    PatternOptions { values, literals, named_literal }
}

pub(crate) struct MatchState {
    pub types: Vec<Type>,
    pub valid: bool,
    pub exhaustive: bool,
}

pub(crate) fn match_state(
    package: &Package,
    context: &Context,
    owner: &str,
    key: &str,
    path: &[usize],
    value: &Value,
    action: bool,
) -> Option<MatchState> {
    with_scope(package, context, owner, key, path, |checker, captured| {
        let Node::Match { subject, arms } = value.as_node()? else { return None };
        let types = match subject {
            crate::syntax::node::MatchSubject::Subject(value) => {
                vec![checker.expr(value, None, &captured.cx)]
            }
            crate::syntax::node::MatchSubject::Tuple(values) => {
                values.iter().map(|v| checker.expr(v, None, &captured.cx)).collect()
            }
            crate::syntax::node::MatchSubject::Guard => Vec::new(),
        };
        let before = checker.out.len();
        checker.match_arms(value, subject, arms, &captured.cx, action);
        let diagnostics = &checker.out[before..];
        let exhaustive = !diagnostics.iter().any(|d| matches!(d.code, "D2302" | "D2305"));
        let valid = !diagnostics.iter().any(|d| d.code == "D2306" || (d.is_error() && d.code != "D2302"));
        Some(MatchState { types, valid, exhaustive })
    })
    .flatten()
}

// A1_PROPOSED_TESTS_BEGIN
#[cfg(test)]
mod construction_completion_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn root_hole() -> ConstructionArgument {
        ConstructionArgument {
            value: Some(expr(Node::Hole)),
            answered: false,
            holes: vec![Vec::new()],
            seeds: vec![Value::None],
            hints: vec![None],
        }
    }

    #[test]
    fn independent_root_variables_bind_from_their_own_private_witnesses() {
        let types = super::super::PackageTypes::new();
        let text = super::super::locate::TextMap::empty();
        let mut checker = Checker::new(None, &types, &text);
        let forms = super::super::sig::signatures("(left: T, right: U) → T").unwrap();
        let pivot = Binding { value: Value::Number(3.0), ty: Type::Number, writable: None };
        let bindings = [Binding { value: Value::Duration(200.0), ty: Type::Duration, writable: None }];
        let arguments = [root_hole(), root_hole()];
        let plan = checker.construction(
            &forms,
            &arguments,
            false,
            None,
            &Cx::new(None, EventTy::Missing),
            Some((&pivot, &bindings)),
        );
        assert!(plan.is_some(), "an independent U root must be completable");
        let plan = plan.unwrap();
        assert_eq!(
            plan.holes,
            vec![vec![Type::Any], vec![Type::Any]],
            "private T/U must stay out of public questions"
        );
        assert!(
            plan.completions
                .iter()
                .any(|completion| { completion.holes[1][0].1 == Some(Value::Duration(200.0)) })
        );
    }

    #[test]
    fn composite_root_uses_native_holes_without_replacing_authored_branches() {
        let types = super::super::PackageTypes::new();
        let text = super::super::locate::TextMap::empty();
        let mut checker = Checker::new(None, &types, &text);
        let forms = super::super::sig::signatures("(root: T) → T").unwrap();
        let pivot = Binding { value: Value::Duration(200.0), ty: Type::Duration, writable: None };
        let mut argument = root_hole();
        argument.value = Some(expr(Node::Cond {
            test: Value::Boolean(true),
            then: expr(Node::Hole),
            otherwise: expr(Node::Hole),
        }));
        argument.holes = vec![vec![1], vec![2]];
        argument.seeds = vec![Value::None, Value::None];
        argument.hints = vec![None, None];
        let plan = checker.construction(
            &forms,
            &[argument],
            false,
            None,
            &Cx::new(None, EventTy::Missing),
            Some((&pivot, std::slice::from_ref(&pivot))),
        );
        assert!(plan.is_some(), "a nested root with two holes needs native completion");
        let plan = plan.unwrap();
        assert_eq!(plan.holes[0], vec![Type::Any, Type::Any]);
        assert!(plan.completions.iter().any(|completion| {
            completion.holes[0].len() == 2
                && completion.holes[0].iter().all(|(_, seed)| *seed == Some(Value::Duration(200.0)))
        }));
    }

    #[test]
    fn required_record_callback_uses_the_native_zero_shape() {
        let types = super::super::PackageTypes::new();
        let text = super::super::locate::TextMap::empty();
        let mut checker = Checker::new(None, &types, &text);
        let forms = super::super::sig::signatures(
            "(items: list<T>, f: T -> { value: number, children: list<any> }) → number",
        )
        .unwrap();
        let items = ConstructionArgument {
            value: Some(Value::list(vec![Value::Number(2.0)])),
            answered: true,
            holes: Vec::new(),
            seeds: Vec::new(),
            hints: Vec::new(),
        };
        let plan = checker.construction(
            &forms,
            &[items, root_hole()],
            false,
            None,
            &Cx::new(None, EventTy::Missing),
            None,
        );
        assert!(plan.is_some(), "a native record result cannot depend on scalar prototype coverage");
        let plan = plan.unwrap();
        assert!(!plan.callbacks[1].is_empty());
        assert!(plan.callbacks[1].iter().any(|callback| matches!(callback.seed, Value::Record(_))));
    }
}

// A1_PACKET11_TESTS_BEGIN
#[cfg(test)]
mod composite_leaf_completion_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn open(value: Value, paths: Vec<Vec<usize>>) -> ConstructionArgument {
        let count = paths.len();
        ConstructionArgument {
            value: Some(value),
            answered: false,
            holes: paths,
            seeds: vec![Value::None; count],
            hints: vec![None; count],
        }
    }

    fn list_hole() -> ConstructionArgument {
        open(Value::list(vec![expr(Node::Hole)]), vec![vec![0]])
    }

    #[test]
    fn list_root_binds_from_a_leaf_witness_without_a_whole_list_binding() {
        let types = super::super::PackageTypes::new();
        let text = super::super::locate::TextMap::empty();
        let mut checker = Checker::new(None, &types, &text);
        let forms = super::super::sig::signatures("(items: list<T>) → T").unwrap();
        let pivot = Binding { value: Value::Duration(200.0), ty: Type::Duration, writable: None };
        let plan = checker.construction(
            &forms,
            &[list_hole()],
            false,
            None,
            &Cx::new(None, EventTy::Missing),
            Some((&pivot, std::slice::from_ref(&pivot))),
        );
        assert!(plan.is_some(), "a leaf witness must complete its authored list wrapper");
        let plan = plan.unwrap();
        assert_eq!(plan.holes[0], vec![Type::Any], "private witnesses do not type public questions");
        assert!(
            plan.completions.iter().any(|c| c.holes[0] == [(Type::Duration, Some(Value::Duration(200.0)))])
        );
    }

    #[test]
    fn independent_composite_roots_bind_their_own_element_domains() {
        let types = super::super::PackageTypes::new();
        let text = super::super::locate::TextMap::empty();
        let mut checker = Checker::new(None, &types, &text);
        let forms = super::super::sig::signatures("(left: list<T>, right: list<U>) → T").unwrap();
        let pivot = Binding { value: Value::Duration(200.0), ty: Type::Duration, writable: None };
        let bindings = [Binding { value: Value::text("leaf"), ty: Type::Text, writable: None }];
        let plan = checker.construction(
            &forms,
            &[list_hole(), list_hole()],
            false,
            None,
            &Cx::new(None, EventTy::Missing),
            Some((&pivot, &bindings)),
        );
        assert!(plan.is_some(), "independent nested T/U roots must use their own witnesses");
        let plan = plan.unwrap();
        assert_eq!(plan.holes, vec![vec![Type::Any], vec![Type::Any]]);
        assert!(plan.completions.iter().any(|c| {
            c.holes[0] == [(Type::Duration, Some(Value::Duration(200.0)))]
                && c.holes[1] == [(Type::Text, Some(Value::text("leaf")))]
        }));
    }

    #[test]
    fn record_root_completes_distinct_contextual_holes_from_native_bindings() {
        let types = super::super::PackageTypes::new();
        let text = super::super::locate::TextMap::empty();
        let mut checker = Checker::new(None, &types, &text);
        let forms = super::super::sig::signatures("(root: { value: T, label: text }) → T").unwrap();
        let pivot = Binding { value: Value::Duration(200.0), ty: Type::Duration, writable: None };
        let bindings = [Binding { value: Value::text("leaf"), ty: Type::Text, writable: None }];
        let argument = open(
            expr(Node::Record {
                entries: vec![("value".into(), expr(Node::Hole)), ("label".into(), expr(Node::Hole))],
            }),
            vec![vec![0], vec![1]],
        );
        let plan = checker.construction(
            &forms,
            &[argument],
            false,
            None,
            &Cx::new(None, EventTy::Missing),
            Some((&pivot, &bindings)),
        );
        assert!(plan.is_some(), "a whole record binding must not be required for leaf completion");
        let plan = plan.unwrap();
        assert_eq!(plan.holes[0], vec![Type::Any, Type::Text]);
        assert!(plan.completions.iter().any(|c| {
            c.holes[0]
                == [(Type::Duration, Some(Value::Duration(200.0))), (Type::Text, Some(Value::text("leaf")))]
        }));
    }

    #[test]
    fn literal_signature_position_does_not_block_a_later_composite_root() {
        let types = super::super::PackageTypes::new();
        let text = super::super::locate::TextMap::empty();
        let mut checker = Checker::new(None, &types, &text);
        let forms = super::super::sig::signatures("(mode: lit sample, items: list<T>) → T").unwrap();
        let pivot = Binding { value: Value::Duration(200.0), ty: Type::Duration, writable: None };
        let literal = open(expr(Node::Hole), vec![Vec::new()]);
        let plan = checker.construction(
            &forms,
            &[literal, list_hole()],
            false,
            None,
            &Cx::new(None, EventTy::Missing),
            Some((&pivot, std::slice::from_ref(&pivot))),
        );
        assert!(plan.is_some(), "native literal signature metadata must precede a generic root");
        let plan = plan.unwrap();
        assert!(plan.completions.iter().any(|c| {
            c.holes[0] == [(Type::symbols(["sample"]), Some(Value::Symbol("sample".into())))]
                && c.holes[1] == [(Type::Duration, Some(Value::Duration(200.0)))]
        }));
    }
}

// A1_PACKET16_TESTS_BEGIN
#[cfg(test)]
mod callback_document_zero_tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
    use super::*;

    fn required_callback(result: &str) -> ConstructionPlan {
        let types = super::super::PackageTypes::new();
        let text = super::super::locate::TextMap::empty();
        let mut checker = Checker::new(None, &types, &text);
        let forms =
            super::super::sig::signatures(&format!("(value: number, f: number -> {result}) → {result}"))
                .unwrap();
        let args = [
            ConstructionArgument {
                value: Some(Value::Number(2.0)),
                answered: true,
                holes: Vec::new(),
                seeds: Vec::new(),
                hints: Vec::new(),
            },
            ConstructionArgument {
                value: Some(expr(Node::Hole)),
                answered: false,
                holes: vec![Vec::new()],
                seeds: vec![Value::None],
                hints: vec![None],
            },
        ];
        let plan = checker.construction(&forms, &args, false, None, &Cx::new(None, EventTy::Missing), None);
        assert!(plan.is_some(), "native zero callback completion missing for {result}");
        plan.unwrap()
    }

    #[test]
    fn required_time_callback_has_a_writable_document_witness() {
        let plan = required_callback("time");
        assert!(!plan.callbacks[1].is_empty());
        for prototype in &plan.callbacks[1] {
            let source = crate::syntax::format_value("value", &prototype.seed, true);
            assert!(source.is_some(), "a runtime time value cannot witness a document callback");
            let source = source.unwrap();
            assert!(crate::syntax::parse_value("value", &source).is_ok(), "{source}");
            assert!(!matches!(prototype.seed, Value::Time(_)), "runtime-only plain value leaked");
        }
    }

    #[test]
    fn required_record_callback_recursively_uses_document_zero_values() {
        let plan = required_callback("{ at: time, children: list<any> }");
        assert!(!plan.callbacks[1].is_empty());
        for prototype in &plan.callbacks[1] {
            let source = crate::syntax::format_value("value", &prototype.seed, true);
            assert!(source.is_some(), "a nested runtime-only time makes the record witness unwritable");
            let source = source.unwrap();
            assert!(crate::syntax::parse_value("value", &source).is_ok(), "{source}");
        }
    }
}
