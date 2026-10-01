//! Lexical action locals and custom event payloads use the ordinary checker.

use super::*;
use crate::syntax::node::NameOrHole;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Effects {
    LetName,
    Let { name: Rc<str>, value: Box<Part> },
    EmitName,
    Emit { name: Rc<str>, ty: Option<Type>, payload: Option<Box<Part>>, closed: bool },
}

impl Effects {
    pub(super) fn complete(&self) -> bool {
        match self {
            Self::Let { value, .. } => value.complete(),
            Self::Emit { payload, closed, .. } => *closed || payload.as_ref().is_some_and(|p| p.complete()),
            Self::LetName | Self::EmitName => false,
        }
    }

    pub(super) fn expression(&self) -> Option<&Part> {
        match self {
            Self::Let { value, .. } => Some(value),
            Self::Emit { payload, .. } => payload.as_deref(),
            _ => None,
        }
    }

    pub(super) fn expression_mut(&mut self) -> Option<&mut Part> {
        match self {
            Self::Let { value, .. } => Some(value),
            Self::Emit { payload, .. } => payload.as_deref_mut(),
            _ => None,
        }
    }

    pub(super) fn value(&self) -> Value {
        match self {
            Self::Let { name, value } => expr(Node::Let { name: name.clone(), value: value.value() }),
            Self::Emit { name, payload, .. } => expr(Node::Emit {
                event: NameOrHole::Name(name.clone()),
                payload: payload.as_ref().map(|p| p.value()),
            }),
            Self::LetName | Self::EmitName => hole(),
        }
    }

    pub(super) fn name_sample(&self, draft: &ValueDraft) -> Option<Pick> {
        matches!(self, Self::LetName).then(|| Pick::Name(fresh_name(draft)))
    }

    pub(super) fn choices(
        &self,
        draft: &ValueDraft,
        types: &EditorContext<'_>,
        scope: &EditorScope,
    ) -> Vec<Choice> {
        let choice = |label: String, pick| Choice { label, pick };
        match self {
            Self::LetName => {
                let name = fresh_name(draft);
                vec![
                    choice(format!("${name}"), Pick::Name(name)),
                    choice(
                        "<name>".into(),
                        Pick::Input(Input {
                            kind: super::super::InputKind::Name,
                            key: String::new(),
                            range: None,
                        }),
                    ),
                ]
            }
            Self::EmitName => emissions(draft, types, scope)
                .into_iter()
                .map(|(name, _)| choice(name.to_string(), Pick::Name(name.to_string())))
                .collect(),
            Self::Emit { ty: Some(_), .. } => vec![
                choice("payload".into(), Pick::Field("payload".into())),
                choice("without payload".into(), Pick::Finish),
            ],
            _ => Vec::new(),
        }
    }

    pub(super) fn apply(
        &mut self,
        draft: &ValueDraft,
        types: &EditorContext<'_>,
        scope: &EditorScope,
        pick: &Pick,
    ) -> Result<(), Rejection> {
        match (&mut *self, pick) {
            (Self::LetName, Pick::Name(name))
                if crate::syntax::lexer::is_var_name(name) && !name_taken(draft, name) =>
            {
                *self = Self::Let {
                    name: name.as_str().into(),
                    value: Box::new(operand(Type::Any, true, false)),
                };
            }
            (Self::EmitName, Pick::Name(chosen)) => {
                let (name, ty) = emissions(draft, types, scope)
                    .into_iter()
                    .find(|(name, _)| name.as_ref() == chosen)
                    .ok_or_else(refused)?;
                let closed = ty.is_none();
                *self = Self::Emit { name, ty, payload: None, closed };
            }
            (Self::Emit { ty: Some(ty), payload, .. }, Pick::Field(name)) if name == "payload" => {
                *payload = Some(Box::new(operand(ty.clone(), false, true)));
            }
            (Self::Emit { closed, .. }, Pick::Finish) => *closed = true,
            _ => return Err(refused()),
        }
        Ok(())
    }
}

fn refused() -> Rejection {
    Rejection::new("The choice does not fill this action part.")
}

pub(super) fn form(form: ValueForm, context: &Hole) -> Option<Part> {
    if context.ty != Type::Action || context.constant || context.lvalue || !context.functions.is_empty() {
        return None;
    }
    Some(Part::Effects(Box::new(match form {
        ValueForm::Let => Effects::LetName,
        ValueForm::Emit => Effects::EmitName,
        _ => return None,
    })))
}

fn operand(ty: Type, write_rhs: bool, record_only: bool) -> Part {
    Part::Hole(Hole {
        ty,
        constant: false,
        test: false,
        whole: false,
        action_item: false,
        lvalue: false,
        scalar: false,
        write_rhs,
        hints: Vec::new(),
        functions: Vec::new(),
        record_only,
        input_formats: Vec::new(),
        result_hints: Vec::new(),
    })
}

fn fresh_name(draft: &ValueDraft) -> String {
    let mut taken = crate::editor::tree::tree(&draft.state.baseline, &draft.state.line.thing)
        .map(crate::editor::names::var_names)
        .unwrap_or_default();
    crate::editor::names::var_names_value(&draft.value(), &mut taken);
    let mut n = 1;
    loop {
        let name = format!("let{n}");
        if !taken.contains(&name) {
            return name;
        }
        n += 1;
    }
}

fn emissions(
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    scope: &EditorScope,
) -> Vec<(Rc<str>, Option<Type>)> {
    let line = &draft.state.line;
    crate::check::editor_emissions(types, &line.thing.identity(), &line.key, scope)
}

pub(super) fn complete(
    effects: &Effects,
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    seen: &mut Search,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    let origin = Part::Effects(Box::new(effects.clone()));
    let with = |next: &Effects| witness_part(draft, &origin, Part::Effects(Box::new(next.clone())));
    match effects {
        Effects::LetName => {
            let next = Effects::Let {
                name: fresh_name(draft).into(),
                value: Box::new(operand(Type::Any, true, false)),
            };
            complete(&next, &with(&next), types, scope, seen, accept)
        }
        Effects::Let { name, value } => completions(draft, value, types, scope, seen, &mut |value| {
            accept(expr(Node::Let { name: name.clone(), value }))
        }),
        Effects::EmitName => emissions(draft, types, scope).into_iter().any(|(name, ty)| {
            let next = Effects::Emit { name, ty, payload: None, closed: false };
            complete(&next, &with(&next), types, scope, seen, accept)
        }),
        Effects::Emit { name, ty, payload, closed } => {
            let emit = |payload| expr(Node::Emit { event: NameOrHole::Name(name.clone()), payload });
            if let Some(payload) = payload {
                return completions(draft, payload, types, scope, seen, &mut |payload| {
                    accept(emit(Some(payload)))
                });
            }
            if accept(emit(None)) {
                return true;
            }
            !closed
                && ty.as_ref().is_some_and(|ty| {
                    let payload = operand(ty.clone(), false, true);
                    let next = Effects::Emit {
                        name: name.clone(),
                        ty: Some(ty.clone()),
                        payload: Some(Box::new(payload.clone())),
                        closed: *closed,
                    };
                    completions(&with(&next), &payload, types, scope, seen, &mut |payload| {
                        accept(emit(Some(payload)))
                    })
                })
        }
    }
}
