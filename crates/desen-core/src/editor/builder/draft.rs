use std::rc::Rc;

use crate::syntax::node::{BinaryOp, DeclEntry, NameOrHole, Node, UnaryOp, expr};
use crate::types::{Field, Type};
use crate::value::{Record, Value};

use super::matching::MatchDraft;
use super::object::Object;
use super::text::TextTemplate;
use super::types::TypeDraft;

#[derive(Debug, Clone)]
pub(super) enum Draft {
    TypeHole(Value),
    InferredType,
    Type(TypeDraft),
    Hole {
        expected: Type,
        seed: Value,
        constant: bool,
        root: bool,
        test: bool,
        fixed: bool,
        callbacks: Vec<crate::check::query::CallbackPrototype>,
    },
    Value(Value),
    Text(TextTemplate),
    Match(MatchDraft),
    Arguments(Vec<Draft>),
    Lambda {
        params: Vec<Rc<str>>,
        body: Box<Draft>,
    },
    Unary(UnaryOp, Box<Draft>),
    Binary(BinaryOp, Box<Draft>, Box<Draft>),
    Conditional {
        test: Box<Draft>,
        then: Box<Draft>,
        otherwise: Box<Draft>,
        action: bool,
    },
    Set(Value, Box<Draft>),
    Invoke(String, Vec<(Rc<str>, Draft)>),
    MemberCall {
        name: String,
        arguments: Vec<(Rc<str>, Draft)>,
        open: bool,
    },
    List {
        items: Vec<Draft>,
        element: Type,
        constant: bool,
        open: bool,
    },
    Object(Object),
    Record {
        fields: Rc<[Field]>,
        required: Rc<[Rc<str>]>,
        entries: Vec<(Rc<str>, Draft)>,
        witness: Value,
        constant: bool,
        open: bool,
    },
    Entry(super::declaration::Entry),
    Declarations {
        entries: Vec<DeclEntry>,
        events: Option<Vec<crate::syntax::node::EventDecl>>,
        additions: Vec<Draft>,
        open: bool,
    },
}

#[derive(Clone)]
pub(super) enum CompletionSlot {
    Editable(Vec<usize>),
    ObjectWitness(Vec<usize>),
    MatchWitness(Vec<usize>, bool),
    RecordWitnessField(Vec<usize>, Rc<str>),
}

pub(super) struct PartialDraft {
    pub value: Value,
    pub slots: Vec<(CompletionSlot, Vec<usize>, Value)>,
}

pub(super) struct Cursor {
    pub path: Vec<usize>,
}

impl Draft {
    pub fn nesting(&self) -> usize {
        match self {
            Self::Hole { seed, .. } | Self::TypeHole(seed) => seed.nesting().max(1),
            Self::Value(value) => value.nesting(),
            Self::Set(target, value) => 1 + target.nesting().max(value.nesting()),
            Self::Object(object) => object.nesting(),
            Self::Match(matched) => matched.value(true).nesting(),
            Self::Record { entries, witness, open, .. } => {
                let explicit = 1 + entries.iter().map(|(_, value)| value.nesting()).max().unwrap_or(0);
                if *open { explicit.max(witness.nesting()) } else { explicit }
            }
            Self::Entry(entry) if entry.kind == super::declaration::Kind::Event => {
                entry.event(true).payload.as_ref().map(Value::nesting).unwrap_or(0)
            }
            Self::Entry(entry) => {
                let value = entry.value(true);
                value.ty.iter().chain(value.value.iter()).map(Value::nesting).max().unwrap_or(0)
            }
            Self::Declarations { entries, events, additions, .. } => {
                1 + entries
                    .iter()
                    .flat_map(|entry| entry.ty.iter().chain(entry.value.iter()))
                    .map(Value::nesting)
                    .chain(
                        events
                            .iter()
                            .flatten()
                            .filter_map(|event| event.payload.as_ref())
                            .map(Value::nesting),
                    )
                    .chain(additions.iter().map(|value| value.nesting().max(1)))
                    .max()
                    .unwrap_or(0)
            }
            _ => 1 + self.children().into_iter().map(Self::nesting).max().unwrap_or(0),
        }
    }

