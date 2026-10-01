//! Typed value drafts (08 §8.6). A draft lives outside the document. The
//! private completion walk proves that a choice has a valid continuation;
//! its witness values are never copied into the draft or the document.

use std::rc::Rc;

#[cfg(test)]
mod tests;

#[cfg(test)]
thread_local! {
    pub(super) static WITNESSES: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

use super::actions::{self, ActionForm};
use super::facet::{self, Candidate};
use super::{Choice, Command, Editor, Input, LineRef, Pick, Rejection};
use crate::check::{EditorContext, EditorRead, EditorScope, SigType};

mod calls;
mod control;
mod effects;
mod key;
pub use key::KeyDraft;
pub(super) use key::{available as key_available, options as key_options};
mod declaration_types;
mod declarations;
mod open_records;
mod prefixes;
use super::options::Want;
mod repeats;
mod sequences;
mod shapes;
mod symbols;
use crate::syntax::document::Package;
use crate::syntax::node::{BinaryOp, Node, UnaryOp, expr, hole};
use crate::types::lower::{NameContext, lower_param};
use crate::types::{Field, Type, TypeEnv, TypeName, assignable};
use crate::value::Value;
pub use calls::Callable;
use calls::*;
use control::Control;
pub use control::MatchPatternForm;

/// Structured expressions and actions share one value option model.
/// Further forms extend this model in later stages.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueForm {
    Symbol,
    Repeat,
    Index,
    Text,
    Declarations,
    TypeOptional,
    TypeBind,
    TypeList,
    TypeMap,
    TypeRecord,
    TypeSymbols,
    InferredType,
    InitialValue,
    Call,
    Lambda,
    IndexedLambda,
    Read,
    ReadExpression,
    Unary(UnaryOp),
    Binary(BinaryOp),
    Conditional,
    If,
    Match,
    TupleMatch,
    GuardMatch,
    Invoke,
    Reload,
    Let,
    Emit,
    ThingId,
    Pattern(MatchPatternForm),
    List,
    Record,
    Action(ActionForm),
}

impl ValueForm {
    pub fn label(self) -> &'static str {
        match self {
            Self::Symbol => "<symbol>",
            Self::Repeat => "<repeat>",
            Self::Index => "<index>",
            Self::Text => "<text template>",
            Self::TypeOptional => "<optional type>",
            Self::TypeBind => "<bind type>",
            Self::TypeList => "<list type>",
            Self::TypeMap => "<map type>",
            Self::TypeRecord => "<record type>",
            Self::TypeSymbols => "<symbol type>",
            Self::Declarations => "<declarations>",
            Self::InferredType => "<inferred type>",
            Self::InitialValue => "<value>",
            Self::Call => "<call>",
            Self::Lambda => "<lambda>",
            Self::IndexedLambda => "<lambda with index>",
            Self::Read => "<read>",
            Self::ReadExpression => "<expression receiver>",
            Self::Unary(UnaryOp::Minus) => "<negate>",
            Self::Unary(UnaryOp::Not) => "<not>",
            Self::Binary(operator) => match operator {
                BinaryOp::Add => "<+>",
                BinaryOp::Sub => "<->",
                BinaryOp::Mul => "<*>",
                BinaryOp::Div => "</>",
                BinaryOp::Eq => "<==>",
                BinaryOp::Ne => "<!=>",
                BinaryOp::Lt => "<<>",
                BinaryOp::Le => "<<=>",
                BinaryOp::Gt => "<>>",
                BinaryOp::Ge => "<>=>",
                BinaryOp::In => "<in>",
                BinaryOp::NotIn => "<not in>",
                BinaryOp::And => "<and>",
                BinaryOp::Or => "<or>",
                BinaryOp::Coalesce => "<??>",
            },
            Self::Conditional => "<conditional>",
            Self::If => "<if>",
            Self::Match => "<match>",
            Self::TupleMatch => "<tuple match>",
            Self::GuardMatch => "<guard match>",
            Self::Invoke => "<invoke>",
            Self::Reload => "<reload>",
            Self::Let => "<let>",
            Self::Emit => "<emit>",
            Self::ThingId => "<thing id>",
            Self::Pattern(MatchPatternForm::Alternatives) => "<alternative patterns>",
            Self::Pattern(MatchPatternForm::Tuple) => "<tuple pattern>",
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
    lvalue: bool,
    scalar: bool,
    write_rhs: bool,
    // Contextual shapes for an operand whose type is inferred by the
    // operator. These suggest containers; the checker decides validity.
    hints: Vec<Type>,
    functions: Vec<(Type, Type)>,
    // 01 action grammar requires a record literal at this position.
    record_only: bool,
    input_formats: Vec<crate::value::TextFormat>,
    result_hints: Vec<Type>,
}

#[derive(Debug, Clone, PartialEq)]
enum Part {
    Shapes(shapes::Shapes),
    SymbolName(Hole),
    OpenRecord(Box<open_records::OpenRecord>),
    Repeat(Box<repeats::Repeat>),
    Index { target: Box<Part>, index: Box<Part>, context: Hole },
    Text { item: Hole, items: Vec<Part>, closed: bool, context: Hole },
    Key(Box<key::Key>),
    Declarations(Box<declarations::Declarations>),
    Control(Box<Control>),
    Effects(Box<effects::Effects>),
    CallTarget(Hole),
    Call { target: Callable, arguments: Vec<Part>, closed: bool, context: Hole },
    Lambda { parameters: Vec<(Rc<str>, Type)>, body: Box<Part> },
    Hole(Hole),
    Value(Value),
    Read { path: Option<Value>, context: Hole },
    ReadReceiver { receiver: Box<Part>, context: Hole },
    ThingId { id: Box<Part>, context: Hole },
    Unary { operator: UnaryOp, operand: Box<Part>, context: Hole },
    Binary { operator: BinaryOp, left: Box<Part>, right: Box<Part>, context: Hole },
    ActionTarget(ActionForm),
    Action { form: ActionForm, target: Value, operand: Box<Part> },
    Conditional { condition: Box<Part>, then: Box<Part>, otherwise: Box<Part> },
    List { item: Hole, items: Vec<Part>, closed: bool },
    Record { fields: Rc<[Field]>, context: Hole, entries: Vec<(Rc<str>, Part)>, closed: bool },
}

impl Part {
    fn any_child_mut(&mut self, visit: &mut dyn FnMut(&mut Part) -> bool) -> bool {
        match self {
            Self::OpenRecord(record) => record.any_part_mut(visit),
            Self::Repeat(repeat) => repeat.any_part_mut(visit),
            Self::Key(key) => key.arguments_mut().iter_mut().any(visit),
            Self::Declarations(declarations) => declarations.expression_mut().is_some_and(visit),
            Self::Effects(effects) => effects.expression_mut().is_some_and(visit),
            Self::Control(control) => control.any_part_mut(visit),
            Self::Lambda { body, .. }
            | Self::ReadReceiver { receiver: body, .. }
            | Self::Action { operand: body, .. }
            | Self::Unary { operand: body, .. }
            | Self::ThingId { id: body, .. } => visit(body),
            Self::Binary { left, right, .. } => visit(left) || visit(right),
            Self::Index { target, index, .. } => visit(target) || visit(index),
            Self::Conditional { condition, then, otherwise } => {
                visit(condition) || visit(then) || visit(otherwise)
            }
            Self::Call { arguments, .. }
            | Self::List { items: arguments, .. }
            | Self::Text { items: arguments, .. } => arguments.iter_mut().any(visit),
            Self::Record { entries, .. } => entries.iter_mut().any(|(_, part)| visit(part)),
            Self::Shapes(_)
            | Self::SymbolName(_)
            | Self::Hole(_)
            | Self::Value(_)
            | Self::Read { .. }
            | Self::CallTarget(_)
            | Self::ActionTarget(_) => false,
        }
    }

