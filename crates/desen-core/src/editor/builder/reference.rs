//! Read-only reference navigation. Opening a prefix is not a value
//! answer: only using a checked terminal changes the private draft.

use super::{Draft, ValueBuilder};
use std::rc::Rc;

use crate::check::query::{Binding, ReferenceOperation as CheckedOperation, Scope};
use crate::check::query::{CallTarget, ConstructionArgument, ConstructionPlan};
use crate::editor::Rejection;
use crate::syntax::node::Node;
use crate::types::Type;
use crate::value::Value;

#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceEntry {
    pub label: String,
    pub ty: Type,
    pub writable: Option<Type>,
    value: Value,
}

/// A browser belongs to one immutable builder question. Opening one
/// entry discovers only that prefix's immediate fields, never its tree.
#[derive(Debug, Clone)]
pub struct ReferenceBrowser {
    builder: ValueBuilder,
    current: Option<ReferenceEntry>,
    entries: Vec<ReferenceEntry>,
    operations: Vec<ReferenceOperation>,
    parent: Option<Rc<ReferenceBrowser>>,
    extension: Option<Rc<ArgumentAnchor>>,
}

/// Repeated appends retain one original prefix, not every growing argument
/// vector. Earlier prefixes are reconstructed only for an explicit Back.
#[derive(Debug, Clone)]
struct ArgumentAnchor {
    browser: ReferenceBrowser,
    arity: usize,
}

/// An operand step offered by the package checker. Its implementation
/// stays private, so callers cannot construct an unchecked receiver.
#[derive(Debug, Clone, PartialEq)]
pub struct ReferenceOperation {
    pub label: String,
    operation: CheckedOperation,
}