    pub fn hole(expected: Type, seed: Value, constant: bool, root: bool) -> Self {
        Self::Hole { expected, seed, constant, root, test: false, fixed: false, callbacks: Vec::new() }
    }

    pub fn fixed(mut self) -> Self {
        if let Self::Hole { fixed, .. } = &mut self {
            *fixed = true;
        }
        self
    }

    pub fn test(mut self) -> Self {
        if let Self::Hole { test, .. } = &mut self {
            *test = true;
        }
        self
    }

    pub fn value(&self, complete: bool) -> Value {
        match self {
            Self::Type(ty) => ty.value(complete),
            Self::TypeHole(seed) => {
                if complete {
                    seed.clone()
                } else {
                    expr(Node::Hole)
                }
            }
            Self::Hole { seed, .. } => {
                if complete {
                    seed.clone()
                } else {
                    expr(Node::Hole)
                }
            }
            Self::Value(value) => value.clone(),
            Self::InferredType => Value::None,
            Self::Text(template) => template.value(complete),
            Self::Match(matched) => matched.value(complete),
            Self::Arguments(arguments) => {
                Value::list(arguments.iter().map(|arg| arg.value(complete)).collect())
            }
            Self::Lambda { params, body } => {
                expr(Node::Lambda { params: params.clone(), body: body.value(complete) })
            }
            Self::Unary(op, operand) => expr(Node::Unary { operator: *op, operand: operand.value(complete) }),
            Self::Binary(op, left, right) => {
                expr(Node::Binary { operator: *op, left: left.value(complete), right: right.value(complete) })
            }
            Self::Conditional { test, then, otherwise, action: false } => expr(Node::Cond {
                test: test.value(complete),
                then: then.value(complete),
                otherwise: otherwise.value(complete),
            }),
            Self::Conditional { test, then, otherwise, action: true } => expr(Node::If {
                test: test.value(complete),
                then: then.value(complete),
                otherwise: Some(otherwise.value(complete)),
            }),
            Self::Set(target, value) => {
                expr(Node::Set { target: target.clone(), value: value.value(complete) })
            }
            Self::Invoke(name, arguments) => expr(Node::Invoke {
                target: NameOrHole::Name(Rc::from(name.as_str())),
                arguments: arguments
                    .iter()
                    .map(|(name, value)| (name.clone(), value.value(complete)))
                    .collect(),
            }),
            Self::MemberCall { name, arguments, .. } => expr(Node::MemberCall {
                member: name.as_str().into(),
                args: arguments.iter().map(|(name, value)| (name.clone(), value.value(complete))).collect(),
            }),
            Self::List { items, .. } => Value::list(items.iter().map(|item| item.value(complete)).collect()),
            Self::Object(object) => object.value(complete),
            Self::Record { required, entries, witness, open, .. } => {
                let mut record = Record::new();
                for (name, value) in entries {
                    record.insert(name.clone(), value.value(complete));
                }
                if *open {
                    if complete {
                        if let Value::Record(witness) = witness {
                            for (name, value) in witness.iter() {
                                if record.get(name).is_none() {
                                    record.insert(name.clone(), value.clone());
                                }
                            }
                        }
                    } else {
                        for name in required.iter() {
                            if record.get(name).is_none() {
                                record.insert(name.clone(), expr(Node::Hole));
                            }
                        }
                    }
                }
                Value::record(record)
            }
            Self::Entry(entry) => expr(Node::Declarations { entries: vec![entry.value(complete)] }),
            Self::Declarations { entries, events, additions, .. } => {
                if let Some(events) = events {
                    let mut entries = events.clone();
                    for draft in additions {
                        if let Self::Entry(entry) = draft {
                            if let Some(index) = entry.position {
                                if let Some(original) = entries.get_mut(index) {
                                    *original = entry.event(complete);
                                }
                            } else {
                                entries.push(entry.event(complete));
                            }
                        }
                    }
                    if entries.is_empty() {
                        return Value::list(Vec::new());
                    }
                    return expr(Node::EventDeclarations { entries });
                }
                let mut entries = entries.clone();
                for addition in additions {
                    if let Self::Entry(entry) = addition {
                        if let Some(index) = entry.position {
                            if let Some(original) = entries.get_mut(index) {
                                *original = entry.value(complete);
                            }
                        } else {
                            entries.push(entry.value(complete));
                        }
                    }
                }
                if entries.is_empty() {
                    Value::record(Record::new())
                } else {
                    expr(Node::Declarations { entries })
                }
            }
        }
    }