    fn complete(&self) -> bool {
        match self {
            Self::OpenRecord(record) => record.complete(),
            Self::Repeat(repeat) => repeat.complete(),
            Self::Index { target, index, .. } => target.complete() && index.complete(),
            Self::Text { items, closed, .. } => *closed && items.iter().all(Self::complete),
            Self::Key(key) => key.complete(),
            Self::Declarations(declarations) => declarations.complete(),
            Self::Control(control) => control.complete(),
            Self::Effects(effects) => effects.complete(),
            Self::Shapes(_)
            | Self::SymbolName(_)
            | Self::Hole(_)
            | Self::ActionTarget(_)
            | Self::Read { .. }
            | Self::ReadReceiver { .. }
            | Self::ThingId { .. }
            | Self::CallTarget(_) => false,
            Self::Lambda { body, .. } => body.complete(),
            Self::Call { arguments, closed, .. } => *closed && arguments.iter().all(Self::complete),
            Self::Action { operand, .. } | Self::Unary { operand, .. } => operand.complete(),
            Self::Binary { left, right, .. } => left.complete() && right.complete(),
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
            Self::OpenRecord(record) => {
                record.expression().and_then(Self::active).or_else(|| (!record.complete()).then_some(self))
            }
            Self::Repeat(repeat) => {
                repeat.expression().and_then(Self::active).or_else(|| (!repeat.complete()).then_some(self))
            }
            Self::Index { target, index, .. } => target.active().or_else(|| index.active()),
            Self::Text { items, closed, .. } => {
                items.iter().find_map(Self::active).or_else(|| (!closed).then_some(self))
            }
            Self::Key(key) => key.active().or_else(|| (!key.complete()).then_some(self)),
            Self::Declarations(declarations) => declarations
                .expression()
                .and_then(Self::active)
                .or_else(|| (!declarations.complete()).then_some(self)),
            Self::Control(control) => control.active().or_else(|| (!control.complete()).then_some(self)),
            Self::Effects(effects) => {
                effects.expression().and_then(Self::active).or_else(|| (!effects.complete()).then_some(self))
            }
            Self::Shapes(_)
            | Self::SymbolName(_)
            | Self::Hole(_)
            | Self::ActionTarget(_)
            | Self::Read { .. }
            | Self::CallTarget(_) => Some(self),
            Self::ThingId { id, .. } => id.active().or(Some(self)),
            Self::ReadReceiver { receiver, .. } => receiver.active().or(Some(self)),
            Self::Lambda { body, .. } => body.active(),
            Self::Call { arguments, closed, .. } => {
                arguments.iter().find_map(Self::active).or_else(|| (!closed).then_some(self))
            }
            Self::Action { operand, .. } | Self::Unary { operand, .. } => operand.active(),
            Self::Binary { left, right, .. } => left.active().or_else(|| right.active()),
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
            Self::OpenRecord(record) => !record.complete() && record.expression().is_none(),
            Self::Repeat(repeat) => !repeat.complete() && repeat.expression().is_none(),
            Self::Text { items, closed, .. } => !closed && items.iter().all(Self::complete),
            Self::Declarations(declarations) => {
                !declarations.complete() && declarations.expression().is_none()
            }
            Self::Key(key) => key.question(),
            Self::Control(control) => control.question(),
            Self::Effects(effects) => !effects.complete() && effects.expression().is_none(),
            Self::ThingId { id, .. } => id.complete(),
            Self::Call { arguments, closed, .. } => !closed && arguments.iter().all(Self::complete),
            Self::List { items, closed, .. } => !closed && items.iter().all(Self::complete),
            Self::Record { entries, closed, .. } => !closed && entries.iter().all(|(_, p)| p.complete()),
            _ => false,
        };
        if container {
            return Some(self);
        }
        match self {
            Self::OpenRecord(record) => record.expression_mut().and_then(Self::active_mut),
            Self::Repeat(repeat) => repeat.expression_mut().and_then(Self::active_mut),
            Self::Index { target, index, .. } => {
                if !target.complete() {
                    target.active_mut()
                } else {
                    index.active_mut()
                }
            }
            Self::Text { items, .. } => items.iter_mut().find(|p| !p.complete()).and_then(Self::active_mut),
            Self::Key(key) => key.active_mut(),
            Self::Declarations(declarations) => declarations.expression_mut().and_then(Self::active_mut),
            Self::Control(control) => control.active_mut(),
            Self::Effects(effects) => effects.expression_mut().and_then(Self::active_mut),
            Self::Shapes(_)
            | Self::SymbolName(_)
            | Self::Hole(_)
            | Self::ActionTarget(_)
            | Self::Read { .. }
            | Self::CallTarget(_) => Some(self),
            Self::ThingId { id, .. } => id.active_mut(),
            Self::Lambda { body, .. } => body.active_mut(),
            Self::ReadReceiver { receiver, .. } => receiver.active_mut(),
            Self::Call { arguments, .. } => {
                arguments.iter_mut().find(|p| !p.complete()).and_then(Self::active_mut)
            }
            Self::Action { operand, .. } | Self::Unary { operand, .. } => operand.active_mut(),
            Self::Binary { left, right, .. } => {
                if !left.complete() {
                    left.active_mut()
                } else {
                    right.active_mut()
                }
            }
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
            Self::OpenRecord(record) => record.value(),
            Self::Repeat(repeat) => repeat.value(),
            Self::Index { target, index, .. } => {
                expr(Node::Index { target: target.value(), index: index.value() })
            }
            Self::Text { items, .. } => expr(Node::Text { parts: items.iter().map(Self::value).collect() }),
            Self::Key(key) => key.value(),
            Self::Declarations(declarations) => declarations.value(),
            Self::Control(control) => control.value(),
            Self::Effects(effects) => effects.value(),
            Self::Shapes(_) | Self::SymbolName(_) | Self::Hole(_) | Self::CallTarget(_) => hole(),
            Self::Call { target, arguments, .. } => target.value(arguments.iter().map(Self::value).collect()),
            Self::Lambda { parameters, body } => expr(Node::Lambda {
                params: parameters.iter().map(|(name, _)| name.clone()).collect(),
                body: body.value(),
            }),
            Self::Value(value) => value.clone(),
            Self::Read { .. } | Self::ReadReceiver { .. } => hole(),
            Self::ThingId { id, .. } => expr(Node::ThingId { id: id.value() }),
            Self::Unary { operator, operand, .. } => {
                expr(Node::Unary { operator: *operator, operand: operand.value() })
            }
            Self::Binary { operator, left, right, .. } => {
                expr(Node::Binary { operator: *operator, left: left.value(), right: right.value() })
            }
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
    key: bool,
    line: LineRef,
    baseline: Rc<Package>,
    resources: Rc<crate::syntax::folder::Resources>,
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
    /// when the draft is complete. A lambda-only argument has no ordinary
    /// value type until its body is opened.
    pub fn expected_type(&self) -> Option<&Type> {
        match self.state.root.active()? {
            Part::Hole(Hole { ty: Type::Never, .. }) => None,
            Part::SymbolName(hole)
            | Part::Hole(hole)
            | Part::Read { context: hole, .. }
            | Part::ThingId { context: hole, .. }
            | Part::CallTarget(hole) => Some(&hole.ty),
            Part::Control(control) => match &**control {
                Control::Pattern { context, tuple: None, .. } => Some(&context.ty),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn is_test(&self) -> bool {
        if let Some(Part::Control(control)) = self.state.root.active() {
            return matches!(&**control, Control::Pattern { context: Hole { test: true, .. }, .. });
        }
        matches!(
            self.state.root.active(),
            Some(
                Part::Hole(Hole { test: true, .. })
                    | Part::Read { context: Hole { test: true, .. }, .. }
                    | Part::ThingId { context: Hole { test: true, .. }, .. }
            )
        )
    }
}

impl Editor {
    pub fn begin_value(&self, line: &LineRef) -> Result<ValueDraft, Rejection> {
        let thing = super::tree::thing(self.document(), &line.thing)
            .ok_or_else(|| Rejection::new("The draft's thing does not exist."))?;
        let declaration = declarations::Kind::of(&line.key);
        let (ty, constant, lvalue) = if declaration.is_some() || line.key == "structure.each" {
            (Type::Any, false, false)
        } else if line.is_argument() {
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
            (ty, false, parameter.bind)
        } else if crate::schema::handler_for_key(&line.key).is_some() {
            (Type::Action, false, false)
        } else {
            let (entry, _) = facet::property_entry(&line.key)
                .ok_or_else(|| Rejection::new("This line needs a later value-builder form."))?;
            let ty = crate::check::property_type(entry)
                .ok_or_else(|| Rejection::new("The property has no value type."))?;
            let ty = if entry.is_static { ty } else { Type::optional(ty) };
            (ty, entry.is_static, false)
        };
        Ok(ValueDraft {
            state: Rc::new(DraftState {
                key: false,
                line: line.clone(),
                baseline: Rc::new(self.document().clone()),
                resources: self.resources.clone(),
                reads: if constant {
                    Vec::new()
                } else {
                    crate::check::with_editor_context(self.document(), |context| {
                        crate::check::editor_reads_for(
                            context,
                            &line.thing.identity(),
                            Some(&line.key),
                            &EditorScope::default(),
                        )
                    })
                },
                root_candidates: facet::candidates(self, line),
                root: declaration.map_or_else(
                    || {
                        let context = Hole {
                            ty,
                            constant,
                            test: false,
                            whole: true,
                            action_item: false,
                            lvalue,
                            scalar: false,
                            write_rhs: false,
                            hints: Vec::new(),
                            functions: Vec::new(),
                            record_only: false,
                            input_formats: Vec::new(),
                            result_hints: Vec::new(),
                        };
                        if line.key == "structure.each" {
                            Part::Repeat(Box::new(repeats::Repeat::new(self.document(), line, context)))
                        } else {
                            Part::Hole(context)
                        }
                    },
                    |kind| Part::Declarations(Box::new(declarations::Declarations::new(kind))),
                ),
            }),
        })
    }

    pub fn choose_value(&self, draft: &ValueDraft, pick: &Pick) -> Result<ValueDraft, Rejection> {
        self.check_draft(draft)?;
        crate::check::with_editor_context(self.document(), |types| {
            if !offered_pick(self, draft, types, pick) {
                return Err(Rejection::new("The choice is not offered for this part of the draft."));
            }
            if matches!(pick, Pick::Input(_)) {
                return Err(Rejection::new("Complete the literal input with its typed value."));
            }
            let mut next = draft.clone();
            apply_pick(&mut Rc::make_mut(&mut next.state).root, pick, types, draft)?;
            Ok(next)
        })
    }

    pub fn complete_value_input(
        &self,
        draft: &ValueDraft,
        input: &Input,
        text: &str,
    ) -> Result<ValueDraft, Rejection> {
        self.check_draft(draft)?;
        crate::check::with_editor_context(self.document(), |types| {
            if !offered_pick(self, draft, types, &Pick::Input(input.clone())) {
                return Err(Rejection::new("The input is not offered for this part of the draft."));
            }
            let pick = input.read(text)?;
            let mut next = draft.clone();
            apply_pick(&mut Rc::make_mut(&mut next.state).root, &pick, types, draft)?;
            if !accepted(self, draft, &next, types, &pick) {
                return Err(Rejection::new("The literal does not fit the draft."));
            }
            Ok(next)
        })
    }

    pub fn finish_value(&self, draft: &ValueDraft) -> Result<Command, Rejection> {
        self.check_draft(draft)?;
        if draft.state.key {
            return Err(Rejection::new("Finish a key draft with finish_key."));
        }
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
        if self.document() != draft.state.baseline.as_ref() || self.resources != draft.state.resources {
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
fn alternatives(ty: &Type, types: &EditorContext<'_>, seen: &mut Vec<TypeName>, out: &mut Vec<Type>) {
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

fn structural(ty: &Type, types: &EditorContext<'_>) -> Vec<Type> {
    let mut out = Vec::new();
    alternatives(ty, types, &mut Vec::new(), &mut out);
    out
}

fn form_part(form: ValueForm, hole: &Hole, types: &EditorContext<'_>) -> Option<Part> {
    if hole.record_only && form != ValueForm::Record {
        return None;
    }
    if hole.scalar {
        return None;
    }
    if hole.ty == Type::Never || hole.lvalue && !matches!(form, ValueForm::Read | ValueForm::Index) {
        return None;
    }
    if let Some(part) = effects::form(form, hole) {
        return Some(part);
    }
    if let Some(part) = control::form(form, hole) {
        return Some(part);
    }
    if matches!(form, ValueForm::Record | ValueForm::List)
        && !hole.test
        && let Some(shapes) = shapes::Shapes::new(form, hole, types)
    {
        return Some(Part::Shapes(shapes));
    }
    let child =
        Hole { record_only: false, whole: false, write_rhs: false, functions: Vec::new(), ..hole.clone() };
    match form {
        ValueForm::Symbol
            if !hole.test
                && structural(&hole.ty, types).iter().any(|ty| matches!(ty, Type::Symbol | Type::Any)) =>
        {
            Some(Part::SymbolName(child.clone()))
        }
        ValueForm::Index if !hole.constant && hole.ty != Type::Action => Some(Part::Index {
            target: Box::new(Part::Hole(Hole {
                ty: Type::Any,
                test: false,
                hints: vec![Type::list(Type::Any), Type::Map(Box::new(Type::Any))],
                ..child.clone()
            })),
            index: Box::new(Part::Hole(Hole {
                ty: Type::Never,
                lvalue: false,
                test: false,
                ..child.clone()
            })),
            context: child.clone(),
        }),
        ValueForm::Text if !hole.constant && !hole.lvalue && assignable(&Type::Text, &hole.ty, types) => {
            Some(Part::Text {
                item: Hole { ty: crate::check::editor_interpolation_type(), test: false, ..child.clone() },
                items: Vec::new(),
                closed: false,
                context: child.clone(),
            })
        }
        ValueForm::Call
            if (!hole.constant || !hole.whole) && hole.ty != Type::Action && hole.functions.is_empty() =>
        {
            Some(Part::CallTarget(child.clone()))
        }
        ValueForm::Unary(operator) if !hole.constant && hole.ty != Type::Action => {
            if operator == UnaryOp::Not && !assignable(&Type::Boolean, &hole.ty, types) {
                return None;
            }
            Some(Part::Unary {
                operator,
                context: child.clone(),
                operand: Box::new(Part::Hole(Hole {
                    ty: if operator == UnaryOp::Not { Type::Boolean } else { Type::Any },
                    test: false,
                    hints: context_hints(hole),
                    ..child
                })),
            })
        }
        ValueForm::Binary(operator) if !hole.constant && hole.ty != Type::Action => {
            let boolean = operator.is_comparison() || matches!(operator, BinaryOp::And | BinaryOp::Or);
            if boolean && !assignable(&Type::Boolean, &hole.ty, types) {
                return None;
            }
            let operand = Hole {
                ty: if matches!(operator, BinaryOp::And | BinaryOp::Or) { Type::Boolean } else { Type::Any },
                test: false,
                hints: context_hints(hole),
                ..child.clone()
            };
            Some(Part::Binary {
                operator,
                left: Box::new(Part::Hole(operand.clone())),
                right: Box::new(Part::Hole(operand)),
                context: child,
            })
        }
        ValueForm::Read if !hole.constant && hole.ty != Type::Action => {
            Some(Part::Read { path: None, context: child.clone() })
        }
        ValueForm::ThingId
            if !hole.constant
                && !hole.lvalue
                && hole.functions.is_empty()
                && assignable(&Type::optional(Type::Thing), &hole.ty, types) =>
        {
            Some(thing_id_part(child.clone()))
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
                lvalue: false,
                scalar: false,
                write_rhs: false,
                hints: Vec::new(),
                functions: Vec::new(),
                record_only: false,
                input_formats: Vec::new(),
                result_hints: Vec::new(),
            })),
            then: Box::new(Part::Hole(child.clone())),
            otherwise: Box::new(Part::Hole(child)),
        }),
        ValueForm::List if !hole.test && hole.ty == Type::Any => Some(Part::List {
            item: Hole { ty: Type::Any, hints: Vec::new(), ..child.clone() },
            items: Vec::new(),
            closed: false,
        }),
        ValueForm::Record if !hole.test && hole.ty == Type::Any => {
            Some(Part::OpenRecord(Box::new(open_records::OpenRecord::new(child.clone(), Type::Any, false))))
        }
        ValueForm::List if !hole.test => hole_shapes(hole, types).into_iter().find_map(|ty| {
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
        ValueForm::Record if !hole.test => hole_shapes(hole, types).into_iter().find_map(|ty| match ty {
            Type::Record(fields) => {
                Some(Part::Record { fields, context: child.clone(), entries: Vec::new(), closed: false })
            }
            Type::Map(item) => {
                Some(Part::OpenRecord(Box::new(open_records::OpenRecord::new(child.clone(), *item, true))))
            }
            _ => None,
        }),
        _ => None,
    }
}

fn apply_pick(
    root: &mut Part,
    pick: &Pick,
    types: &EditorContext<'_>,
    draft: &ValueDraft,
) -> Result<(), Rejection> {
    let scope = active_scope(root, draft);
    let part = root.active_mut().ok_or_else(|| Rejection::new("The draft is already complete."))?;
    match (&mut *part, pick) {
        (Part::SymbolName(_), Pick::Name(name)) => *part = Part::Value(symbols::literal(name)?),
        (Part::OpenRecord(record), pick) => record.apply(pick)?,
        (Part::Repeat(repeat), pick) => repeat.apply(draft, pick)?,
        (Part::Key(key), pick) => key::apply(key, pick)?,
        (Part::Declarations(declarations), pick) => declarations.apply(draft, types, pick)?,
        (Part::Control(control), pick) => control::apply(control, pick, draft, types, &scope)?,
        (Part::Effects(effects), pick) => effects.apply(draft, types, &scope, pick)?,
        (
            Part::CallTarget(context) | Part::Read { context, .. } | Part::ThingId { context, .. },
            Pick::Call(target),
        ) => {
            *part = Part::Call {
                target: target.clone(),
                arguments: Vec::new(),
                closed: false,
                context: context.clone(),
            };
        }
        (Part::Hole(hole), Pick::Form(ValueForm::Lambda | ValueForm::IndexedLambda)) => {
            *part =
                lambda_part(draft, hole, types, &scope, matches!(pick, Pick::Form(ValueForm::IndexedLambda)))
                    .ok_or_else(|| Rejection::new("This argument does not take a lambda."))?;
        }
        (Part::Call { target, arguments, context, closed: false }, Pick::AddItem) => {
            let params = parameters(
                draft,
                types,
                &scope,
                target,
                &arguments.iter().map(Part::value).collect::<Vec<_>>(),
            );
            let hole = argument_hole(&params, context)
                .ok_or_else(|| Rejection::new("The call takes no further argument."))?;
            arguments.push(Part::Hole(hole));
        }
        (Part::Call { target, arguments, closed, .. }, Pick::Finish) => {
            let args: Vec<Value> = arguments.iter().map(Part::value).collect();
            if !parameters(draft, types, &scope, target, &args).finish {
                return Err(Rejection::new("The call needs more arguments."));
            }
            *closed = true;
        }
        (Part::ActionTarget(form), Pick::Value(target)) => {
            let available = scoped_reads(draft, types, &scope);
            let read = available
                .iter()
                .find(|read| read.value == *target)
                .ok_or_else(|| Rejection::new("The target is not available in this scope."))?;
            *part = action_target(*form, read, types)
                .ok_or_else(|| Rejection::new("The action does not accept this target type."))?;
        }
        (Part::Shapes(shapes), Pick::Field(name)) => *part = shapes.select(name, types)?,
        (Part::Read { path, .. }, Pick::Read(value)) => *path = Some(value.clone()),
        (Part::Read { path: Some(path), context }, Pick::Name(name)) => {
            if !crate::syntax::lexer::is_name(name) {
                return Err(Rejection::new("The member needs a name."));
            }
            let value = expr(Node::Member { target: path.clone(), name: name.as_str().into() });
            let read = crate::check::editor_infer(
                types,
                &draft.state.line.thing.identity(),
                &draft.state.line.key,
                &scope,
                &value,
            );
            if read.is_some_and(|read| fits_read(&read, context, types, draft, &scope)) {
                *part = Part::Value(value);
            } else {
                *path = value;
            }
        }
        (Part::Read { path: None, context }, Pick::Form(ValueForm::ReadExpression)) => {
            *part = Part::ReadReceiver {
                receiver: Box::new(Part::Hole(Hole {
                    ty: Type::Any,
                    test: false,
                    whole: false,
                    scalar: false,
                    write_rhs: false,
                    hints: Vec::new(),
                    functions: Vec::new(),
                    input_formats: Vec::new(),
                    result_hints: if context.lvalue { Vec::new() } else { vec![context.ty.clone()] },
                    ..context.clone()
                })),
                context: context.clone(),
            };
        }
        (Part::Read { path: None, context }, Pick::Form(ValueForm::ThingId)) => {
            *part = thing_id_part(context.clone());
        }
        (Part::ThingId { context, .. }, Pick::Read(value)) => {
            *part = Part::Read { path: Some(value.clone()), context: context.clone() };
        }
        (Part::Read { .. } | Part::ThingId { .. }, Pick::Value(value)) => *part = Part::Value(value.clone()),
        (Part::Hole(_), Pick::Value(value)) => *part = Part::Value(value.clone()),
        (Part::Hole(hole), Pick::Form(form)) => {
            *part = form_part(*form, hole, types)
                .ok_or_else(|| Rejection::new("The form cannot fill this hole."))?;
        }
        (
            Part::Text { item, items, closed: false, .. } | Part::List { item, items, closed: false },
            Pick::AddItem,
        ) => {
            items.push(Part::Hole(item.clone()));
        }
        (Part::Text { closed, .. }, Pick::Finish) => *closed = true,
        (Part::Record { fields, context, entries, closed: false }, Pick::Field(name)) => {
            let field = fields
                .iter()
                .find(|field| &*field.name == name)
                .filter(|field| !entries.iter().any(|(name, _)| name == &field.name))
                .ok_or_else(|| Rejection::new("The record field is unavailable."))?;
            entries.push((field.name.clone(), Part::Hole(Hole { ty: field.ty.clone(), ..context.clone() })));
        }
        (Part::List { closed, .. }, Pick::Finish) => *closed = true,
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
    refresh_operands(root, draft, types, &initial_scope(draft));
    Ok(())
}

fn literals(draft: &ValueDraft, hole: &Hole, types: &EditorContext<'_>) -> Vec<Candidate> {
    if hole.record_only || hole.lvalue {
        return Vec::new();
    }
    if hole.ty == Type::Action {
        return Vec::new();
    }
    let mut candidates = if hole.ty == Type::Any {
        [
            Type::Boolean,
            Type::Number,
            Type::Length,
            Type::Duration,
            Type::Angle,
            Type::Text,
            Type::Color,
            Type::Flex,
        ]
        .iter()
        .chain(hole.hints.iter())
        .flat_map(|ty| {
            facet::typed_candidates(
                &draft.state.baseline,
                &draft.state.resources,
                &draft.state.line.key,
                ty,
                types,
            )
        })
        .collect()
    } else if hole.whole {
        draft.state.root_candidates.clone()
    } else {
        facet::typed_candidates(
            &draft.state.baseline,
            &draft.state.resources,
            &draft.state.line.key,
            &hole.ty,
            types,
        )
    };
    if !hole.whole && assignable(&Type::None, &hole.ty, types) {
        candidates.push(Candidate::Value(Value::None));
    }
    if !hole.whole {
        for candidate in &mut candidates {
            if let Candidate::Input(input) = candidate {
                input.key.clear();
            }
        }
    }
    candidates
}

fn reads(draft: &ValueDraft, hole: &Hole, types: &EditorContext<'_>, guards: &EditorScope) -> Vec<Value> {
    if hole.record_only || hole.constant || hole.scalar || hole.ty == Type::Action {
        return Vec::new();
    }
    let mut out = Vec::new();
    for read in crate::check::editor_reads_for(
        types,
        &draft.state.line.thing.identity(),
        Some(&draft.state.line.key),
        guards,
    ) {
        if fits_read(&read, hole, types, draft, guards) {
            out.push(read.value.clone());
            if hole.test {
                out.push(expr(Node::Unary { operator: UnaryOp::Not, operand: read.value.clone() }));
            }
        }
    }
    out
}

fn choices(draft: &ValueDraft, types: &EditorContext<'_>) -> Vec<Choice> {
    let mut out = Vec::new();
    let guards = active_scope(&draft.state.root, draft);
    let value_key = if matches!(draft.state.root.active(), Some(Part::Hole(Hole { whole: true, .. }))) {
        draft.state.line.key.as_str()
    } else {
        ""
    };
    match draft.state.root.active() {
        Some(Part::Shapes(shapes)) => out.extend(shapes.choices()),
        Some(Part::SymbolName(_)) => out.extend(symbols::choices(draft)),
        Some(Part::OpenRecord(record)) => out.extend(record.choices(types)),
        Some(Part::Repeat(repeat)) => out.extend(repeat.choices(draft)),
        Some(Part::Key(key)) => out.extend(key::choices(draft, key, types)),
        Some(Part::Declarations(declarations)) => out.extend(declarations.choices(draft, types)),
        Some(Part::Hole(hole)) => {
            if !hole.functions.is_empty() {
                for form in [ValueForm::Lambda, ValueForm::IndexedLambda] {
                    out.push(Choice { label: form.label().to_string(), pick: Pick::Form(form) });
                }
            }
            for candidate in literals(draft, hole, types) {
                out.push(match candidate {
                    Candidate::Value(value) => value_choice(value_key, value),
                    Candidate::Input(input) => Choice { label: input.kind.label(), pick: Pick::Input(input) },
                });
            }
            out.extend(
                reads(draft, hole, types, &guards).into_iter().map(|value| value_choice(value_key, value)),
            );
            for form in [
                ValueForm::Symbol,
                ValueForm::Read,
                ValueForm::Call,
                ValueForm::Conditional,
                ValueForm::List,
                ValueForm::Record,
                ValueForm::If,
                ValueForm::Match,
                ValueForm::TupleMatch,
                ValueForm::GuardMatch,
                ValueForm::Invoke,
                ValueForm::Reload,
                ValueForm::Index,
                ValueForm::Text,
                ValueForm::Let,
                ValueForm::Emit,
                ValueForm::ThingId,
            ]
            .into_iter()
            .chain(operator_forms())
            .chain(ActionForm::ALL.map(ValueForm::Action))
            {
                if form_part(form, hole, types).is_some() {
                    out.push(Choice { label: form.label().to_string(), pick: Pick::Form(form) });
                }
            }
        }
        Some(Part::CallTarget(context)) => {
            out.extend(crate::schema::functions().map(|entry| Choice {
                label: entry.name().to_string(),
                pick: Pick::Call(Callable::Function(entry.name().to_string())),
            }));
            let _ = context;
        }
        Some(Part::Control(control)) => out.extend(control::choices(draft, control, types, &guards)),
        Some(Part::Effects(effects)) => out.extend(effects.choices(draft, types, &guards)),
        Some(Part::Call { .. }) => {
            out.push(Choice { label: "add item".to_string(), pick: Pick::AddItem });
            out.push(Choice { label: "finish".to_string(), pick: Pick::Finish });
        }
        Some(Part::Read { path, context }) => {
            append_read_choices(&mut out, draft, types, path.as_ref(), context, value_key, &guards);
            if path.is_none() {
                out.push(Choice {
                    label: ValueForm::ReadExpression.label().into(),
                    pick: Pick::Form(ValueForm::ReadExpression),
                });
            }
            if path.is_none() && !context.lvalue {
                out.push(Choice {
                    label: ValueForm::ThingId.label().into(),
                    pick: Pick::Form(ValueForm::ThingId),
                });
            }
        }
        Some(Part::ThingId { id, context }) => {
            let value = expr(Node::ThingId { id: id.value() });
            let line = &draft.state.line;
            if crate::check::editor_infer(types, &line.thing.identity(), &line.key, &guards, &value)
                .is_some_and(|read| fits_read(&read, context, types, draft, &guards))
            {
                out.push(value_choice(&line.key, value.clone()));
            }
            append_read_choices(&mut out, draft, types, Some(&value), context, value_key, &guards);
        }
        Some(Part::ActionTarget(form)) => {
            out.extend(
                scoped_reads(draft, types, &guards)
                    .iter()
                    .filter(|read| form.operand(&read.ty, types).is_some())
                    .map(|read| value_choice(value_key, read.value.clone())),
            );
        }
        Some(Part::Text { .. } | Part::List { .. }) => {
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
    crate::check::with_editor_context(editor.document(), |types| {
        offered_choices(editor, draft, types, choices(draft, types), Want::All)
    })
}

fn offered_pick(editor: &Editor, draft: &ValueDraft, types: &EditorContext<'_>, pick: &Pick) -> bool {
    let candidates = choices(draft, types).into_iter().filter(|c| &c.pick == pick).collect();
    !offered_choices(editor, draft, types, candidates, Want::Any).is_empty()
}

fn offered_choices(
    editor: &Editor,
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    choices: Vec<Choice>,
    want: Want,
) -> Vec<Choice> {
    let line = &draft.state.line;
    if !crate::check::editor_line_allowed(types, &line.thing.identity(), &line.key) {
        return Vec::new();
    }
    let mut out = Vec::new();
    for choice in choices {
        let possible = pick_viable(editor, draft, types, &choice.pick);
        if possible && !out.iter().any(|old: &Choice| old.pick == choice.pick) {
            out.push(choice);
            if want == Want::Any {
                break;
            }
        }
    }
    out
}

/// Whether applying `pick` leaves a draft worth offering. A free input or a
/// name is asked with its sample values.
fn pick_viable(editor: &Editor, draft: &ValueDraft, types: &EditorContext<'_>, pick: &Pick) -> bool {
    let apply = |pick: &Pick| {
        let mut next = draft.clone();
        apply_pick(&mut Rc::make_mut(&mut next.state).root, pick, types, draft).is_ok().then_some(next)
    };
    match pick {
        Pick::Input(input) if input.kind == super::InputKind::Name => {
            let picks = match draft.state.root.active() {
                Some(Part::SymbolName(context)) => {
                    symbols::name_samples(draft, context, types).into_iter().map(Pick::Name).collect()
                }
                Some(Part::Declarations(declarations)) => vec![declarations.name_sample(draft)],
                Some(Part::Repeat(repeat)) => vec![repeat.name_sample(draft)],
                Some(Part::OpenRecord(record)) => record.name_samples(types),
                Some(Part::Read { path: Some(_), .. }) => vec![Pick::Name("field-1".into())],
                Some(Part::Effects(effects)) => {
                    let Some(pick) = effects.name_sample(draft) else { return false };
                    vec![pick]
                }
                _ => return false,
            };
            picks
                .iter()
                .any(|pick| apply(pick).is_some_and(|next| accepted(editor, draft, &next, types, pick)))
        }
        Pick::Input(input) => input_samples(draft, input, None, types).into_iter().any(|value| {
            let pick = Pick::Value(value);
            apply(&pick).is_some_and(|next| accepted(editor, draft, &next, types, &pick))
        }),
        pick => apply(pick).is_some_and(|next| accepted(editor, draft, &next, types, pick)),
    }
}

/// Whether a draft stays worth offering after a pick. A finished draft is
/// judged exactly like the command it would write; an unfinished one needs
/// a next question. Dead ends are measured, not searched away (08 §8.6
/// item 4): only a finished and globally valid value is ever written.
fn viable(editor: &Editor, before: &ValueDraft, draft: &ValueDraft, types: &EditorContext<'_>) -> bool {
    viable_inner(editor, before, draft, types)
}

fn viable_inner(editor: &Editor, before: &ValueDraft, draft: &ValueDraft, types: &EditorContext<'_>) -> bool {
    if draft.is_complete() {
        return if draft.state.key {
            key::finished(editor, draft)
        } else {
            editor.finish_value(draft).is_ok()
        };
    }
    // A naming question is answered by a finite set of names: a draft that
    // waits for one is viable only when some name finishes it well.
    if let Some(Part::SymbolName(context)) = draft.state.root.active() {
        return symbols::name_samples(draft, context, types).into_iter().any(|name| {
            let mut next = draft.clone();
            apply_pick(&mut Rc::make_mut(&mut next.state).root, &Pick::Name(name), types, draft).is_ok()
                && viable(editor, draft, &next, types)
        });
    }
    // The entries finished so far must be a valid list on their own.
    if let (Part::Declarations(now), Part::Declarations(then)) = (&draft.state.root, &before.state.root)
        && let Some(value) = now.completed()
        && Some(&value) != then.completed().as_ref()
        && !locally_valid(editor, draft, &crate::syntax::normal::normalize_value(&value))
    {
        return false;
    }
    // A call whose written arguments no overload accepts, whose result
    // cannot stand here, or which the checker rejects as it is, has no
    // continuation: more arguments cannot repair any of these.
    if let Some(Part::Call { target, arguments, closed: false, context }) = draft.state.root.active()
        && !call_viable(draft, types, target, arguments, context)
    {
        return false;
    }
    let next = choices(draft, types);
    if next.is_empty() {
        return false;
    }
    // A member path leads on when some member finishes it well or opens a
    // further step.
    if matches!(draft.state.root.active(), Some(Part::Read { path: Some(_), .. })) {
        return next.iter().any(|choice| match &choice.pick {
            Pick::Read(_) | Pick::Form(_) => true,
            pick => pick_viable(editor, draft, types, pick),
        });
    }
    true
}

fn call_viable(
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    target: &Callable,
    arguments: &[Part],
    context: &Hole,
) -> bool {
    let scope = active_scope(&draft.state.root, draft);
    let args: Vec<Value> = arguments.iter().map(Part::value).collect();
    let params = parameters(draft, types, &scope, target, &args);
    if !params.finish && params.next.is_empty() {
        return false;
    }
    if !result_kind_fits(&params, context, types) || context.constant && !params.constant_arguments {
        return false;
    }
    let may_fold = can_fold_result(target, &params);
    let fits = |result: &Type| {
        assignable(result, &context.ty, types)
            || may_fold && *result != Type::None && assignable(&result.non_optional(), &context.ty, types)
            || context.test && result.is_optional()
    };
    if !params.results.iter().any(fits) {
        return false;
    }
    // A call that can take no further argument is final: the checker's
    // verdict on it stands. While another argument can follow, an error
    // that depends on the argument count (`now()` against `now(100ms)`)
    // may still go away.
    let line = &draft.state.line;
    !(params.finish && params.next.is_empty())
        || crate::check::editor_call_valid(
            types,
            &line.thing.identity(),
            &line.key,
            &scope,
            &target.value(args),
        )
}

fn accepted(
    editor: &Editor,
    before: &ValueDraft,
    next: &ValueDraft,
    types: &EditorContext<'_>,
    pick: &Pick,
) -> bool {
    let quick = viable(editor, before, next, types);
    #[cfg(test)]
    if std::env::var_os("DESEN_QUICK_ONLY").is_none() {
        let old = has_completion(editor, next, types);
        assert!(
            !old || quick,
            "the quick check hid {pick:?}, which has a completion: {:?}",
            crate::syntax::format_value("", &next.value(), false)
        );
        if quick && !old && std::env::var_os("DESEN_EXTRAS").is_some() {
            eprintln!("EXTRA {pick:?} => {:?}", crate::syntax::format_value("", &next.value(), false));
        }
    }
    #[cfg(not(test))]
    let _ = pick;
    quick
}

/// Try shallow implicit-call continuations first, then deepen only branches
/// that were deferred. Every depth uses the same checker and offered choices.
#[derive(Clone, Default)]
struct Search {
    types: Vec<Type>,
    implicit_calls: bool,
    call_depth: usize,
    call_limit: usize,
    deferred: Rc<std::cell::Cell<bool>>,
}

impl Search {
    fn fresh(&self) -> Self {
        Self { types: Vec::new(), ..self.clone() }
    }
}

fn has_completion(editor: &Editor, draft: &ValueDraft, types: &EditorContext<'_>) -> bool {
    let mut limit = 0;
    loop {
        let mut search = Search { implicit_calls: limit > 0, call_limit: limit, ..Search::default() };
        let accepted =
            completions(draft, &draft.state.root, types, &initial_scope(draft), &mut search, &mut |value| {
                if draft.state.key {
                    return matches!(value, Value::Text(ref key) if key::valid(editor, draft, key));
                }
                let value = crate::syntax::normal::normalize_value(&value);
                locally_valid(editor, draft, &value)
                    && editor.offered(&Command::Set(draft.state.line.clone(), value))
            });
        if accepted || !search.deferred.get() {
            return accepted;
        }
        limit += 1;
    }
}

/// Whether `name` is already a variable name in the line's definition
/// subtree or in the draft itself (08 §8.7): a new name never reuses one.
fn name_taken(draft: &ValueDraft, name: &str) -> bool {
    let mut taken = super::tree::tree(&draft.state.baseline, &draft.state.line.thing)
        .map(super::names::var_names)
        .unwrap_or_default();
    super::names::var_names_value(&draft.value(), &mut taken);
    taken.contains(name)
}

fn locally_valid(editor: &Editor, draft: &ValueDraft, value: &Value) -> bool {
    let Ok(outcome) = editor.run(&Command::Set(draft.state.line.clone(), value.clone())) else {
        return false;
    };
    let Some(document) = &outcome.document else { return false };
    let errors = super::validity::Errors::of(document);
    !errors.list().iter().any(|diagnostic| super::validity::wrote(&outcome.written, diagnostic))
}

fn result_hint_types(hole: &Hole, types: &EditorContext<'_>) -> Vec<Type> {
    let mut pending = hole.result_hints.clone();
    let mut visited = Vec::new();
    while let Some(hint) = pending.pop() {
        for ty in structural(&hint, types) {
            if matches!(ty, Type::Any | Type::None | Type::Never) || visited.contains(&ty) {
                continue;
            }
            if let Type::List(item) | Type::Map(item) = &ty {
                pending.push((**item).clone());
            }
            visited.push(ty);
        }
    }
    visited
}

/// Visits finite witnesses until the caller accepts one. Recursive named
/// types may use an existing readable value, but cannot invent an infinite
/// required record. Lists can finish or add one witnessing item.
fn completions(
    draft: &ValueDraft,
    part: &Part,
    types: &EditorContext<'_>,
    guards: &EditorScope,
    seen: &mut Search,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    #[cfg(test)]
    WITNESSES.with(|count| count.set(count.get() + 1));
    // A closed expression already contains the exact authored value. Keep
    // the same checker validation without searching its completed operands
    // again while another part of the surrounding draft is still open.
    if part.complete()
        && let Part::Call { context, .. }
        | Part::Text { context, .. }
        | Part::Index { context, .. }
        | Part::Unary { context, .. }
        | Part::Binary { context, .. } = part
    {
        if let Part::Call { target, arguments, .. } = part
            && !parameters(
                draft,
                types,
                guards,
                target,
                &arguments.iter().map(Part::value).collect::<Vec<_>>(),
            )
            .finish
        {
            return false;
        }
        let value = part.value();
        return expression_valid(draft, types, &value, context, guards) && accept(value);
    }
    match part {
        Part::Shapes(shapes) => shapes.complete(draft, part, types, guards, seen, accept),
        Part::SymbolName(context) => {
            symbols::name_samples(draft, context, types).iter().any(|name| accept(Value::symbol(name)))
        }
        Part::OpenRecord(record) => open_records::complete(draft, record, types, guards, seen, accept),
        Part::Repeat(repeat) => repeats::complete_repeat(draft, repeat, types, guards, seen, accept),
        Part::Index { target, index, context } => {
            sequences::complete_index(draft, target, index, context, types, guards, seen, accept)
        }
        Part::Text { item, items, closed, context } => {
            sequences::complete_text(draft, item, items, *closed, context, types, guards, seen, accept)
        }
        Part::Key(key) => key::complete(draft, key, types, guards, seen, accept),
        Part::Declarations(declarations) => {
            declarations::complete(declarations, draft, types, guards, seen, accept)
        }
        Part::Control(control) => control::completions(draft, control, types, guards, seen, accept),
        Part::Effects(effects) => effects::complete(effects, draft, types, guards, seen, accept),
        Part::CallTarget(context) => complete_calls(
            draft,
            context,
            draft.state.root.active() == Some(part),
            types,
            guards,
            seen,
            accept,
        ),
        Part::Call { target, arguments, closed, context } => complete_call(
            draft,
            target,
            arguments,
            *closed,
            context,
            draft.state.root.active() == Some(part),
            types,
            guards,
            seen,
            accept,
        ),
        Part::Lambda { parameters, body } => {
            let mut inner = guards.clone();
            inner.push_locals(parameters);
            completions(draft, body, types, &inner, seen, &mut |body| {
                accept(expr(Node::Lambda {
                    params: parameters.iter().map(|(name, _)| name.clone()).collect(),
                    body,
                }))
            })
        }
        Part::Value(value) => accept(value.clone()),
        Part::Unary { operator, operand, context } => {
            completions(draft, operand, types, guards, seen, &mut |value| {
                let value = expr(Node::Unary { operator: *operator, operand: value });
                expression_valid(draft, types, &value, context, guards) && accept(value)
            })
        }
        Part::Binary { operator, left, right, context } => {
            if (operator.is_comparison() || matches!(operator, BinaryOp::And | BinaryOp::Or))
                && draft.state.root.active() == part.active()
                && !result_fits_with(draft, types, guards, &Type::Any, |_| hole())
            {
                return false;
            }
            let inherited = seen.clone();
            completions(draft, left, types, guards, seen, &mut |left| {
                let mut right = (**right).clone();
                let mut inner = guards.clone();
                if matches!(operator, BinaryOp::And | BinaryOp::Or) {
                    inner.push((left.clone(), *operator == BinaryOp::And));
                }
                if matches!(right, Part::Hole(_)) {
                    let partial =
                        expr(Node::Binary { operator: *operator, left: left.clone(), right: hole() });
                    if !expression_valid(draft, types, &partial, context, guards) {
                        return false;
                    }
                    right = Part::Hole(binary_context(draft, types, *operator, &left, context, guards));
                }
                let witness = witness_part(
                    draft,
                    part,
                    Part::Binary {
                        operator: *operator,
                        left: Box::new(Part::Value(left.clone())),
                        right: Box::new(right.clone()),
                        context: context.clone(),
                    },
                );
                if matches!(right, Part::Hole(_))
                    && witness.state.root.active() == right.active()
                    && !result_fits_with(&witness, types, &inner, &Type::Any, |_| hole())
                {
                    return false;
                }
                completions(&witness, &right, types, &inner, &mut inherited.clone(), &mut |right| {
                    let value = expr(Node::Binary { operator: *operator, left: left.clone(), right });
                    expression_valid(draft, types, &value, context, guards) && accept(value)
                })
            })
        }
        Part::ReadReceiver { receiver, context } => {
            let inherited = seen.clone();
            completions(draft, receiver, types, guards, seen, &mut |value| {
                let read = Part::Read { path: Some(value.clone()), context: context.clone() };
                let witness = witness_part(draft, part, read.clone());
                complete_read(
                    &witness,
                    Some(&value),
                    context,
                    witness.state.root.active() == Some(&read),
                    types,
                    guards,
                    &mut inherited.fresh(),
                    accept,
                )
            })
        }
        Part::Read { path, context } => complete_read(
            draft,
            path.as_ref(),
            context,
            draft.state.root.active() == Some(part),
            types,
            guards,
            &mut seen.fresh(),
            accept,
        ),
        Part::ThingId { id, context } => {
            let inherited = seen.fresh();
            completions(draft, id, types, guards, seen, &mut |id| {
                let value = expr(Node::ThingId { id });
                (expression_valid(draft, types, &value, context, guards) && accept(value.clone()))
                    || complete_read(
                        draft,
                        Some(&value),
                        context,
                        draft.state.root.active() == Some(part),
                        types,
                        guards,
                        &mut inherited.clone(),
                        accept,
                    )
            })
        }
        Part::Hole(hole) if hole.ty == Type::Action => {
            accept(Value::list(Vec::new()))
                || ActionForm::ALL.into_iter().any(|form| {
                    let next = Part::ActionTarget(form);
                    let witness = witness_part(draft, part, next.clone());
                    completions(&witness, &next, types, guards, seen, accept)
                })
                || accept(expr(Node::If {
                    test: Value::Boolean(true),
                    then: Value::list(Vec::new()),
                    otherwise: None,
                }))
        }
        Part::ActionTarget(form) => scoped_reads(draft, types, guards).iter().any(|read| {
            action_target(*form, read, types).is_some_and(|next| {
                let witness = witness_part(draft, part, next.clone());
                completions(&witness, &next, types, guards, seen, accept)
            })
        }),
        Part::Action { form, target, operand } => {
            completions(draft, operand, types, guards, seen, &mut |value| {
                accept(form.value(target.clone(), value))
            })
        }
        Part::Hole(hole) => {
            let mut literal_values = Vec::new();
            for candidate in literals(draft, hole, types) {
                let values = match candidate {
                    Candidate::Value(value) => vec![value],
                    Candidate::Input(input) => input_samples(draft, &input, Some(hole), types),
                };
                for value in values {
                    // Distinct literal input kinds can witness the same
                    // value. Their choices remain distinct in `choices`.
                    if literal_values.contains(&value) {
                        continue;
                    }
                    literal_values.push(value.clone());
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
            // Concrete containers have finite grammar witnesses. Try those
            // before walking every capability member; this order never
            // removes a readable or callable continuation.
            let shapes = structural(&hole.ty, types);
            let early_forms = [ValueForm::Record, ValueForm::List]
                .into_iter()
                .filter(|form| match form {
                    ValueForm::Record => shapes.iter().any(|ty| matches!(ty, Type::Record(_) | Type::Map(_))),
                    ValueForm::List => shapes.iter().any(|ty| matches!(ty, Type::List(_))),
                    _ => false,
                })
                .collect::<Vec<_>>();
            if !seen.types.contains(&hole.ty) {
                for form in &early_forms {
                    let Some(next) = form_part(*form, hole, types) else { continue };
                    let mut branch = seen.clone();
                    branch.types.push(hole.ty.clone());
                    let witness = witness_part(draft, part, next.clone());
                    if completions(&witness, &next, types, guards, &mut branch, accept) {
                        return true;
                    }
                }
            }
            if let Some(next) = form_part(ValueForm::Read, hole, types) {
                let witness = witness_part(draft, part, next.clone());
                if completions(&witness, &next, types, guards, &mut seen.clone(), accept) {
                    return true;
                }
            }
            if !hole.functions.is_empty() {
                for indexed in [false, true] {
                    let Some(next) = lambda_part(draft, hole, types, guards, indexed) else { continue };
                    let witness = witness_part(draft, part, next.clone());
                    if completions(&witness, &next, types, guards, seen, accept) {
                        return true;
                    }
                }
            }
            if hole.ty == Type::Any {
                // A generic result does not bind this argument's source type.
                // Authored outer result shapes can still guide private values,
                // including a collection element returned by a lambda.
                for ty in result_hint_types(hole, types) {
                    let next = Part::Hole(Hole {
                        ty,
                        result_hints: Vec::new(),
                        functions: Vec::new(),
                        ..hole.clone()
                    });
                    let witness = witness_part(draft, part, next.clone());
                    if completions(&witness, &next, types, guards, &mut seen.clone(), accept) {
                        return true;
                    }
                }
            }
            if seen.types.contains(&hole.ty) {
                return false;
            }
            seen.types.push(hole.ty.clone());
            let forms = [ValueForm::Symbol, ValueForm::Record, ValueForm::List, ValueForm::Call];
            for form in forms {
                if early_forms.contains(&form) {
                    continue;
                }
                let Some(next) = form_part(form, hole, types) else { continue };
                let call = form == ValueForm::Call;
                if call && (!seen.implicit_calls || seen.call_depth >= seen.call_limit) {
                    seen.deferred.set(true);
                    continue;
                }
                let mut witness = draft.clone();
                if draft.state.root.active() == Some(part)
                    && let Some(active) = Rc::make_mut(&mut witness.state).root.active_mut()
                {
                    *active = next.clone();
                }
                if call {
                    seen.call_depth += 1;
                }
                let accepted = completions(&witness, &next, types, guards, seen, accept);
                if call {
                    seen.call_depth -= 1;
                }
                if accepted {
                    seen.types.pop();
                    return true;
                }
            }
            seen.types.pop();
            false
        }
        Part::Conditional { condition, then, otherwise } => {
            let inherited = seen.clone();
            completions(draft, condition, types, guards, seen, &mut |test| {
                let mut positive = guards.clone();
                positive.push((test.clone(), true));
                let mut negative = guards.clone();
                negative.push((test.clone(), false));
                let prefix = |yes: Part| Part::Conditional {
                    condition: Box::new(Part::Value(test.clone())),
                    then: Box::new(yes),
                    otherwise: otherwise.clone(),
                };
                let witness = witness_part(draft, part, prefix((**then).clone()));
                if !crate::syntax::printer::text_prefix_can_complete(&witness.state.root.value()) {
                    return false;
                }
                completions(&witness, then, types, &positive, &mut inherited.clone(), &mut |yes| {
                    let witness = witness_part(draft, part, prefix(Part::Value(yes.clone())));
                    if !crate::syntax::printer::text_prefix_can_complete(&witness.state.root.value()) {
                        return false;
                    }
                    if otherwise.active().is_some()
                        && witness.state.root.active() == otherwise.active()
                        && !result_fits(&witness, types, &negative, &Type::Any)
                    {
                        return false;
                    }
                    completions(&witness, otherwise, types, &negative, &mut inherited.clone(), &mut |no| {
                        accept(expr(Node::Cond { test: test.clone(), then: yes.clone(), otherwise: no }))
                    })
                })
            })
        }
        Part::List { item, items, closed } => {
            if item.ty != Type::Action
                && !item.constant
                && draft.state.root.active() == Some(part)
                && !result_fits(draft, types, guards, &Type::list(Type::Any))
            {
                return false;
            }
            let sequence = |items| Part::List { item: item.clone(), items, closed: *closed };
            if sequence_parts(
                draft,
                part,
                items,
                item.ty == Type::Action,
                &sequence,
                types,
                guards,
                seen,
                &mut Vec::new(),
                &mut |values| accept(actions::list(&item.ty, values)),
            ) {
                return true;
            }
            if !closed {
                let mut next = items.clone();
                next.push(Part::Hole(item.clone()));
                return sequence_parts(
                    draft,
                    part,
                    &next,
                    item.ty == Type::Action,
                    &sequence,
                    types,
                    guards,
                    seen,
                    &mut Vec::new(),
                    &mut |values| accept(actions::list(&item.ty, values)),
                );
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
            // Unknown field values retain every possible completion. The
            // surrounding checker can still reject the record's shape.
            if !context.constant
                && draft.state.root.active() == Some(part)
                && !result_fits_with(draft, types, guards, &Type::Any, |value| {
                    record(names.iter().map(|name| (name.clone(), value.clone())))
                })
            {
                return false;
            }
            let entries: Vec<_> = entries.into_iter().map(|(_, part)| part).collect();
            sequence_parts(
                draft,
                part,
                &entries,
                false,
                &|parts| Part::Record {
                    fields: fields.clone(),
                    context: context.clone(),
                    entries: names.iter().cloned().zip(parts).collect(),
                    closed: *closed,
                },
                types,
                guards,
                seen,
                &mut Vec::new(),
                &mut |values| accept(record(names.iter().cloned().zip(values))),
            )
        }
    }
}

/// Keep a private completion's enclosing expression synchronized with its
/// completed prefix. This changes neither the public draft nor its steps.
fn witness_part(draft: &ValueDraft, previous: &Part, next: Part) -> ValueDraft {
    fn replace(part: &mut Part, previous: &Part, next: &Part) -> bool {
        if part == previous {
            *part = next.clone();
            return true;
        }
        part.any_child_mut(&mut |part| replace(part, previous, next))
    }
    let mut witness = draft.clone();
    replace(&mut Rc::make_mut(&mut witness.state).root, previous, &next);
    witness
}

#[allow(clippy::too_many_arguments)]
fn sequence_parts(
    draft: &ValueDraft,
    origin: &Part,
    remaining: &[Part],
    action: bool,
    sequence: &dyn Fn(Vec<Part>) -> Part,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    seen: &mut Search,
    values: &mut Vec<Value>,
    accept: &mut dyn FnMut(Vec<Value>) -> bool,
) -> bool {
    let Some((first, rest)) = remaining.split_first() else { return accept(values.clone()) };
    let parts = values.iter().cloned().map(Part::Value).chain(remaining.iter().cloned()).collect();
    let next = sequence(parts);
    let witness = witness_part(draft, origin, next.clone());
    if !crate::syntax::printer::text_prefix_can_complete(&witness.state.root.value()) {
        return false;
    }
    if let Part::OpenRecord(open) = &next
        && !open.constant()
        && !prefixes::parts(&witness.state.root, types).into_iter().any(|root| {
            let line = &draft.state.line;
            crate::check::editor_result_fits(
                types,
                &line.thing.identity(),
                &line.key,
                scope,
                &Type::Any,
                |_| root.value(),
            )
        })
    {
        return false;
    }
    let mut inner = scope.clone();
    if action {
        inner.push_actions(values.clone());
    }
    completions(&witness, first, types, &inner, &mut seen.clone(), &mut |value| {
        values.push(value);
        let accepted =
            sequence_parts(draft, origin, rest, action, sequence, types, scope, seen, values, accept);
        values.pop();
        accepted
    })
}

/// Adds the first stage's expression choices to the existing value
/// question. The cascading property tree asks the same question.
pub(crate) fn additional(editor: &Editor, line: &LineRef, want: Want) -> Vec<Choice> {
    let Ok(draft) = editor.begin_value(line) else { return Vec::new() };
    crate::check::with_editor_context(editor.document(), |types| {
        let mut choices: Vec<_> = choices(&draft, types)
            .into_iter()
            .filter(|choice| match &choice.pick {
                Pick::Form(_) => true,
                Pick::Value(Value::Expr(node)) => matches!(&**node, Node::Var { .. }),
                _ => false,
            })
            .collect();
        if want == Want::Any {
            // Existence has no display order. Try structural witnesses
            // before searching member paths or function arguments.
            choices.sort_by_key(|choice| match choice.pick {
                Pick::Form(ValueForm::List | ValueForm::Record) => 0,
                Pick::Form(ValueForm::Read | ValueForm::Call) => 2,
                _ => 1,
            });
        }
        offered_choices(editor, &draft, types, choices, want)
    })
}

fn action_target(form: ActionForm, read: &EditorRead, types: &EditorContext<'_>) -> Option<Part> {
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
                lvalue: false,
                scalar: false,
                write_rhs: form == ActionForm::Set,
                hints: Vec::new(),
                functions: Vec::new(),
                record_only: false,
                input_formats: Vec::new(),
                result_hints: Vec::new(),
            })),
        },
        None => Part::Value(form.value(read.value.clone(), Value::None)),
    })
}

fn fits_read(
    read: &EditorRead,
    hole: &Hole,
    types: &EditorContext<'_>,
    draft: &ValueDraft,
    scope: &EditorScope,
) -> bool {
    if hole.lvalue {
        return crate::check::editor_lvalue_type(
            types,
            &draft.state.line.thing.identity(),
            &draft.state.line.key,
            scope,
            &read.value,
        )
        .is_some_and(|ty| assignable(&ty, &hole.ty, types));
    }
    if hole.test { read.test } else { assignable(&read.ty, &hole.ty, types) }
}

fn thing_id_part(context: Hole) -> Part {
    Part::ThingId {
        id: Box::new(Part::Hole(Hole {
            ty: Type::optional(Type::Text),
            constant: false,
            test: false,
            whole: false,
            action_item: false,
            lvalue: false,
            scalar: false,
            write_rhs: false,
            hints: Vec::new(),
            functions: Vec::new(),
            record_only: false,
            input_formats: Vec::new(),
            result_hints: Vec::new(),
        })),
        context,
    }
}

fn append_read_choices(
    out: &mut Vec<Choice>,
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    path: Option<&Value>,
    context: &Hole,
    value_key: &str,
    guards: &EditorScope,
) {
    if path.is_some_and(|path| open_read(draft, types, guards, path)) {
        out.push(Choice {
            label: "<member name>".into(),
            pick: Pick::Input(super::Input { kind: super::InputKind::Name, key: String::new(), range: None }),
        });
    }
    for member in read_choices(draft, types, path, guards) {
        if context.lvalue && !crate::check::is_bind_target(&member.value) {
            continue;
        }
        if member.callable && !context.lvalue {
            let label = crate::syntax::format_value(value_key, &member.value, true).unwrap_or_default();
            out.push(Choice {
                label: format!("<{label}(…)>"),
                pick: Pick::Call(Callable::Read(member.value.clone())),
            });
        }
        if member.read.as_ref().is_some_and(|read| fits_read(read, context, types, draft, guards)) {
            out.push(value_choice(value_key, member.value.clone()));
        }
        if !crate::check::editor_read_members(
            types,
            &draft.state.line.thing.identity(),
            &draft.state.line.key,
            guards,
            &member.value,
        )
        .is_empty()
            || open_read(draft, types, guards, &member.value)
        {
            let mut choice = value_choice(value_key, member.value.clone());
            choice.label = format!("<{}>", choice.label);
            choice.pick = Pick::Read(member.value);
            out.push(choice);
        }
    }
}

fn open_read(draft: &ValueDraft, types: &EditorContext<'_>, scope: &EditorScope, value: &Value) -> bool {
    crate::check::editor_open_read_member(
        types,
        &draft.state.line.thing.identity(),
        &draft.state.line.key,
        scope,
        value,
    )
}

fn read_choices(
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    path: Option<&Value>,
    guards: &EditorScope,
) -> Vec<crate::check::EditorMember> {
    let line = &draft.state.line;
    match path {
        Some(path) => {
            crate::check::editor_read_members(types, &line.thing.identity(), &line.key, guards, path)
        }
        None => crate::check::editor_read_roots(types, &line.thing.identity(), &line.key, guards)
            .into_iter()
            .map(|read| crate::check::EditorMember {
                value: read.value.clone(),
                read: Some(read),
                callable: false,
            })
            .collect(),
    }
}

#[allow(clippy::too_many_arguments)]
fn complete_read(
    draft: &ValueDraft,
    path: Option<&Value>,
    hole: &Hole,
    active: bool,
    types: &EditorContext<'_>,
    guards: &EditorScope,
    seen: &mut Search,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    // Private witnesses visit all terminal reads at the current path depth
    // before deeper members or callable arguments. Each path retains its
    // own cycle history; a sibling cannot hide another readable value.
    let mut level = vec![(path.cloned(), seen.clone())];
    while !level.is_empty() {
        let members: Vec<_> = level
            .into_iter()
            .flat_map(|(path, branch)| {
                let mut members = read_choices(draft, types, path.as_ref(), guards);
                if let Some(path) = &path
                    && open_read(draft, types, guards, path)
                {
                    let value = expr(Node::Member { target: path.clone(), name: "field-1".into() });
                    if let Some(read) = crate::check::editor_infer(
                        types,
                        &draft.state.line.thing.identity(),
                        &draft.state.line.key,
                        guards,
                        &value,
                    ) {
                        members.push(crate::check::EditorMember { value, read: Some(read), callable: false });
                    }
                }
                members
                    .into_iter()
                    .filter(|member| !hole.lvalue || crate::check::is_bind_target(&member.value))
                    .map(move |member| (member, branch.clone()))
            })
            .collect();
        for (member, _) in &members {
            if member.read.as_ref().is_some_and(|r| fits_read(r, hole, types, draft, guards))
                && accept(member.value.clone())
            {
                return true;
            }
        }
        for (member, branch) in &members {
            if member.callable && !hole.lvalue {
                if !branch.implicit_calls || branch.call_depth >= branch.call_limit {
                    branch.deferred.set(true);
                } else {
                    let mut inner = branch.fresh();
                    inner.call_depth += 1;
                    if complete_call(
                        draft,
                        &Callable::Read(member.value.clone()),
                        &[],
                        false,
                        hole,
                        active,
                        types,
                        guards,
                        &mut inner,
                        accept,
                    ) {
                        return true;
                    }
                }
            }
        }
        level = members
            .into_iter()
            .filter_map(|(member, mut branch)| {
                if let Some(read) = &member.read {
                    if branch.types.contains(&read.ty) {
                        return None;
                    }
                    branch.types.push(read.ty.clone());
                }
                Some((Some(member.value), branch))
            })
            .collect();
    }
    false
}

fn active_guards(root: &Part) -> EditorScope {
    fn walk(part: &Part, guards: &mut EditorScope) {
        match part {
            Part::OpenRecord(record) => {
                if let Some(part) = record.expression() {
                    walk(part, guards);
                }
            }
            Part::Repeat(repeat) => {
                if let Some(part) = repeat.expression() {
                    walk(part, guards);
                }
            }
            Part::Index { target, index, .. } => walk(if target.complete() { index } else { target }, guards),
            Part::Text { items, .. } => {
                if let Some(part) = items.iter().find(|part| !part.complete()) {
                    walk(part, guards);
                }
            }
            Part::Key(key) => {
                if let Some(part) = key.arguments().iter().find(|part| !part.complete()) {
                    walk(part, guards);
                }
            }
            Part::Declarations(declarations) => {
                if let Some(part) = declarations.expression() {
                    walk(part, guards);
                }
            }
            Part::Lambda { parameters, body } => {
                guards.push_locals(parameters);
                walk(body, guards);
            }
            Part::Call { arguments, .. } => {
                if let Some(p) = arguments.iter().find(|p| !p.complete()) {
                    walk(p, guards);
                }
            }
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
            Part::Action { operand, .. } | Part::Unary { operand, .. } => walk(operand, guards),
            Part::Binary { operator, left, right, .. } => {
                if !left.complete() {
                    walk(left, guards);
                } else {
                    if matches!(operator, BinaryOp::And | BinaryOp::Or) {
                        guards.push((left.value(), *operator == BinaryOp::And));
                    }
                    walk(right, guards);
                }
            }
            Part::Control(control) => control::walk_scope(control, guards, walk),
            Part::Effects(effects) => {
                if let Some(part) = effects.expression() {
                    walk(part, guards);
                }
            }
            Part::ThingId { id, .. } => walk(id, guards),
            Part::ReadReceiver { receiver, .. } => walk(receiver, guards),
            Part::List { item, items, .. } => {
                if item.ty == Type::Action {
                    guards.push_actions(items.iter().take_while(|p| p.complete()).map(Part::value).collect());
                }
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
    let mut out = EditorScope::default();
    walk(root, &mut out);
    out
}

fn initial_scope(draft: &ValueDraft) -> EditorScope {
    EditorScope {
        key_argument: match &draft.state.root {
            Part::Key(key) => Some(key.test()),
            _ => None,
        },
        ..EditorScope::default()
    }
}

fn active_scope(root: &Part, draft: &ValueDraft) -> EditorScope {
    let mut scope = active_guards(root);
    scope.key_argument = initial_scope(draft).key_argument;
    match root {
        Part::Declarations(declarations) => declarations.scope(draft, &mut scope),
        Part::Repeat(repeat) => repeat.scope(draft, &mut scope),
        _ => {}
    }
    scope
}

fn operator_forms() -> impl Iterator<Item = ValueForm> {
    [UnaryOp::Minus, UnaryOp::Not].into_iter().map(ValueForm::Unary).chain(
        [
            BinaryOp::Add,
            BinaryOp::Sub,
            BinaryOp::Mul,
            BinaryOp::Div,
            BinaryOp::Eq,
            BinaryOp::Ne,
            BinaryOp::Lt,
            BinaryOp::Le,
            BinaryOp::Gt,
            BinaryOp::Ge,
            BinaryOp::In,
            BinaryOp::NotIn,
            BinaryOp::And,
            BinaryOp::Or,
            BinaryOp::Coalesce,
        ]
        .into_iter()
        .map(ValueForm::Binary),
    )
}

fn context_hints(hole: &Hole) -> Vec<Type> {
    let mut hints = vec![hole.ty.clone()];
    for ty in &hole.hints {
        if !hints.contains(ty) {
            hints.push(ty.clone());
        }
    }
    hints
}

fn hole_shapes(hole: &Hole, types: &EditorContext<'_>) -> Vec<Type> {
    if hole.ty == Type::Any {
        hole.hints.iter().flat_map(|ty| structural(ty, types)).collect()
    } else {
        structural(&hole.ty, types)
    }
}

fn binary_context(
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    operator: BinaryOp,
    left: &Value,
    context: &Hole,
    guards: &EditorScope,
) -> Hole {
    let mut hole = Hole { ty: Type::Any, test: false, hints: context_hints(context), ..context.clone() };
    if matches!(operator, BinaryOp::And | BinaryOp::Or) {
        hole.ty = Type::Boolean;
    }
    let line = &draft.state.line;
    if let Some(read) = crate::check::editor_infer(types, &line.thing.identity(), &line.key, guards, left) {
        if matches!(operator, BinaryOp::In | BinaryOp::NotIn) {
            hole.hints.insert(0, Type::list(read.ty.clone()));
        }
        if operator == BinaryOp::Coalesce {
            hole.ty = match read.ty.non_optional_in(types) {
                Some(Type::Any | Type::None | Type::Never) | None => context.ty.clone(),
                Some(ty) => ty,
            };
        }
        hole.hints.push(read.ty);
    }
    hole
}

fn refresh_operands(part: &mut Part, draft: &ValueDraft, types: &EditorContext<'_>, guards: &EditorScope) {
    match part {
        Part::OpenRecord(record) => record.refresh(draft, types, guards),
        Part::Repeat(repeat) => repeat.refresh(draft, types, guards),
        Part::Index { target, index, context } => {
            refresh_operands(target, draft, types, guards);
            if target.complete() {
                if matches!(&**index, Part::Hole(_))
                    && let Some(hole) =
                        sequences::index_context(draft, types, &target.value(), context, guards)
                {
                    **index = Part::Hole(hole);
                }
                refresh_operands(index, draft, types, guards);
            }
        }
        Part::Text { items, .. } => {
            items.iter_mut().for_each(|part| refresh_operands(part, draft, types, guards))
        }
        Part::Key(key) => {
            for part in key.arguments_mut() {
                refresh_operands(part, draft, types, guards);
            }
        }
        Part::Declarations(declarations) => {
            let mut inner = guards.clone();
            declarations.scope(draft, &mut inner);
            if let Some(expression) = declarations.expression_mut() {
                refresh_operands(expression, draft, types, &inner);
            }
        }
        Part::Lambda { parameters, body } => {
            let mut inner = guards.clone();
            inner.push_locals(parameters);
            refresh_operands(body, draft, types, &inner);
        }
        Part::Call { arguments, .. } => {
            for argument in arguments {
                refresh_operands(argument, draft, types, guards);
            }
        }
        Part::Unary { operand, .. } | Part::Action { operand, .. } => {
            refresh_operands(operand, draft, types, guards)
        }
        Part::Binary { operator, left, right, context } => {
            refresh_operands(left, draft, types, guards);
            if left.complete() {
                let value = left.value();
                if matches!(&**right, Part::Hole(_)) {
                    **right = Part::Hole(binary_context(draft, types, *operator, &value, context, guards));
                }
                let mut inner = guards.clone();
                if matches!(operator, BinaryOp::And | BinaryOp::Or) {
                    inner.push((value, *operator == BinaryOp::And));
                }
                refresh_operands(right, draft, types, &inner);
            }
        }
        Part::Conditional { condition, then, otherwise } => {
            refresh_operands(condition, draft, types, guards);
            if condition.complete() {
                let mut inner = guards.clone();
                inner.push((condition.value(), true));
                refresh_operands(then, draft, types, &inner);
                if then.complete() {
                    open_records::inherit(otherwise, draft, types, &inner, &[then.value()]);
                }
                inner.pop();
                inner.push((condition.value(), false));
                refresh_operands(otherwise, draft, types, &inner);
            }
        }
        Part::Control(control) => control::refresh(control, draft, types, guards),
        Part::Effects(effects) => {
            if let Some(part) = effects.expression_mut() {
                refresh_operands(part, draft, types, guards);
            }
        }
        Part::ThingId { id, .. } => refresh_operands(id, draft, types, guards),
        Part::ReadReceiver { receiver, context } => {
            refresh_operands(receiver, draft, types, guards);
            if receiver.complete() {
                *part = Part::Read { path: Some(receiver.value()), context: context.clone() };
            }
        }
        Part::List { item, items, .. } => {
            let mut prefix = Vec::new();
            for p in items {
                let mut inner = guards.clone();
                if item.ty == Type::Action {
                    inner.push_actions(prefix.clone());
                }
                if item.ty == Type::Any {
                    open_records::inherit(p, draft, types, &inner, &prefix);
                }
                refresh_operands(p, draft, types, &inner);
                if p.complete() {
                    prefix.push(p.value());
                }
            }
        }
        Part::Record { entries, .. } => {
            entries.iter_mut().for_each(|(_, p)| refresh_operands(p, draft, types, guards))
        }
        _ => {}
    }
}

fn expression_valid(
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    value: &Value,
    context: &Hole,
    guards: &EditorScope,
) -> bool {
    let line = &draft.state.line;
    if context.ty == Type::Action {
        return crate::check::editor_action_valid(types, &line.thing.identity(), &line.key, guards, value);
    }
    if context.write_rhs {
        return crate::check::editor_write_value_valid(
            types,
            &line.thing.identity(),
            &line.key,
            guards,
            value,
            &context.ty,
        );
    }
    crate::check::editor_expression_valid(
        types,
        &line.thing.identity(),
        &line.key,
        guards,
        value,
        (&context.ty, context.test, context.constant),
    )
}

fn scoped_reads(draft: &ValueDraft, types: &EditorContext<'_>, scope: &EditorScope) -> Vec<EditorRead> {
    crate::check::editor_write_targets(
        types,
        &draft.state.line.thing.identity(),
        &draft.state.line.key,
        scope,
    )
}

/// Existing literal candidates are also witnesses for their input kind.
/// They can prove domain-sensitive calls without inventing example data.
fn input_samples(
    draft: &ValueDraft,
    input: &Input,
    hole: Option<&Hole>,
    types: &EditorContext<'_>,
) -> Vec<Value> {
    let mut values = facet::samples(input);
    if let Some(Part::Declarations(declarations)) = draft.state.root.active() {
        for value in declarations.input_samples(draft, input) {
            if facet::fits(input.kind, &value) && !values.contains(&value) {
                values.push(value);
            }
        }
    }
    let hole = hole.or_else(|| match draft.state.root.active() {
        Some(Part::Hole(hole)) => Some(hole),
        _ => None,
    });
    if let Some(hole) = hole {
        if input.kind == super::InputKind::Text {
            for format in &hole.input_formats {
                for text in crate::eval::input_format_witnesses(*format) {
                    let value = Value::text(&text);
                    if !values.contains(&value) {
                        values.insert(0, value);
                    }
                }
            }
        }
        for candidate in literals(draft, hole, types) {
            if let Candidate::Value(value) = candidate
                && facet::fits(input.kind, &value)
                && !values.contains(&value)
            {
                values.push(value);
            }
        }
    }
    values
}
