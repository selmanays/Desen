//! Typed value drafts (08 §8.6). A draft lives outside the document. The
//! private completion walk proves that a choice has a valid continuation;
//! its witness values are never copied into the draft or the document.

use std::rc::Rc;

use super::actions::{self, ActionForm};
use super::facet::{self, Candidate};
use super::{Choice, Command, Editor, Input, LineRef, Pick, Rejection};
use crate::check::{EditorRead, PackageTypes};
use crate::syntax::document::Package;
use crate::syntax::node::{Node, UnaryOp, expr, hole};
use crate::types::lower::{NameContext, lower_param};
use crate::types::{Field, Type, TypeEnv, TypeName, assignable};
use crate::value::Value;

/// Structured expressions and actions share one value option model.
/// Further forms extend this model in later stages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueForm {
    Read,
    Conditional,
    List,
    Record,
    Action(ActionForm),
}

impl ValueForm {
    pub fn label(self) -> &'static str {
        match self {
            Self::Read => "<read>",
            Self::Conditional => "<conditional>",
            Self::List => "<list>",
            Self::Record => "<record>",
            Self::Action(action) => action.label(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
struct Hole {
    ty: Type,
    constant: bool,
    test: bool,
    whole: bool,
    action_item: bool,
}

#[derive(Debug, Clone, PartialEq)]
enum Part {
    Hole(Hole),
    Value(Value),
    Read { path: Option<Value>, context: Hole },
    ActionTarget(ActionForm),
    Action { form: ActionForm, target: Value, operand: Box<Part> },
    Conditional { condition: Box<Part>, then: Box<Part>, otherwise: Box<Part> },
    List { item: Hole, items: Vec<Part>, closed: bool },
    Record { fields: Rc<[Field]>, context: Hole, entries: Vec<(Rc<str>, Part)>, closed: bool },
}

impl Part {
    fn complete(&self) -> bool {
        match self {
            Self::Hole(_) | Self::ActionTarget(_) | Self::Read { .. } => false,
            Self::Action { operand, .. } => operand.complete(),
            Self::Value(_) => true,
            Self::Conditional { condition, then, otherwise } => {
                condition.complete() && then.complete() && otherwise.complete()
            }
            Self::List { items, closed, .. } => *closed && items.iter().all(Self::complete),
            Self::Record { entries, closed, .. } => *closed && entries.iter().all(|(_, p)| p.complete()),
        }
    }

    fn active(&self) -> Option<&Part> {
        match self {
            Self::Hole(_) | Self::ActionTarget(_) | Self::Read { .. } => Some(self),
            Self::Action { operand, .. } => operand.active(),
            Self::Value(_) => None,
            Self::Conditional { condition, then, otherwise } => {
                condition.active().or_else(|| then.active()).or_else(|| otherwise.active())
            }
            Self::List { items, closed, .. } => {
                items.iter().find_map(Self::active).or_else(|| (!closed).then_some(self))
            }
            Self::Record { entries, closed, .. } => {
                entries.iter().find_map(|(_, p)| p.active()).or_else(|| (!closed).then_some(self))
            }
        }
    }

    fn active_mut(&mut self) -> Option<&mut Part> {
        let container = match &*self {
            Self::List { items, closed, .. } => !closed && items.iter().all(Self::complete),
            Self::Record { entries, closed, .. } => !closed && entries.iter().all(|(_, p)| p.complete()),
            _ => false,
        };
        if container {
            return Some(self);
        }
        match self {
            Self::Hole(_) | Self::ActionTarget(_) | Self::Read { .. } => Some(self),
            Self::Action { operand, .. } => operand.active_mut(),
            Self::Value(_) => None,
            Self::Conditional { condition, then, otherwise } => {
                if !condition.complete() {
                    condition.active_mut()
                } else if !then.complete() {
                    then.active_mut()
                } else {
                    otherwise.active_mut()
                }
            }
            Self::List { items, .. } => items.iter_mut().find(|p| !p.complete()).and_then(Self::active_mut),
            Self::Record { entries, .. } => {
                entries.iter_mut().find(|(_, p)| !p.complete()).and_then(|(_, p)| p.active_mut())
            }
        }
    }

    fn value(&self) -> Value {
        match self {
            Self::Hole(_) => hole(),
            Self::Value(value) => value.clone(),
            Self::Read { .. } => hole(),
            Self::ActionTarget(form) => form.value(hole(), hole()),
            Self::Action { form, target, operand } => form.value(target.clone(), operand.value()),
            Self::Conditional { condition, then, otherwise } => {
                expr(Node::Cond { test: condition.value(), then: then.value(), otherwise: otherwise.value() })
            }
            Self::List { item, items, .. } => {
                actions::list(&item.ty, items.iter().map(Self::value).collect())
            }
            Self::Record { entries, .. } => record(entries.iter().map(|(name, p)| (name.clone(), p.value()))),
        }
    }
}

/// A line-bound draft. All mutations go through choices offered by the
/// editor; the baseline prevents applying a draft to a changed document.
#[derive(Debug, Clone, PartialEq)]
pub struct ValueDraft {
    state: Rc<DraftState>,
}

#[derive(Debug, Clone, PartialEq)]
struct DraftState {
    line: LineRef,
    baseline: Rc<Package>,
    reads: Vec<EditorRead>,
    root_candidates: Vec<Candidate>,
    root: Part,
}

impl ValueDraft {
    pub fn line(&self) -> &LineRef {
        &self.state.line
    }

    /// The current structural value, including unfilled holes. Open
    /// containers remain incomplete even when this value contains no hole.
    pub fn value(&self) -> Value {
        self.state.root.value()
    }

    pub fn is_complete(&self) -> bool {
        self.state.root.complete()
    }

    /// The current hole's expected type; `None` at a container question or
    /// when the draft is complete.
    pub fn expected_type(&self) -> Option<&Type> {
        match self.state.root.active()? {
            Part::Hole(hole) | Part::Read { context: hole, .. } => Some(&hole.ty),
            _ => None,
        }
    }

    pub fn is_test(&self) -> bool {
        matches!(
            self.state.root.active(),
            Some(Part::Hole(Hole { test: true, .. }) | Part::Read { context: Hole { test: true, .. }, .. })
        )
    }
}

impl Editor {
    pub fn begin_value(&self, line: &LineRef) -> Result<ValueDraft, Rejection> {
        let thing = super::tree::thing(self.document(), &line.thing)
            .ok_or_else(|| Rejection::new("The draft's thing does not exist."))?;
        let (ty, constant) = if line.is_argument() {
            let declaration = facet::parameter(self.document(), thing, &line.key)
                .ok_or_else(|| Rejection::new("The argument has no declared parameter."))?;
            let parameter = declaration
                .ty
                .as_ref()
                .and_then(|ty| lower_param(ty, NameContext::Package).ok())
                .ok_or_else(|| Rejection::new("The argument has no declared type."))?;
            let ty = if declaration.value.is_some() && !parameter.bind {
                Type::optional(parameter.ty)
            } else {
                parameter.ty
            };
            (ty, false)
        } else if crate::schema::handler_for_key(&line.key).is_some() {
            (Type::Action, false)
        } else {
            let (entry, _) = facet::property_entry(&line.key)
                .ok_or_else(|| Rejection::new("This line needs a later value-builder form."))?;
            let ty = crate::check::property_type(entry)
                .ok_or_else(|| Rejection::new("The property has no value type."))?;
            let ty = if entry.is_static { ty } else { Type::optional(ty) };
            (ty, entry.is_static)
        };
        Ok(ValueDraft {
            state: Rc::new(DraftState {
                line: line.clone(),
                baseline: Rc::new(self.document().clone()),
                reads: if constant {
                    Vec::new()
                } else {
                    crate::check::editor_reads_for(
                        self.document(),
                        &line.thing.identity(),
                        Some(&line.key),
                        &[],
                    )
                },
                root_candidates: facet::candidates(self, line),
                root: Part::Hole(Hole { ty, constant, test: false, whole: true, action_item: false }),
            }),
        })
    }

    pub fn choose_value(&self, draft: &ValueDraft, pick: &Pick) -> Result<ValueDraft, Rejection> {
        self.check_draft(draft)?;
        if !options(self, draft).iter().any(|choice| &choice.pick == pick) {
            return Err(Rejection::new("The choice is not offered for this part of the draft."));
        }
        if matches!(pick, Pick::Input(_)) {
            return Err(Rejection::new("Complete the literal input with its typed value."));
        }
        let mut next = draft.clone();
        let types = crate::check::package_types(self.document());
        apply_pick(&mut Rc::make_mut(&mut next.state).root, pick, &types, &draft.state.reads)?;
        Ok(next)
    }

    pub fn complete_value_input(
        &self,
        draft: &ValueDraft,
        input: &Input,
        text: &str,
    ) -> Result<ValueDraft, Rejection> {
        self.check_draft(draft)?;
        if !options(self, draft).iter().any(|choice| choice.pick == Pick::Input(input.clone())) {
            return Err(Rejection::new("The input is not offered for this part of the draft."));
        }
        let pick = input.read(text)?;
        let mut next = draft.clone();
        let types = crate::check::package_types(self.document());
        apply_pick(&mut Rc::make_mut(&mut next.state).root, &pick, &types, &draft.state.reads)?;
        if !has_completion(self, &next, &types) {
            return Err(Rejection::new("The literal leaves no valid completion of the draft."));
        }
        Ok(next)
    }

    pub fn finish_value(&self, draft: &ValueDraft) -> Result<Command, Rejection> {
        self.check_draft(draft)?;
        if !draft.is_complete() {
            return Err(Rejection::new("Fill the holes and finish each container first."));
        }
        let value = crate::syntax::normal::normalize_value(&draft.value());
        if !locally_valid(self, draft, &value) {
            return Err(Rejection::new("The completed value does not fit its source line."));
        }
        let command = Command::Set(draft.state.line.clone(), value);
        self.judge(&command)?;
        Ok(command)
    }

    fn check_draft(&self, draft: &ValueDraft) -> Result<(), Rejection> {
        if self.document() != draft.state.baseline.as_ref() {
            return Err(Rejection::new("The document changed; begin a new value draft."));
        }
        Ok(())
    }
}

fn record(entries: impl IntoIterator<Item = (Rc<str>, Value)>) -> Value {
    crate::syntax::normal::record_value(entries.into_iter().collect())
}

/// Structural alternatives of a type, resolving names without following a
/// recursive definition twice on the same path.
fn alternatives(ty: &Type, types: &PackageTypes, seen: &mut Vec<TypeName>, out: &mut Vec<Type>) {
    match ty {
        Type::Optional(inner) => alternatives(inner, types, seen, out),
        Type::Union(members) => {
            for member in members.iter() {
                alternatives(member, types, seen, out);
            }
        }
        Type::Named(name) => {
            if !seen.contains(name)
                && let Some(named) = types.named(name)
            {
                seen.push(name.clone());
                alternatives(&named.definition, types, seen, out);
                seen.pop();
            }
        }
        _ => out.push(ty.clone()),
    }
}

fn structural(ty: &Type, types: &PackageTypes) -> Vec<Type> {
    let mut out = Vec::new();
    alternatives(ty, types, &mut Vec::new(), &mut out);
    out
}

fn form_part(form: ValueForm, hole: &Hole, types: &PackageTypes) -> Option<Part> {
    let child = Hole { whole: false, ..hole.clone() };
    match form {
        ValueForm::Read if !hole.constant && hole.ty != Type::Action => {
            Some(Part::Read { path: None, context: child.clone() })
        }
        ValueForm::Action(form) if hole.ty == Type::Action => Some(Part::ActionTarget(form)),
        ValueForm::List if hole.ty == Type::Action && !hole.action_item => Some(Part::List {
            item: Hole { action_item: true, ..child.clone() },
            items: Vec::new(),
            closed: false,
        }),
        ValueForm::Conditional if !hole.constant && hole.ty != Type::Action => Some(Part::Conditional {
            condition: Box::new(Part::Hole(Hole {
                ty: Type::Boolean,
                constant: false,
                test: true,
                whole: false,
                action_item: false,
            })),
            then: Box::new(Part::Hole(child.clone())),
            otherwise: Box::new(Part::Hole(child)),
        }),
        ValueForm::List if !hole.test => structural(&hole.ty, types).into_iter().find_map(|ty| {
            if let Type::List(item) = ty {
                Some(Part::List {
                    item: Hole { ty: *item, ..child.clone() },
                    items: Vec::new(),
                    closed: false,
                })
            } else {
                None
            }
        }),
        ValueForm::Record if !hole.test => structural(&hole.ty, types).into_iter().find_map(|ty| {
            if let Type::Record(fields) = ty {
                Some(Part::Record { fields, context: child.clone(), entries: Vec::new(), closed: false })
            } else {
                None
            }
        }),
        _ => None,
    }
}

fn apply_pick(
    root: &mut Part,
    pick: &Pick,
    types: &PackageTypes,
    reads: &[EditorRead],
) -> Result<(), Rejection> {
    let part = root.active_mut().ok_or_else(|| Rejection::new("The draft is already complete."))?;
    match (&mut *part, pick) {
        (Part::ActionTarget(form), Pick::Value(target)) => {
            let read = reads
                .iter()
                .find(|read| read.value == *target)
                .ok_or_else(|| Rejection::new("The target is not available in this scope."))?;
            *part = action_target(*form, read, types)
                .ok_or_else(|| Rejection::new("The action does not accept this target type."))?;
        }
        (Part::Read { path, .. }, Pick::Read(value)) => *path = Some(value.clone()),
        (Part::Read { .. }, Pick::Value(value)) => *part = Part::Value(value.clone()),
        (Part::Hole(_), Pick::Value(value)) => *part = Part::Value(value.clone()),
        (Part::Hole(hole), Pick::Form(form)) => {
            *part = form_part(*form, hole, types)
                .ok_or_else(|| Rejection::new("The form cannot fill this hole."))?;
        }
        (Part::List { item, items, closed: false }, Pick::AddItem) => {
            items.push(Part::Hole(item.clone()));
        }
        (Part::Record { fields, context, entries, closed: false }, Pick::Field(name)) => {
            let field = fields
                .iter()
                .find(|field| &*field.name == name)
                .filter(|field| !entries.iter().any(|(name, _)| name == &field.name))
                .ok_or_else(|| Rejection::new("The record field is unavailable."))?;
            entries.push((field.name.clone(), Part::Hole(Hole { ty: field.ty.clone(), ..context.clone() })));
        }
        (Part::List { item, items, closed }, Pick::Finish) => {
            if item.ty == Type::Action && items.is_empty() {
                return Err(Rejection::new("Add an action before finishing the list."));
            }
            *closed = true;
        }
        (Part::Record { fields, entries, closed, .. }, Pick::Finish) => {
            if fields.iter().any(|field| {
                !assignable(&Type::None, &field.ty, types)
                    && !entries.iter().any(|(name, _)| name == &field.name)
            }) {
                return Err(Rejection::new("Fill the required record fields before finishing."));
            }
            *closed = true;
        }
        _ => return Err(Rejection::new("The choice does not fill this part of the draft.")),
    }
    Ok(())
}

fn literals(draft: &ValueDraft, hole: &Hole, types: &PackageTypes) -> Vec<Candidate> {
    if hole.ty == Type::Action {
        return Vec::new();
    }
    let mut candidates = if hole.whole {
        draft.state.root_candidates.clone()
    } else {
        facet::typed_candidates(&draft.state.baseline, &draft.state.line.key, &hole.ty, types)
    };
    if !hole.whole && assignable(&Type::None, &hole.ty, types) {
        candidates.push(Candidate::Value(Value::None));
    }
    candidates
}

fn reads(draft: &ValueDraft, hole: &Hole, types: &PackageTypes, guards: &[(Value, bool)]) -> Vec<Value> {
    if hole.constant || hole.ty == Type::Action {
        return Vec::new();
    }
    let mut out = Vec::new();
    for read in crate::check::editor_reads_for(
        &draft.state.baseline,
        &draft.state.line.thing.identity(),
        Some(&draft.state.line.key),
        guards,
    ) {
        if if hole.test { read.test } else { assignable(&read.ty, &hole.ty, types) } {
            out.push(read.value.clone());
            if hole.test {
                out.push(expr(Node::Unary { operator: UnaryOp::Not, operand: read.value.clone() }));
            }
        }
    }
    out
}

fn choices(draft: &ValueDraft, types: &PackageTypes) -> Vec<Choice> {
    let mut out = Vec::new();
    let guards = active_guards(&draft.state.root);
    match draft.state.root.active() {
        Some(Part::Hole(hole)) => {
            for candidate in literals(draft, hole, types) {
                out.push(match candidate {
                    Candidate::Value(value) => value_choice(&draft.state.line.key, value),
                    Candidate::Input(input) => Choice { label: input.kind.label(), pick: Pick::Input(input) },
                });
            }
            out.extend(
                reads(draft, hole, types, &guards)
                    .into_iter()
                    .map(|value| value_choice(&draft.state.line.key, value)),
            );
            for form in [ValueForm::Read, ValueForm::Conditional, ValueForm::List, ValueForm::Record]
                .into_iter()
                .chain(ActionForm::ALL.map(ValueForm::Action))
            {
                if form_part(form, hole, types).is_some() {
                    out.push(Choice { label: form.label().to_string(), pick: Pick::Form(form) });
                }
            }
        }
        Some(Part::Read { path, context }) => {
            let members = read_choices(draft, path.as_ref(), &guards);
            for member in members {
                if member.read.as_ref().is_some_and(|read| fits_read(read, context, types)) {
                    out.push(value_choice(&draft.state.line.key, member.value.clone()));
                }
                if !crate::check::editor_read_members(
                    &draft.state.baseline,
                    &draft.state.line.thing.identity(),
                    &draft.state.line.key,
                    &guards,
                    &member.value,
                )
                .is_empty()
                {
                    let mut choice = value_choice(&draft.state.line.key, member.value.clone());
                    choice.label = format!("<{}>", choice.label);
                    choice.pick = Pick::Read(member.value);
                    out.push(choice);
                }
            }
        }
        Some(Part::ActionTarget(form)) => {
            out.extend(
                draft
                    .state
                    .reads
                    .iter()
                    .filter(|read| form.operand(&read.ty, types).is_some())
                    .map(|read| value_choice(&draft.state.line.key, read.value.clone())),
            );
        }
        Some(Part::List { .. }) => {
            out.push(Choice { label: "add item".to_string(), pick: Pick::AddItem });
            out.push(Choice { label: "finish".to_string(), pick: Pick::Finish });
        }
        Some(Part::Record { fields, entries, .. }) => {
            out.extend(
                fields.iter().filter(|field| !entries.iter().any(|(name, _)| name == &field.name)).map(
                    |field| Choice {
                        label: if &*field.name == "finish" {
                            "<field finish>".to_string()
                        } else {
                            field.name.to_string()
                        },
                        pick: Pick::Field(field.name.to_string()),
                    },
                ),
            );
            out.push(Choice { label: "finish".to_string(), pick: Pick::Finish });
        }
        _ => {}
    }
    out
}

fn value_choice(key: &str, value: Value) -> Choice {
    let label = crate::syntax::format_value(key, &value, true).unwrap_or_else(|| format!("{value:?}"));
    Choice { label, pick: Pick::Value(value) }
}

pub(crate) fn options(editor: &Editor, draft: &ValueDraft) -> Vec<Choice> {
    if editor.check_draft(draft).is_err() {
        return Vec::new();
    }
    let types = crate::check::package_types(editor.document());
    offered_choices(editor, draft, &types, choices(draft, &types))
}

fn offered_choices(
    editor: &Editor,
    draft: &ValueDraft,
    types: &PackageTypes,
    choices: Vec<Choice>,
) -> Vec<Choice> {
    let mut out = Vec::new();
    for choice in choices {
        let possible = match &choice.pick {
            Pick::Input(input) => facet::samples(input).into_iter().any(|value| {
                let mut next = draft.clone();
                apply_pick(
                    &mut Rc::make_mut(&mut next.state).root,
                    &Pick::Value(value),
                    types,
                    &draft.state.reads,
                )
                .is_ok()
                    && has_completion(editor, &next, types)
            }),
            pick => {
                let mut next = draft.clone();
                apply_pick(&mut Rc::make_mut(&mut next.state).root, pick, types, &draft.state.reads).is_ok()
                    && has_completion(editor, &next, types)
            }
        };
        if possible && !out.iter().any(|old: &Choice| old.pick == choice.pick) {
            out.push(choice);
        }
    }
    out
}

fn has_completion(editor: &Editor, draft: &ValueDraft, types: &PackageTypes) -> bool {
    completions(draft, &draft.state.root, types, &[], &mut Vec::new(), &mut |value| {
        let value = crate::syntax::normal::normalize_value(&value);
        locally_valid(editor, draft, &value) && editor.offered(&Command::Set(draft.state.line.clone(), value))
    })
}

fn locally_valid(editor: &Editor, draft: &ValueDraft, value: &Value) -> bool {
    let Ok(outcome) = editor.run(&Command::Set(draft.state.line.clone(), value.clone())) else {
        return false;
    };
    let Some(document) = &outcome.document else { return false };
    let errors = super::validity::Errors::of(document);
    !errors.list().iter().any(|diagnostic| super::validity::wrote(&outcome.written, diagnostic))
}

/// Visits finite witnesses until the caller accepts one. Recursive named
/// types may use an existing readable value, but cannot invent an infinite
/// required record. Lists can finish or add one witnessing item.
fn completions(
    draft: &ValueDraft,
    part: &Part,
    types: &PackageTypes,
    guards: &[(Value, bool)],
    seen: &mut Vec<Type>,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    match part {
        Part::Value(value) => accept(value.clone()),
        Part::Read { path, context } => {
            complete_read(draft, path.as_ref(), context, types, guards, &mut Vec::new(), accept)
        }
        Part::Hole(hole) if hole.ty == Type::Action => ActionForm::ALL
            .into_iter()
            .any(|form| completions(draft, &Part::ActionTarget(form), types, guards, seen, accept)),
        Part::ActionTarget(form) => draft.state.reads.iter().any(|read| {
            action_target(*form, read, types)
                .is_some_and(|part| completions(draft, &part, types, guards, seen, accept))
        }),
        Part::Action { form, target, operand } => {
            completions(draft, operand, types, guards, seen, &mut |value| {
                accept(form.value(target.clone(), value))
            })
        }
        Part::Hole(hole) => {
            for candidate in literals(draft, hole, types) {
                let values = match candidate {
                    Candidate::Value(value) => vec![value],
                    Candidate::Input(input) => facet::samples(&input),
                };
                for value in values {
                    if accept(value) {
                        return true;
                    }
                }
            }
            for value in reads(draft, hole, types, guards) {
                if accept(value) {
                    return true;
                }
            }
            if seen.contains(&hole.ty) {
                return false;
            }
            seen.push(hole.ty.clone());
            for form in [ValueForm::List, ValueForm::Record] {
                if let Some(part) = form_part(form, hole, types)
                    && completions(draft, &part, types, guards, seen, accept)
                {
                    seen.pop();
                    return true;
                }
            }
            seen.pop();
            false
        }
        Part::Conditional { condition, then, otherwise } => {
            let inherited = seen.clone();
            completions(draft, condition, types, guards, seen, &mut |test| {
                let mut positive = guards.to_vec();
                positive.push((test.clone(), true));
                let mut negative = guards.to_vec();
                negative.push((test.clone(), false));
                completions(draft, then, types, &positive, &mut inherited.clone(), &mut |yes| {
                    completions(draft, otherwise, types, &negative, &mut inherited.clone(), &mut |no| {
                        accept(expr(Node::Cond { test: test.clone(), then: yes.clone(), otherwise: no }))
                    })
                })
            })
        }
        Part::List { item, items, closed } => {
            if (item.ty != Type::Action || !items.is_empty())
                && parts(draft, items, types, guards, seen, &mut Vec::new(), &mut |values| {
                    accept(actions::list(&item.ty, values))
                })
            {
                return true;
            }
            if !closed {
                let mut next = items.clone();
                next.push(Part::Hole(item.clone()));
                return parts(draft, &next, types, guards, seen, &mut Vec::new(), &mut |values| {
                    accept(actions::list(&item.ty, values))
                });
            }
            false
        }
        Part::Record { fields, context, entries, closed } => {
            let mut entries = entries.clone();
            if !closed {
                for field in fields.iter().filter(|field| !assignable(&Type::None, &field.ty, types)) {
                    if !entries.iter().any(|(name, _)| name == &field.name) {
                        entries.push((
                            field.name.clone(),
                            Part::Hole(Hole { ty: field.ty.clone(), ..context.clone() }),
                        ));
                    }
                }
            }
            let names: Vec<_> = entries.iter().map(|(name, _)| name.clone()).collect();
            let entries: Vec<_> = entries.into_iter().map(|(_, part)| part).collect();
            parts(draft, &entries, types, guards, seen, &mut Vec::new(), &mut |values| {
                accept(record(names.iter().cloned().zip(values)))
            })
        }
    }
}

fn parts(
    draft: &ValueDraft,
    remaining: &[Part],
    types: &PackageTypes,
    guards: &[(Value, bool)],
    seen: &mut Vec<Type>,
    values: &mut Vec<Value>,
    accept: &mut dyn FnMut(Vec<Value>) -> bool,
) -> bool {
    let Some((first, rest)) = remaining.split_first() else { return accept(values.clone()) };
    let mut child_seen = seen.clone();
    completions(draft, first, types, guards, &mut child_seen, &mut |value| {
        values.push(value);
        let accepted = parts(draft, rest, types, guards, seen, values, accept);
        values.pop();
        accepted
    })
}

/// Adds the first stage's expression choices to the existing value
/// question. The cascading property tree asks the same question.
pub(crate) fn additional(editor: &Editor, line: &LineRef) -> Vec<Choice> {
    let Ok(draft) = editor.begin_value(line) else { return Vec::new() };
    let types = crate::check::package_types(editor.document());
    let choices = choices(&draft, &types)
        .into_iter()
        .filter(|choice| match &choice.pick {
            Pick::Form(_) => true,
            Pick::Value(Value::Expr(node)) => matches!(&**node, Node::Var { .. }),
            _ => false,
        })
        .collect();
    offered_choices(editor, &draft, &types, choices)
}

fn action_target(form: ActionForm, read: &EditorRead, types: &PackageTypes) -> Option<Part> {
    Some(match form.operand(&read.ty, types)? {
        Some(ty) => Part::Action {
            form,
            target: read.value.clone(),
            operand: Box::new(Part::Hole(Hole {
                ty,
                constant: false,
                test: false,
                whole: false,
                action_item: false,
            })),
        },
        None => Part::Value(form.value(read.value.clone(), Value::None)),
    })
}

fn fits_read(read: &EditorRead, hole: &Hole, types: &PackageTypes) -> bool {
    if hole.test { read.test } else { assignable(&read.ty, &hole.ty, types) }
}

fn read_choices(
    draft: &ValueDraft,
    path: Option<&Value>,
    guards: &[(Value, bool)],
) -> Vec<crate::check::EditorMember> {
    let line = &draft.state.line;
    let package = &draft.state.baseline;
    match path {
        Some(path) => {
            crate::check::editor_read_members(package, &line.thing.identity(), &line.key, guards, path)
        }
        None => crate::check::editor_read_roots(package, &line.thing.identity(), &line.key, guards)
            .into_iter()
            .map(|read| crate::check::EditorMember { value: read.value.clone(), read: Some(read) })
            .collect(),
    }
}

fn complete_read(
    draft: &ValueDraft,
    path: Option<&Value>,
    hole: &Hole,
    types: &PackageTypes,
    guards: &[(Value, bool)],
    seen: &mut Vec<Type>,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    for member in read_choices(draft, path, guards) {
        if member.read.as_ref().is_some_and(|r| fits_read(r, hole, types)) && accept(member.value.clone()) {
            return true;
        }
        let ty = crate::check::editor_infer(
            &draft.state.baseline,
            &draft.state.line.thing.identity(),
            &draft.state.line.key,
            guards,
            &member.value,
        )
        .map(|r| r.ty);
        if ty.as_ref().is_some_and(|ty| seen.contains(ty)) {
            continue;
        }
        if let Some(ty) = &ty {
            seen.push(ty.clone());
        }
        if complete_read(draft, Some(&member.value), hole, types, guards, seen, accept) {
            return true;
        }
        if ty.is_some() {
            seen.pop();
        }
    }
    false
}

fn active_guards(root: &Part) -> Vec<(Value, bool)> {
    fn walk(part: &Part, guards: &mut Vec<(Value, bool)>) {
        match part {
            Part::Conditional { condition, then, otherwise } if condition.complete() => {
                if !then.complete() {
                    guards.push((condition.value(), true));
                    walk(then, guards);
                } else if !otherwise.complete() {
                    guards.push((condition.value(), false));
                    walk(otherwise, guards);
                }
            }
            Part::Conditional { condition, .. } => walk(condition, guards),
            Part::Action { operand, .. } => walk(operand, guards),
            Part::List { items, .. } => {
                if let Some(p) = items.iter().find(|p| !p.complete()) {
                    walk(p, guards);
                }
            }
            Part::Record { entries, .. } => {
                if let Some((_, p)) = entries.iter().find(|(_, p)| !p.complete()) {
                    walk(p, guards);
                }
            }
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(root, &mut out);
    out
}