    pub fn partial(&self) -> Option<PartialDraft> {
        fn collect(
            root: &Draft,
            draft: &Draft,
            path: &mut Vec<usize>,
            out: &mut Vec<(CompletionSlot, Vec<usize>, Value)>,
        ) -> Option<()> {
            let ast = root.context_path(path)?;
            match draft {
                Draft::Match(matched) => {
                    for (pending, index, seed) in matched.generated_slots() {
                        let mut at = ast.clone();
                        at.push(index);
                        out.push((CompletionSlot::MatchWitness(path.clone(), pending), at, seed));
                    }
                }
                Draft::Hole { seed, .. } => {
                    out.push((CompletionSlot::Editable(path.clone()), ast.clone(), seed.clone()))
                }
                Draft::Object(object) if object.open => {
                    let mut index = object.entries.len();
                    for (name, witness) in object.missing_fields() {
                        let mut at = ast.clone();
                        at.push(index);
                        index += 1;
                        out.push((
                            CompletionSlot::RecordWitnessField(path.clone(), name.clone()),
                            at,
                            witness.clone(),
                        ));
                    }
                    if object.pending_key {
                        let mut at = ast.clone();
                        at.push(index);
                        out.push((CompletionSlot::ObjectWitness(path.clone()), at, object.witness.clone()));
                    }
                }
                Draft::Record { entries, required, witness: Value::Record(witness), open: true, .. } => {
                    let mut index = entries.len();
                    for name in required.iter().filter(|name| !entries.iter().any(|(key, _)| key == *name)) {
                        let mut at = ast.clone();
                        at.push(index);
                        index += 1;
                        out.push((
                            CompletionSlot::RecordWitnessField(path.clone(), name.clone()),
                            at,
                            witness.get(name).cloned().unwrap_or(Value::None),
                        ));
                    }
                }
                _ => {}
            }
            for (index, child) in draft.children().into_iter().enumerate() {
                path.push(index);
                collect(root, child, path, out)?;
                path.pop();
            }
            Some(())
        }
        let mut slots = Vec::new();
        collect(self, self, &mut Vec::new(), &mut slots)?;
        let mut projection = self.clone();
        fn reveal(draft: &mut Draft) {
            if let Draft::Match(matched) = draft {
                matched.partial = true;
            }
            for index in 0..draft.children().len() {
                if let Some(child) = draft.at_mut(&[index]) {
                    reveal(child);
                }
            }
        }
        reveal(&mut projection);
        Some(PartialDraft { value: projection.value(false), slots })
    }

    pub fn complete_slot(&mut self, slot: &CompletionSlot, expected: Type, seed: Value) -> Option<()> {
        match slot {
            CompletionSlot::Editable(path) => {
                let Self::Hole { expected: ty, seed: old, fixed, callbacks, .. } = self.at_mut(path)? else {
                    return None;
                };
                if !*fixed || expected != Type::Any {
                    *ty = expected;
                }
                *old = seed;
                callbacks.clear();
            }
            CompletionSlot::MatchWitness(path, pending) => {
                let Self::Match(matched) = self.at_mut(path)? else { return None };
                if *pending {
                    matched.pending_seed = seed;
                } else {
                    matched.fallback = seed;
                }
            }
            CompletionSlot::ObjectWitness(path) => {
                let Self::Object(object) = self.at_mut(path)? else {
                    return None;
                };
                object.element = expected;
                object.witness = seed;
            }
            CompletionSlot::RecordWitnessField(path, name) => match self.at_mut(path)? {
                Self::Record { witness: Value::Record(record), .. } => {
                    let mut next = (**record).clone();
                    next.insert(name.clone(), seed);
                    *record = Rc::new(next);
                }
                Self::Object(object) => object.complete_field(name, seed)?,
                _ => return None,
            },
        }
        Some(())
    }