impl ReferenceOperation {
    pub fn kind(&self) -> &'static str {
        match self.operation {
            CheckedOperation::ThingId => "thing-id",
            CheckedOperation::Index { .. } => "index",
            CheckedOperation::Select { .. } => "select",
            CheckedOperation::Call { .. } => "call",
        }
    }

    pub fn field(&self) -> Option<&str> {
        match &self.operation {
            CheckedOperation::Select { field, .. } => Some(field),
            _ => None,
        }
    }

    pub fn tree(&self) -> bool {
        matches!(self.operation, CheckedOperation::Select { tree: true, .. })
    }

    pub fn expected(&self) -> Type {
        match &self.operation {
            CheckedOperation::ThingId => Type::optional(Type::Text),
            CheckedOperation::Index { expected } => expected.clone(),
            // Selectors synthesize their operand, then compare by overlap.
            CheckedOperation::Select { .. } => Type::Any,
            CheckedOperation::Call { .. } => Type::Any,
        }
    }

    pub fn compared_type(&self) -> Option<&Type> {
        match &self.operation {
            CheckedOperation::Select { compared, .. } => Some(compared),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct Frame {
    browser: ReferenceBrowser,
    operation: ReferenceOperation,
}

/// A typed index, selector or call argument pack. It shares ordinary draft questions,
/// but completion returns a pure browser, never a command.
#[derive(Debug, Clone)]
pub struct ReferenceOperand {
    builder: ValueBuilder,
}

impl ValueBuilder {
    fn binds_host_cell(&self) -> bool {
        self.context.lvalue
            || self.frame.as_ref().is_some_and(|frame| frame.browser.builder.binds_host_cell())
    }

    pub fn references(&self) -> Result<ReferenceBrowser, Rejection> {
        let scope = self.query_scope(None)?;
        let mut entries = scope
            .bindings
            .into_iter()
            .filter_map(entry)
            .filter(|entry| {
                matches!(
                    entry.value.as_node(),
                    Some(Node::Var { .. } | Node::Event | Node::Thing { .. } | Node::SelfRef | Node::Parent)
                )
            })
            .collect::<Vec<_>>();
        entries.extend(
            self.context
                .bindings
                .iter()
                .filter(|binding| matches!(binding.value.as_node(), Some(Node::Variable { .. })))
                .map(|binding| ReferenceEntry {
                    label: binding.label.clone(),
                    ty: binding.ty.clone(),
                    writable: None,
                    value: binding.value.clone(),
                }),
        );
        Ok(ReferenceBrowser {
            builder: self.clone(),
            current: None,
            entries,
            operations: operations(scope.operations),
            parent: None,
            extension: None,
        }
        .checked_operations())
    }

    pub(super) fn query_scope(&self, prefix: Option<&Value>) -> Result<Scope, Rejection> {
        let cursor = self.draft.cursor().ok_or_else(|| Rejection::new("The draft is already complete."))?;
        if !matches!(self.draft.at(&cursor.path), Some(Draft::Hole { .. })) {
            return Err(Rejection::new("Select a value hole before browsing references."));
        }
        let (value, path) = self.project(&cursor.path, None)?;
        let outcome = self.editor.run(&self.command(value)?)?;
        let document = outcome.document.as_ref().unwrap_or(self.editor.document());
        crate::check::query::scope(
            document,
            &self.editor.context,
            &self.line()?.thing.identity(),
            &self.line()?.key,
            &path,
            prefix,
        )
        .ok_or_else(|| Rejection::new("This draft occurrence has no unambiguous checker context."))
    }

    fn query_construction<R>(
        &self,
        target: &CallTarget,
        arguments: &[ConstructionArgument],
        accept: impl FnMut(ConstructionPlan) -> Option<R>,
    ) -> Result<R, Rejection> {
        let cursor = self.draft.cursor().ok_or_else(|| Rejection::new("The outer draft is complete."))?;
        let (value, path) = self.project(&cursor.path, None)?;
        let outcome = self.editor.run(&self.command(value)?)?;
        let document = outcome.document.as_ref().unwrap_or(self.editor.document());
        crate::check::query::construction(
            document,
            &self.editor.context,
            &self.line()?.thing.identity(),
            &self.line()?.key,
            &path,
            (target, arguments),
            accept,
        )
        .ok_or_else(|| Rejection::new("No call prototype accepts the actual answers."))
    }

    pub(super) fn project(
        &self,
        cursor: &[usize],
        replacement: Option<Value>,
    ) -> Result<(Value, Vec<usize>), Rejection> {
        let mut draft = self.draft.clone();
        if let Some(value) = replacement {
            *draft.at_mut(cursor).ok_or_else(|| Rejection::new("The draft has no current part."))? =
                Draft::Value(value);
        }
        let path =
            draft.context_path(cursor).ok_or_else(|| Rejection::new("The draft has no context path."))?;
        let value = draft.value(true);
        let (value, path) = if let Some(frame) = &self.frame {
            let prefix = frame.expression(value)?;
            let outer = &frame.browser.builder;
            let cursor =
                outer.draft.cursor().ok_or_else(|| Rejection::new("The outer draft is complete."))?;
            let (value, mut outer_path) = outer.project(&cursor.path, Some(prefix))?;
            outer_path.extend(frame.context_path(path)?);
            (value, outer_path)
        } else {
            (value, path)
        };
        if value.nesting() > crate::syntax::lexer::MAX_NESTING {
            return Err(Rejection::new("The reference exceeds the language's source nesting limit."));
        }
        Ok((value, path))
    }
}

impl ReferenceBrowser {
    fn checked_operations(mut self) -> Self {
        // A tuple witnesses one whole call, not independently compatible
        // parameters. Unsupported forms are not advertised as answers.
        let checked = self
            .operations
            .iter()
            .filter(|operation| {
                !matches!(operation.operation, CheckedOperation::Call { .. } | CheckedOperation::ThingId)
                    || self.begin(operation).is_ok()
            })
            .cloned()
            .collect();
        self.operations = checked;
        self
    }

    pub fn current(&self) -> Option<&ReferenceEntry> {
        self.current.as_ref()
    }

    pub fn entries(&self) -> &[ReferenceEntry] {
        &self.entries
    }

    pub fn operations(&self) -> &[ReferenceOperation] {
        &self.operations
    }

    pub fn has_parent(&self) -> bool {
        self.extension.is_some() || self.parent.is_some()
    }

    pub fn parent(&self) -> Option<Self> {
        if let Some(anchor) = &self.extension {
            let (target, arguments) = CallTarget::split(&self.current.as_ref()?.value)?;
            if arguments.len() <= anchor.arity + 1 {
                return Some(anchor.browser.clone());
            }
            let prefix = target.expression(arguments[..arguments.len() - 1].to_vec());
            let mut previous = anchor.browser.with_prefix(prefix).ok()?;
            previous.parent = None;
            previous.extension = Some(anchor.clone());
            return Some(previous);
        }
        self.parent.as_deref().cloned()
    }

    pub(crate) fn operand(&self) -> Option<ReferenceOperand> {
        ReferenceOperand::resume(self.builder.clone())
    }

    pub fn open(&self, selected: &ReferenceEntry) -> Result<Self, Rejection> {
        if !self.entries.contains(selected) {
            return Err(Rejection::new("This reference is not an entry of this browser step."));
        }
        let scope = self.builder.query_scope(Some(&selected.value))?;
        Ok(Self {
            builder: self.builder.clone(),
            current: Some(selected.clone()),
            entries: scope.bindings.into_iter().filter_map(entry).collect(),
            operations: operations(scope.operations),
            parent: Some(Rc::new(self.clone())),
            extension: None,
        }
        .checked_operations())
    }

    pub fn begin(&self, operation: &ReferenceOperation) -> Result<ReferenceOperand, Rejection> {
        self.begin_with(operation, &mut |_| Ok(()))
    }

    pub(super) fn begin_with(
        &self,
        operation: &ReferenceOperation,
        guard: &mut dyn FnMut(&ValueBuilder) -> Result<(), Rejection>,
    ) -> Result<ReferenceOperand, Rejection> {
        if !self.operations.contains(operation) {
            return Err(Rejection::new("This operation is not offered by this browser step."));
        }
        let frame = Rc::new(Frame { browser: self.clone(), operation: operation.clone() });
        let mut builder = self.builder.clone();
        let cursor = builder.draft.cursor().ok_or_else(|| Rejection::new("The draft is complete."))?;
        let constant = match builder.draft.at(&cursor.path) {
            Some(Draft::Hole { constant, .. }) => *constant,
            _ => return Err(Rejection::new("Select a value hole before building a reference operand.")),
        };
        let expected = operation.expected();
        builder.context.expected = expected.clone();
        builder.context.lvalue = false;
        builder.context.declarations = false;
        builder.context.constant = constant;
        builder.frame = Some(frame.clone());
        builder.scope_expected = true;
        builder.draft = if let CheckedOperation::Call { arity, prefilled, .. } = &operation.operation {
            let answered = prefilled.as_deref().unwrap_or(&[]);
            if answered.len() > *arity {
                return Err(Rejection::new("The call has more answers than argument slots."));
            }
            Draft::Arguments(
                (0..*arity)
                    .map(|i| {
                        answered
                            .get(i)
                            .cloned()
                            .map(Draft::Value)
                            .unwrap_or_else(|| Draft::hole(Type::Any, Value::None, constant, false))
                    })
                    .collect(),
            )
        } else {
            let seed = builder
                .seeds(&expected, constant, false)
                .into_iter()
                .find(|value| frame.validate(value.clone()).is_ok())
                .ok_or_else(|| Rejection::new("This reference operand has no supported completion."))?;
            Draft::hole(expected, seed, constant, false)
        };
        guard(&builder)?;
        let (draft, scope_expected) = frame.prepare(&builder)?;
        builder.draft = draft;
        builder.scope_expected = scope_expected;
        guard(&builder)?;
        builder.refresh_scope()?;
        Ok(ReferenceOperand { builder })
    }

    fn with_prefix(&self, prefix: Value) -> Result<Self, Rejection> {
        let scope = self.builder.query_scope(Some(&prefix))?;
        let current = scope
            .current
            .and_then(entry)
            .ok_or_else(|| Rejection::new("The reference operand is invalid."))?;
        Ok(Self {
            builder: self.builder.clone(),
            current: Some(current),
            entries: scope.bindings.into_iter().filter_map(entry).collect(),
            operations: operations(scope.operations),
            parent: Some(Rc::new(self.clone())),
            extension: None,
        }
        .checked_operations())
    }

    fn with_extended_prefix(&self, prefix: Value) -> Result<Self, Rejection> {
        let anchor = if let Some(anchor) = &self.extension {
            anchor.clone()
        } else {
            let (_, arguments) = self
                .current
                .as_ref()
                .and_then(|current| CallTarget::split(&current.value))
                .ok_or_else(|| Rejection::new("Select a completed call before adding an argument."))?;
            Rc::new(ArgumentAnchor { browser: self.clone(), arity: arguments.len() })
        };
        let mut next = self.with_prefix(prefix)?;
        next.parent = None;
        next.extension = Some(anchor);
        Ok(next)
    }

    pub fn usable(&self) -> bool {
        self.use_current().is_ok()
    }

    pub fn use_current(&self) -> Result<ValueBuilder, Rejection> {
        self.use_current_with(&mut |_| Ok(()))
    }

    pub(super) fn use_current_with(
        &self,
        guard: &mut dyn FnMut(&ValueBuilder) -> Result<(), Rejection>,
    ) -> Result<ValueBuilder, Rejection> {
        let selected = self.current.as_ref().ok_or_else(|| Rejection::new("Select a reference first."))?;
        let cursor =
            self.builder.draft.cursor().ok_or_else(|| Rejection::new("The draft is already complete."))?;
        self.builder.replaced_with(&cursor, Draft::Value(selected.value.clone()), guard)
    }
}

impl Frame {
    pub(super) fn prepare(&self, builder: &ValueBuilder) -> Result<(Draft, bool), Rejection> {
        let CheckedOperation::Call { target, .. } = &self.operation.operation else {
            return Ok((builder.draft.clone(), true));
        };
        let Draft::Arguments(arguments) = &builder.draft else {
            return Err(Rejection::new("A call needs its argument draft."));
        };
        let partials = arguments
            .iter()
            .map(Draft::partial)
            .collect::<Option<Vec<_>>>()
            .ok_or_else(|| Rejection::new("The argument draft has no complete AST projection."))?;
        let states = arguments
            .iter()
            .zip(&partials)
            .map(|(argument, partial)| ConstructionArgument {
                value: Some(partial.value.clone()),
                answered: argument.cursor().is_none(),
                holes: partial.slots.iter().map(|(_, path, _)| path.clone()).collect(),
                seeds: partial.slots.iter().map(|(_, _, seed)| seed.clone()).collect(),
                hints: partial.slots.iter().map(|(slot, _, _)| argument.slot_hint(slot)).collect(),
            })
            .collect::<Vec<_>>();
        self.browser.builder.query_construction(target, &states, |plan| {
            for completion in &plan.completions {
                let mut next = arguments.clone();
                let mut valid = true;
                for (i, argument) in next.iter_mut().enumerate() {
                    for (j, (slot, _, _)) in partials[i].slots.iter().enumerate() {
                        let Some(constant) = argument.slot_constant(slot) else {
                            valid = false;
                            break;
                        };
                        let (expected, known_seed) = &completion.holes[i][j];
                        let seed = known_seed
                            .clone()
                            .or_else(|| builder.simple_seeds(expected, constant, false).into_iter().next());
                        let Some(seed) = seed else {
                            valid = false;
                            break;
                        };
                        if argument.complete_slot(slot, plan.holes[i][j].clone(), seed).is_none() {
                            valid = false;
                            break;
                        }
                    }
                    if !valid {
                        break;
                    }
                    if let Draft::Hole { callbacks, .. } = argument {
                        *callbacks = plan.callbacks[i].clone();
                    }
                }
                if !valid {
                    continue;
                }
                let next = Draft::Arguments(next);
                if next.text_templates_printable() && self.validate(next.value(true)).is_ok() {
                    let scope_expected = next
                        .cursor()
                        .and_then(|cursor| cursor.path.first().copied())
                        .is_none_or(|i| !plan.protected[i]);
                    return Some((next, scope_expected));
                }
            }
            None
        })
    }

    fn context_path(&self, path: Vec<usize>) -> Result<Vec<usize>, Rejection> {
        if let CheckedOperation::Call { target, .. } = &self.operation.operation {
            let (first, rest) =
                path.split_first().ok_or_else(|| Rejection::new("A call argument has no current part."))?;
            let mut out = vec![first + target.argument_offset()];
            out.extend_from_slice(rest);
            Ok(out)
        } else {
            let mut out =
                vec![if matches!(self.operation.operation, CheckedOperation::ThingId) { 0 } else { 1 }];
            out.extend(path);
            Ok(out)
        }
    }

    pub(super) fn expression(&self, operand: Value) -> Result<Value, Rejection> {
        if let CheckedOperation::Call { target, arity, .. } = &self.operation.operation {
            let Value::List(arguments) = operand else {
                return Err(Rejection::new("A call needs its typed argument pack."));
            };
            if arguments.len() != *arity {
                return Err(Rejection::new("The call argument pack has the wrong length."));
            }
            let value = target.expression(arguments.iter().cloned().collect());
            if value.nesting() > crate::syntax::lexer::MAX_NESTING {
                return Err(Rejection::new("The call exceeds the language's source nesting limit."));
            }
            return Ok(value);
        }
        if matches!(self.operation.operation, CheckedOperation::ThingId) {
            if operand.nesting().saturating_add(1) > crate::syntax::lexer::MAX_NESTING {
                return Err(Rejection::new("The lookup exceeds the language's source nesting limit."));
            }
            return Ok(crate::syntax::node::expr(Node::ThingId { id: operand }));
        }
        let receiver = self
            .browser
            .current
            .as_ref()
            .ok_or_else(|| Rejection::new("Select a reference first."))?
            .value
            .clone();
        if 1 + receiver.nesting().max(operand.nesting()) > crate::syntax::lexer::MAX_NESTING {
            return Err(Rejection::new("The reference exceeds the language's source nesting limit."));
        }
        Ok(crate::syntax::node::expr(match &self.operation.operation {
            CheckedOperation::Index { .. } => Node::Index { target: receiver, index: operand },
            CheckedOperation::Select { field, tree, .. } => {
                Node::Select { target: receiver, field: field.clone(), value: operand, tree: *tree }
            }
            CheckedOperation::Call { .. } => {
                return Err(Rejection::new("A call needs its typed argument pack."));
            }
            CheckedOperation::ThingId => return Err(Rejection::new("A thing lookup has no receiver.")),
        }))
    }

    pub(super) fn validate(&self, operand: Value) -> Result<(), Rejection> {
        let prefix = self.expression(operand)?;
        let outer = &self.browser.builder;
        let cursor = outer.draft.cursor().ok_or_else(|| Rejection::new("The outer draft is complete."))?;
        if matches!(outer.draft.at(&cursor.path), Some(Draft::Hole { constant: true, .. }))
            && !crate::check::is_constant(&prefix, true)
        {
            return Err(Rejection::new("This position requires a constant value."));
        }
        // Bound the combined hypothetical line before any formatter or
        // checker handles the new prefix.
        let (projected, _) = outer.project(&cursor.path, Some(prefix.clone()))?;
        if crate::syntax::format_value(outer.target.format_key(), &projected, true).is_none() {
            return Err(Rejection::new("This reference cannot be written in this value."));
        }
        let scope = outer.query_scope(Some(&prefix))?;
        scope.current.ok_or_else(|| Rejection::new("This operand does not form a valid reference."))?;
        // A bind operand belongs to the entire instance argument set. Its
        // completed path must obey the normal declared type and alias rules
        // before it can become an answer, including in nested operands.
        if outer.binds_host_cell() {
            outer.editor.judge(&outer.command(projected)?)?;
        }
        Ok(())
    }

    pub(super) fn compared_type(&self) -> Option<&Type> {
        self.operation.compared_type()
    }
}

impl ReferenceOperand {
    pub fn back(&self) -> Result<ReferenceBrowser, Rejection> {
        let frame =
            self.builder.frame.as_ref().ok_or_else(|| Rejection::new("This is not a reference operand."))?;
        Ok(frame.browser.clone())
    }

    pub fn question(&self) -> Option<super::BuilderQuestion> {
        self.builder.question()
    }

    pub fn draft(&self) -> Value {
        self.builder.draft()
    }

    pub(crate) fn display_draft(&self) -> Result<Value, Rejection> {
        let value = self.draft();
        let frame = self.builder.frame.as_ref().ok_or_else(|| Rejection::new("The operand has no frame."))?;
        if matches!(frame.operation.operation, CheckedOperation::Call { .. }) {
            frame.expression(value)
        } else {
            Ok(value)
        }
    }

    pub fn choose(&self, choice: &super::BuilderChoice) -> Result<Self, Rejection> {
        self.builder.choose(choice).map(|builder| Self { builder })
    }

    pub(super) fn answer_with(
        &self,
        value: &Value,
        guard: &mut dyn FnMut(&ValueBuilder) -> Result<(), Rejection>,
    ) -> Result<Self, Rejection> {
        self.builder.answer_value_with(value, guard).map(|builder| Self { builder })
    }

    pub fn enter(&self, choice: &super::BuilderChoice, text: &str) -> Result<Self, Rejection> {
        self.builder.enter(choice, text).map(|builder| Self { builder })
    }

    pub fn references(&self) -> Result<ReferenceBrowser, Rejection> {
        self.builder.references()
    }

    pub fn finish(&self) -> Result<ReferenceBrowser, Rejection> {
        if self.builder.draft.cursor().is_some() {
            return Err(Rejection::new("Complete every part of this reference operand."));
        }
        let frame =
            self.builder.frame.as_ref().ok_or_else(|| Rejection::new("This is not a reference operand."))?;
        let prefix = frame.expression(self.builder.draft.value(false))?;
        if matches!(frame.operation.operation, CheckedOperation::Call { prefilled: Some(_), .. }) {
            frame.browser.with_extended_prefix(prefix)
        } else {
            frame.browser.with_prefix(prefix)
        }
    }

    pub(crate) fn resume(builder: ValueBuilder) -> Option<Self> {
        builder.frame.as_ref()?;
        Some(Self { builder })
    }
}

fn operations(operations: Vec<CheckedOperation>) -> Vec<ReferenceOperation> {
    operations
        .into_iter()
        .map(|operation| {
            let label = match &operation {
                CheckedOperation::ThingId => "thing by id".to_string(),
                CheckedOperation::Index { .. } => "index".to_string(),
                CheckedOperation::Select { field, tree, .. } => {
                    format!("select {}{field}", if *tree { "tree " } else { "" })
                }
                CheckedOperation::Call { target, signature, prefilled, .. } => {
                    let target = match target {
                        CallTarget::Function(name) => name.to_string(),
                        CallTarget::Thing(name) => format!("@{name}"),
                        CallTarget::Readout(value) => {
                            crate::syntax::format_value("value", value, true).unwrap_or_default()
                        }
                    };
                    if prefilled.is_some() {
                        format!("add argument to {target}{signature}")
                    } else {
                        format!("call {target}{signature}")
                    }
                }
            };
            ReferenceOperation { label, operation }
        })
        .collect()
}

fn entry(binding: Binding) -> Option<ReferenceEntry> {
    let label = crate::syntax::format_value("value", &binding.value, true)?;
    Some(ReferenceEntry { label, ty: binding.ty, writable: binding.writable, value: binding.value })
}
