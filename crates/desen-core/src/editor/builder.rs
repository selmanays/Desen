//! Typed value drafts (08 §8.6). A draft lives outside the document. A quick
//! type and structure check decides which choices are offered; the sample
//! values it tries are never copied into the draft or the document.

use std::rc::Rc;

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
            if let (Part::Key(key), Pick::Value(Value::Text(text))) = (&draft.state.root, &pick)
                && let Some(problem) = key.input_problem(text)
            {
                return Err(Rejection::new(format!("`{text}` is not valid here: {problem}.")));
            }
            let mut next = draft.clone();
            apply_pick(&mut Rc::make_mut(&mut next.state).root, &pick, types, draft)?;
            if !viable(self, draft, &next, types) {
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

/// Whether an arithmetic result can stand where the hole expects a value
/// (05 §5): a number, a length, a duration, an angle, a time or a fraction,
/// and for `+` a list. A hole of no particular type takes any result.
fn arithmetic_may_result(hole: &Hole, types: &EditorContext<'_>, concatenation: bool) -> bool {
    structural(&hole.ty, types).iter().any(|ty| {
        matches!(
            ty,
            Type::Any | Type::Number | Type::Length | Type::Duration | Type::Angle | Type::Time | Type::Flex
        ) || concatenation && matches!(ty, Type::List(_))
    })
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
            if operator == UnaryOp::Minus && !arithmetic_may_result(hole, types, false) {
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
            let arithmetic =
                matches!(operator, BinaryOp::Add | BinaryOp::Sub | BinaryOp::Mul | BinaryOp::Div);
            if arithmetic && !arithmetic_may_result(hole, types, operator == BinaryOp::Add) {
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
            // A function whose results cannot stand here has no use.
            out.extend(
                crate::schema::functions()
                    .filter(|entry| {
                        crate::check::editor_function_may_result(
                            types,
                            entry.name(),
                            &context.ty,
                            context.test,
                        )
                    })
                    .map(|entry| Choice {
                        label: entry.name().to_string(),
                        pick: Pick::Call(Callable::Function(entry.name().to_string())),
                    }),
            );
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
            picks.iter().any(|pick| apply(pick).is_some_and(|next| viable(editor, draft, &next, types)))
        }
        Pick::Input(input) => input_samples(draft, input, None, types).into_iter().any(|value| {
            let pick = Pick::Value(value);
            apply(&pick).is_some_and(|next| viable(editor, draft, &next, types))
        }),
        pick => apply(pick).is_some_and(|next| viable(editor, draft, &next, types)),
    }
}

fn viable(editor: &Editor, before: &ValueDraft, draft: &ValueDraft, types: &EditorContext<'_>) -> bool {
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
    // Every expression this pick completes must check on its own: operands
    // of the wrong types cannot be repaired by what comes after them. An
    // action value is no expression, and a handle stands only where an
    // action writes it, so handler lines are left to their own checks.
    let mut completed = Vec::new();
    if crate::schema::handler_for_key(&draft.state.line.key).is_none() {
        completed_expressions(&before.state.root, &draft.state.root, &mut completed);
    }
    if !completed.is_empty() {
        let scope = active_scope(&before.state.root, before);
        let line = &draft.state.line;
        if completed.iter().any(|(value, expected)| {
            !crate::check::editor_expression_valid(
                types,
                &line.thing.identity(),
                &line.key,
                &scope,
                value,
                expected.as_ref(),
            )
        }) {
            return false;
        }
    }
    // The entries settled so far must be a valid list on their own.
    if let (Part::Declarations(now), Part::Declarations(then)) = (&draft.state.root, &before.state.root)
        && let Some(value) = now.settled()
        && Some(&value) != then.settled().as_ref()
        && !locally_valid(editor, draft, &crate::syntax::normal::normalize_value(&value))
    {
        return false;
    }
    // The source of a repeat must be a list or a map; its aliases and key
    // cannot repair another type.
    if let Some(Part::Repeat(repeat)) = draft.state.root.active()
        && let Some(source) = repeat.finished_source()
    {
        let line = &draft.state.line;
        let scope = active_scope(&draft.state.root, draft);
        if crate::check::editor_infer(types, &line.thing.identity(), &line.key, &scope, &source)
            .is_some_and(|read| !crate::check::editor_repeat_source(types, &read.ty))
        {
            return false;
        }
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
    // further step. A name typed for an open member opens one more step;
    // asking the next name the same way would never end on a type that
    // contains itself.
    if matches!(draft.state.root.active(), Some(Part::Read { path: Some(_), .. })) {
        return next.iter().any(|choice| match &choice.pick {
            Pick::Read(_) | Pick::Form(_) => true,
            Pick::Input(input) if input.kind == super::InputKind::Name => true,
            pick => pick_viable(editor, draft, types, pick),
        });
    }
    true
}

/// The type a part's context expects of it, when the context names one.
fn expectation(part: &Part) -> Option<Type> {
    let expected = match part {
        Part::Unary { context, .. }
        | Part::Binary { context, .. }
        | Part::Index { context, .. }
        | Part::Call { context, .. }
        | Part::Text { context, .. }
        | Part::Record { context, .. } => context.ty.clone(),
        Part::List { item, .. } if item.ty != Type::Any => Type::list(item.ty.clone()),
        _ => return None,
    };
    (expected != Type::Any && expected != Type::Action && expected != Type::Never).then_some(expected)
}

/// The outermost expression parts that `after` completes and `before` left
/// open, each with the type its context expects. Each is a whole expression
/// the checker can judge on its own.
fn completed_expressions(before: &Part, after: &Part, out: &mut Vec<(Value, Option<Type>)>) {
    let expression = match after {
        Part::Control(control) => matches!(**control, Control::Match { .. }),
        Part::Unary { .. }
        | Part::Binary { .. }
        | Part::Index { .. }
        | Part::Conditional { .. }
        | Part::Call { .. }
        | Part::Text { .. }
        | Part::List { .. }
        | Part::Record { .. } => true,
        _ => false,
    };
    if expression && after.complete() && !before.complete() {
        out.push((after.value(), expectation(after)));
        return;
    }
    let pairs: Vec<(&Part, &Part)> = match (before, after) {
        (Part::Unary { operand: a, .. }, Part::Unary { operand: b, .. })
        | (Part::Lambda { body: a, .. }, Part::Lambda { body: b, .. })
        | (Part::ReadReceiver { receiver: a, .. }, Part::ReadReceiver { receiver: b, .. })
        | (Part::ThingId { id: a, .. }, Part::ThingId { id: b, .. })
        | (Part::Action { operand: a, .. }, Part::Action { operand: b, .. }) => vec![(&**a, &**b)],
        (Part::Binary { left: l1, right: r1, .. }, Part::Binary { left: l2, right: r2, .. }) => {
            vec![(&**l1, &**l2), (&**r1, &**r2)]
        }
        (Part::Index { target: t1, index: i1, .. }, Part::Index { target: t2, index: i2, .. }) => {
            vec![(&**t1, &**t2), (&**i1, &**i2)]
        }
        (
            Part::Conditional { condition: c1, then: t1, otherwise: o1 },
            Part::Conditional { condition: c2, then: t2, otherwise: o2 },
        ) => vec![(&**c1, &**c2), (&**t1, &**t2), (&**o1, &**o2)],
        (Part::Call { arguments: a, .. }, Part::Call { arguments: b, .. })
        | (Part::Text { items: a, .. }, Part::Text { items: b, .. })
        | (Part::List { items: a, .. }, Part::List { items: b, .. }) => a.iter().zip(b).collect(),
        (Part::Record { entries: a, .. }, Part::Record { entries: b, .. }) => {
            a.iter().zip(b).map(|((_, x), (_, y))| (x, y)).collect()
        }
        (Part::Control(a), Part::Control(b)) => a.parts().into_iter().zip(b.parts()).collect(),
        (Part::Effects(a), Part::Effects(b)) => a.expression().into_iter().zip(b.expression()).collect(),
        _ => Vec::new(),
    };
    for (a, b) in pairs {
        completed_expressions(a, b, out);
    }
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

/// Whether `name` is already a variable name that a new one at this line
/// would shadow or be shadowed by, or one of the draft itself (D1001). Names
/// of another branch of the tree do not count.
fn name_taken(draft: &ValueDraft, name: &str) -> bool {
    let line = &draft.state.line;
    let mut taken = super::tree::tree(&draft.state.baseline, &line.thing)
        .map(|tree| super::names::var_names_around(tree, &line.thing.path, &line.key))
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
            // Existence has no display order. Try the cheap forms first and
            // stop at the first one offered.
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

#[cfg(test)]
impl ValueDraft {
    /// The parameters the editor gave the lambda whose body is open. A read
    /// receiver keeps its parts out of `value`, so a replay asks for them.
    pub(crate) fn open_lambda_parameters(&self) -> Option<Vec<Rc<str>>> {
        active_scope(&self.state.root, self).innermost_parameters()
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

fn scoped_reads(draft: &ValueDraft, types: &EditorContext<'_>, scope: &EditorScope) -> Vec<EditorRead> {
    crate::check::editor_write_targets(
        types,
        &draft.state.line.thing.identity(),
        &draft.state.line.key,
        scope,
    )
}

/// The values tried for a free input: the line's own samples, the entries
/// the draft already holds and each text format's codec samples. They only
/// decide whether the input is offered; the designer types the real value.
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
                for text in crate::eval::input_format_samples(*format) {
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