    pub fn slot_hint(&self, slot: &CompletionSlot) -> Option<Type> {
        match slot {
            CompletionSlot::Editable(path) => match self.at(path)? {
                Self::Hole { expected, fixed: true, .. } => Some(expected.clone()),
                _ => {
                    let (index, parent) = path.split_last()?;
                    let Self::Object(object) = self.at(parent)? else { return None };
                    let (name, _) = object.entries.get(*index)?;
                    object.field_type(name).cloned()
                }
            },
            CompletionSlot::RecordWitnessField(path, name) => match self.at(path)? {
                Self::Object(object) => object.field_type(name).cloned(),
                _ => None,
            },
            _ => None,
        }
    }

    pub fn slot_constant(&self, slot: &CompletionSlot) -> Option<bool> {
        match slot {
            CompletionSlot::Editable(path) => match self.at(path)? {
                Self::Hole { constant, .. } => Some(*constant),
                _ => None,
            },
            CompletionSlot::MatchWitness(path, _) => match self.at(path)? {
                Self::Match(matched) => Some(matched.constant),
                _ => None,
            },
            CompletionSlot::ObjectWitness(path) => match self.at(path)? {
                Self::Object(object) => Some(object.constant),
                _ => None,
            },
            CompletionSlot::RecordWitnessField(path, _) => match self.at(path)? {
                Self::Record { constant, .. } => Some(*constant),
                Self::Object(object) => Some(object.constant),
                _ => None,
            },
        }
    }

    pub fn text_templates_printable(&self) -> bool {
        if let Self::Text(template) = self
            && !template.printable()
        {
            return false;
        }
        self.children().into_iter().all(Self::text_templates_printable)
    }

    pub fn cursor(&self) -> Option<Cursor> {
        for (index, child) in self.children().into_iter().enumerate() {
            if let Some(mut cursor) = child.cursor() {
                cursor.path.insert(0, index);
                return Some(cursor);
            }
        }
        (matches!(
            self,
            Self::TypeHole(_)
                | Self::Hole { .. }
                | Self::List { open: true, .. }
                | Self::Record { open: true, .. }
                | Self::Declarations { open: true, .. }
        ) || matches!(self, Self::MemberCall { open: true, .. })
            || matches!(self, Self::Entry(entry) if entry.open)
            || matches!(self, Self::Type(ty) if ty.open)
            || matches!(self, Self::Object(object) if object.open)
            || matches!(self, Self::Text(template) if template.open)
            || matches!(self, Self::Match(matched) if matched.open))
        .then(|| Cursor { path: Vec::new() })
    }

    fn children(&self) -> Vec<&Self> {
        match self {
            Self::Unary(_, operand) | Self::Set(_, operand) | Self::Lambda { body: operand, .. } => {
                vec![operand]
            }
            Self::Binary(_, left, right) => vec![left, right],
            Self::Conditional { test, then, otherwise, .. } => vec![test, then, otherwise],
            Self::List { items, .. } => items.iter().collect(),
            Self::Text(template) => template.children(),
            Self::Match(matched) => matched.children(),
            Self::Arguments(arguments) => arguments.iter().collect(),
            Self::Type(ty) => ty.parts.iter().collect(),
            Self::Entry(entry) => entry.children(),
            Self::Object(object) => object.entries.iter().map(|(_, value)| value).collect(),
            Self::Invoke(_, arguments) | Self::MemberCall { arguments, .. } => {
                arguments.iter().map(|(_, value)| value).collect()
            }
            Self::Record { entries, .. } => entries.iter().map(|(_, value)| value).collect(),
            Self::Declarations { additions, .. } => additions.iter().collect(),
            _ => Vec::new(),
        }
    }

    pub fn type_holes(&self) -> Vec<Vec<usize>> {
        fn collect(draft: &Draft, path: &mut Vec<usize>, out: &mut Vec<Vec<usize>>) {
            if matches!(draft, Draft::TypeHole(_)) {
                out.push(path.clone());
            }
            for (index, child) in draft.children().into_iter().enumerate() {
                path.push(index);
                collect(child, path, out);
                path.pop();
            }
        }
        let mut out = Vec::new();
        collect(self, &mut Vec::new(), &mut out);
        out
    }

    /// Only authored union members occupy the generated symbol-name group.
    /// Optional/union syntax does not create another symbol group; generic
    /// containers and unfinished private witnesses do not contribute names.
    pub fn authored_type_members(&self) -> Vec<Value> {
        match self {
            Self::Value(value) => vec![value.clone()],
            Self::Type(ty) if matches!(ty.form, super::TypeForm::Optional | super::TypeForm::Union) => {
                ty.parts.iter().flat_map(Self::authored_type_members).collect()
            }
            _ => Vec::new(),
        }
    }

    pub fn at(&self, path: &[usize]) -> Option<&Self> {
        let Some((index, rest)) = path.split_first() else { return Some(self) };
        self.children().get(*index)?.at(rest)
    }

    /// Translates the draft's editable children to the existing AST child
    /// traversal. Write targets and declaration type nodes are not holes.
    pub fn context_path(&self, path: &[usize]) -> Option<Vec<usize>> {
        let mut out = Vec::new();
        let mut draft = self;
        for index in path {
            let at = match draft {
                Self::Set(..) => index + 1,
                Self::Text(template) => template.context_index(*index)?,
                Self::Match(matched) => matched.context_index(*index)?,
                Self::Declarations { entries, events, additions, .. } => {
                    if let Some(Self::Entry(entry)) = additions.get(*index)
                        && let Some(position) = entry.position
                    {
                        let at = events.as_ref().map_or_else(
                            || {
                                entries
                                    .iter()
                                    .take(position)
                                    .map(|entry| {
                                        usize::from(entry.ty.is_some()) + usize::from(entry.value.is_some())
                                    })
                                    .sum()
                            },
                            |events| {
                                events.iter().take(position).filter(|entry| entry.payload.is_some()).count()
                            },
                        );
                        out.push(at);
                        draft = *draft.children().get(*index)?;
                        continue;
                    }

                    events.as_ref().map_or_else(
                        || {
                            entries
                                .iter()
                                .map(|e| usize::from(e.ty.is_some()) + usize::from(e.value.is_some()))
                                .sum::<usize>()
                        },
                        |events| events.iter().filter(|event| event.payload.is_some()).count(),
                    ) + additions
                        .iter()
                        .take(*index)
                        .map(|draft| match draft {
                            Self::Entry(entry) => entry.nodes(),
                            _ => 0,
                        })
                        .sum::<usize>()
                }
                Self::Entry(_) => {
                    *out.last_mut()? += *index;
                    draft = *draft.children().get(*index)?;
                    continue;
                }
                _ => *index,
            };
            out.push(at);
            draft = *draft.children().get(*index)?;
        }
        Some(out)
    }

    pub fn at_mut(&mut self, path: &[usize]) -> Option<&mut Self> {
        let Some((index, rest)) = path.split_first() else { return Some(self) };
        let child = match self {
            Self::Unary(_, operand) | Self::Set(_, operand) | Self::Lambda { body: operand, .. }
                if *index == 0 =>
            {
                Some(&mut **operand)
            }
            Self::Binary(_, left, _) if *index == 0 => Some(&mut **left),
            Self::Binary(_, _, right) if *index == 1 => Some(&mut **right),
            Self::Conditional { test, .. } if *index == 0 => Some(&mut **test),
            Self::Conditional { then, .. } if *index == 1 => Some(&mut **then),
            Self::Conditional { otherwise, .. } if *index == 2 => Some(&mut **otherwise),
            Self::List { items, .. } => items.get_mut(*index),
            Self::Text(template) => template.child_mut(*index),
            Self::Match(matched) => matched.child_mut(*index),
            Self::Arguments(arguments) => arguments.get_mut(*index),
            Self::Type(ty) => ty.parts.get_mut(*index),
            Self::Entry(entry) => entry.child_mut(*index),
            Self::Object(object) => object.entries.get_mut(*index).map(|(_, value)| value),
            Self::Invoke(_, arguments) | Self::MemberCall { arguments, .. } => {
                arguments.get_mut(*index).map(|(_, value)| value)
            }
            Self::Record { entries, .. } => entries.get_mut(*index).map(|(_, value)| value),
            Self::Declarations { additions, .. } => additions.get_mut(*index),
            _ => None,
        }?;
        child.at_mut(rest)
    }
}
