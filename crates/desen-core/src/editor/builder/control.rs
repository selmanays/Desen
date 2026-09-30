//! Control flow and named contract actions use the ordinary checker's
//! scope, pattern analysis and contract metadata. Only draft structure
//! lives here; witness suffixes never enter the authored value.

use super::*;
use crate::syntax::node::{MatchArm, MatchSubject, NameOrHole};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchPatternForm {
    Alternatives,
    Tuple,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum MatchForm {
    Subject,
    Tuple,
    Guard,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Subject {
    One(Box<Part>),
    Tuple(Box<Part>),
    Guard,
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Control {
    Value(Value),
    Expression(Box<Part>),
    If {
        test: Box<Part>,
        then: Box<Part>,
        otherwise: Option<Box<Part>>,
        closed: bool,
    },
    Match {
        subject: Subject,
        arms: Vec<(Part, Part)>,
        context: Hole,
        closed: bool,
    },
    TupleSubject {
        items: Vec<Part>,
        context: Hole,
        closed: bool,
    },
    Pattern {
        context: Hole,
        tuple: Option<Vec<Type>>,
        alternatives: bool,
    },
    PatternList {
        items: Vec<Part>,
        pattern: Box<Control>,
        closed: bool,
    },
    TuplePattern {
        items: Vec<Part>,
    },
    InvokeTarget(Hole),
    Invoke {
        name: Rc<str>,
        params: Vec<(Rc<str>, Type)>,
        entries: Vec<(Rc<str>, Part)>,
        context: Hole,
        closed: bool,
    },
    Reload,
}

impl Subject {
    fn part(&self) -> Option<&Part> {
        match self {
            Self::One(part) | Self::Tuple(part) => Some(part),
            Self::Guard => None,
        }
    }
    fn part_mut(&mut self) -> Option<&mut Part> {
        match self {
            Self::One(part) | Self::Tuple(part) => Some(part),
            Self::Guard => None,
        }
    }
    fn value(&self) -> MatchSubject {
        match self {
            Self::One(part) => MatchSubject::Subject(part.value()),
            Self::Tuple(part) => {
                let Some(Node::Tuple { items }) = part.value().as_node().cloned() else {
                    return MatchSubject::Tuple(Vec::new());
                };
                MatchSubject::Tuple(items)
            }
            Self::Guard => MatchSubject::Guard,
        }
    }
}

impl Control {
    pub(super) fn any_part_mut(&mut self, visit: &mut dyn FnMut(&mut Part) -> bool) -> bool {
        match self {
            Self::Expression(part) => visit(part),
            Self::If { test, then, otherwise, .. } => {
                visit(test) || visit(then) || otherwise.as_mut().is_some_and(|part| visit(part))
            }
            Self::Match { subject, arms, .. } => {
                subject.part_mut().is_some_and(&mut *visit)
                    || arms.iter_mut().any(|(pattern, value)| visit(pattern) || visit(value))
            }
            Self::TupleSubject { items, .. } | Self::TuplePattern { items } => items.iter_mut().any(visit),
            Self::PatternList { items, pattern, .. } => {
                items.iter_mut().any(&mut *visit) || pattern.any_part_mut(visit)
            }
            Self::Invoke { entries, .. } => entries.iter_mut().any(|(_, part)| visit(part)),
            _ => false,
        }
    }

    pub(super) fn complete(&self) -> bool {
        match self {
            Self::Value(_) => true,
            Self::Expression(part) => part.complete(),
            Self::If { test, then, otherwise, closed } => {
                *closed
                    && test.complete()
                    && then.complete()
                    && otherwise.as_ref().is_none_or(|p| p.complete())
            }
            Self::Match { subject, arms, closed, .. } => {
                *closed
                    && subject.part().is_none_or(Part::complete)
                    && arms.iter().all(|(p, v)| p.complete() && v.complete())
            }
            Self::TupleSubject { items, closed, .. } | Self::PatternList { items, closed, .. } => {
                *closed && items.iter().all(Part::complete)
            }
            Self::TuplePattern { items } => items.iter().all(Part::complete),
            Self::Invoke { entries, closed, .. } => *closed && entries.iter().all(|(_, p)| p.complete()),
            Self::Pattern { .. } | Self::InvokeTarget(_) | Self::Reload => false,
        }
    }

    pub(super) fn active(&self) -> Option<&Part> {
        match self {
            Self::Expression(part) => part.active(),
            Self::If { test, then, otherwise, .. } => test
                .active()
                .or_else(|| then.active())
                .or_else(|| otherwise.as_ref().and_then(|p| p.active())),
            Self::Match { subject, arms, .. } => subject
                .part()
                .and_then(Part::active)
                .or_else(|| arms.iter().find_map(|(p, v)| p.active().or_else(|| v.active()))),
            Self::TupleSubject { items, .. }
            | Self::PatternList { items, .. }
            | Self::TuplePattern { items } => items.iter().find_map(Part::active),
            Self::Invoke { entries, .. } => entries.iter().find_map(|(_, p)| p.active()),
            _ => None,
        }
    }

    pub(super) fn question(&self) -> bool {
        !self.complete() && self.active().is_none()
    }

    pub(super) fn active_mut(&mut self) -> Option<&mut Part> {
        match self {
            Self::Expression(part) => part.active_mut(),
            Self::If { test, then, otherwise, .. } => {
                if !test.complete() {
                    test.active_mut()
                } else if !then.complete() {
                    then.active_mut()
                } else {
                    otherwise.as_mut().and_then(|p| p.active_mut())
                }
            }
            Self::Match { subject, arms, .. } => {
                if subject.part().is_some_and(|p| !p.complete()) {
                    return subject.part_mut().and_then(Part::active_mut);
                }
                let (pattern, value) = arms.iter_mut().find(|(p, v)| !p.complete() || !v.complete())?;
                if !pattern.complete() { pattern.active_mut() } else { value.active_mut() }
            }
            Self::TupleSubject { items, .. }
            | Self::PatternList { items, .. }
            | Self::TuplePattern { items } => {
                items.iter_mut().find(|p| !p.complete()).and_then(Part::active_mut)
            }
            Self::Invoke { entries, .. } => {
                entries.iter_mut().find(|(_, p)| !p.complete()).and_then(|(_, p)| p.active_mut())
            }
            _ => None,
        }
    }

    pub(super) fn value(&self) -> Value {
        if let Self::Value(value) = self {
            return value.clone();
        }
        if let Self::Expression(part) = self {
            return part.value();
        }
        expr(match self {
            Self::Value(_) | Self::Expression(_) => unreachable!(),
            Self::If { test, then, otherwise, .. } => Node::If {
                test: test.value(),
                then: then.value(),
                otherwise: otherwise.as_ref().map(|p| p.value()),
            },
            Self::Match { subject, arms, .. } => Node::Match {
                subject: subject.value(),
                arms: arms.iter().map(|(p, v)| MatchArm { pattern: p.value(), value: v.value() }).collect(),
            },
            Self::TupleSubject { items, .. } | Self::TuplePattern { items } => {
                Node::Tuple { items: items.iter().map(Part::value).collect() }
            }
            Self::PatternList { items, .. } => Node::Alt { options: items.iter().map(Part::value).collect() },
            Self::Invoke { name, entries, .. } => Node::Invoke {
                target: NameOrHole::Name(name.clone()),
                arguments: entries.iter().map(|(name, p)| (name.clone(), p.value())).collect(),
            },
            Self::InvokeTarget(_) => Node::Invoke { target: NameOrHole::Hole, arguments: Vec::new() },
            Self::Reload => Node::Reload { source: NameOrHole::Hole },
            Self::Pattern { .. } => Node::Hole,
        })
    }
}

fn boxed(control: Control) -> Part {
    Part::Control(Box::new(control))
}

fn child(ty: Type) -> Hole {
    Hole {
        ty,
        whole: false,
        test: false,
        constant: false,
        action_item: false,
        lvalue: false,
        scalar: false,
        write_rhs: false,
        functions: Vec::new(),
        record_only: false,
        input_formats: Vec::new(),
        result_hints: Vec::new(),
        hints: Vec::new(),
    }
}

pub(super) fn form(form: ValueForm, context: &Hole) -> Option<Part> {
    if context.constant || context.lvalue || !context.functions.is_empty() {
        return None;
    }
    Some(boxed(match form {
        ValueForm::If if context.ty == Type::Action => Control::If {
            test: Box::new(Part::Hole(Hole { test: true, ..child(Type::Boolean) })),
            then: Box::new(Part::Hole(child(Type::Action))),
            otherwise: None,
            closed: false,
        },
        ValueForm::Match | ValueForm::TupleMatch | ValueForm::GuardMatch => {
            let form = match form {
                ValueForm::Match => MatchForm::Subject,
                ValueForm::TupleMatch => MatchForm::Tuple,
                _ => MatchForm::Guard,
            };
            let subject = match form {
                MatchForm::Subject => Subject::One(Box::new(Part::Hole(child(Type::Any)))),
                MatchForm::Tuple => Subject::Tuple(Box::new(boxed(Control::TupleSubject {
                    items: Vec::new(),
                    context: child(Type::Any),
                    closed: false,
                }))),
                MatchForm::Guard => Subject::Guard,
            };
            Control::Match { subject, arms: Vec::new(), context: child(context.ty.clone()), closed: false }
        }
        ValueForm::Invoke if context.ty == Type::Action || context.write_rhs => {
            Control::InvokeTarget(context.clone())
        }
        ValueForm::Reload if context.ty == Type::Action => Control::Reload,
        _ => return None,
    }))
}

fn invocations(
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    scope: &EditorScope,
) -> Vec<crate::check::EditorInvocation> {
    let line = &draft.state.line;
    crate::check::editor_invocations(types, &line.thing.identity(), &line.key, scope)
}

fn source_choices(draft: &ValueDraft, types: &EditorContext<'_>, scope: &EditorScope) -> Vec<Value> {
    let line = &draft.state.line;
    crate::check::editor_reload_sources(types, &line.thing.identity(), &line.key, scope)
}

fn pattern(
    draft: &ValueDraft,
    subject: &Subject,
    types: &EditorContext<'_>,
    scope: &EditorScope,
) -> Option<Control> {
    let line = &draft.state.line;
    let infer = |value: &Value| {
        crate::check::editor_infer(types, &line.thing.identity(), &line.key, scope, value).map(|r| r.ty)
    };
    let (ty, tuple, guard) = match subject.value() {
        MatchSubject::Subject(value) => (infer(&value)?, None, false),
        MatchSubject::Tuple(items) => {
            (Type::Any, Some(items.iter().map(infer).collect::<Option<Vec<_>>>()?), false)
        }
        MatchSubject::Guard => (Type::Boolean, None, true),
    };
    Some(Control::Pattern {
        context: Hole { test: guard, constant: !guard, ..child(ty) },
        tuple,
        alternatives: true,
    })
}

pub(super) fn apply(
    control: &mut Box<Control>,
    pick: &Pick,
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    scope: &EditorScope,
) -> Result<(), Rejection> {
    match (&mut **control, pick) {
        (Control::If { otherwise, closed, .. }, Pick::Field(name)) if name == "else" => {
            let context = child(Type::Action);
            *otherwise = Some(Box::new(Part::Hole(context)));
            *closed = false;
        }
        (Control::If { closed, .. } | Control::Match { closed, .. }, Pick::Finish) => *closed = true,
        (Control::Match { subject, arms, context, .. }, Pick::AddItem) => {
            let pattern = pattern(draft, subject, types, scope)
                .ok_or_else(|| Rejection::new("The match subject has no resolved type."))?;
            arms.push((boxed(pattern), Part::Hole(context.clone())));
        }
        (Control::TupleSubject { items, context, .. }, Pick::AddItem) => {
            items.push(Part::Hole(context.clone()))
        }
        (Control::TupleSubject { closed, items, .. }, Pick::Finish) if items.len() >= 2 => *closed = true,
        (Control::Pattern { .. }, Pick::Value(value)) => {
            *control = Box::new(Control::Value(value.clone()));
        }
        (Control::Pattern { .. }, Pick::Form(ValueForm::Pattern(MatchPatternForm::Alternatives))) => {
            let mut pattern = (**control).clone();
            if let Control::Pattern { alternatives, .. } = &mut pattern {
                *alternatives = false;
            }
            *control = Box::new(Control::PatternList {
                items: Vec::new(),
                pattern: Box::new(pattern),
                closed: false,
            });
        }
        (
            Control::Pattern { tuple: Some(types), .. },
            Pick::Form(ValueForm::Pattern(MatchPatternForm::Tuple)),
        ) => {
            *control = Box::new(Control::TuplePattern {
                items: types
                    .iter()
                    .map(|ty| {
                        boxed(Control::Pattern {
                            context: child(ty.clone()),
                            tuple: None,
                            alternatives: true,
                        })
                    })
                    .collect(),
            });
        }
        (Control::Pattern { context, .. }, Pick::Form(form))
            if context.test || *form == ValueForm::Symbol =>
        {
            let part = form_part(*form, context, types)
                .ok_or_else(|| Rejection::new("The form does not make a match test."))?;
            *control = Box::new(Control::Expression(Box::new(part)));
        }
        (Control::PatternList { items, pattern, .. }, Pick::AddItem) => {
            items.push(boxed((**pattern).clone()))
        }
        (Control::PatternList { items, closed, .. }, Pick::Finish) if items.len() >= 2 => *closed = true,
        (Control::InvokeTarget(context), Pick::ContractAction(name)) => {
            let (name, params) = invocations(draft, types, scope)
                .into_iter()
                .find(|(action, _)| &**action == name)
                .ok_or_else(|| Rejection::new("The contract action is unavailable."))?;
            *control = Box::new(Control::Invoke {
                name,
                params,
                entries: Vec::new(),
                context: context.clone(),
                closed: false,
            });
        }
        (Control::Invoke { params, entries, .. }, Pick::Field(name)) => {
            let (name, ty) = params
                .iter()
                .find(|(param, _)| &**param == name && !entries.iter().any(|(n, _)| n == param))
                .ok_or_else(|| Rejection::new("The contract parameter is unavailable."))?;
            entries.push((name.clone(), Part::Hole(child(ty.clone()))));
        }
        (Control::Invoke { params, entries, closed, .. }, Pick::Finish)
            if required_filled(params, entries, types) =>
        {
            *closed = true
        }
        (Control::Reload, Pick::Value(value)) if source_choices(draft, types, scope).contains(value) => {
            let Some(Node::Var { name }) = value.as_node() else {
                return Err(Rejection::new("Reload needs a declared source."));
            };
            *control =
                Box::new(Control::Value(expr(Node::Reload { source: NameOrHole::Name(name.clone()) })));
        }
        _ => return Err(Rejection::new("The choice does not fill this control part.")),
    }
    Ok(())
}

fn required_filled(
    params: &[(Rc<str>, Type)],
    entries: &[(Rc<str>, Part)],
    types: &EditorContext<'_>,
) -> bool {
    params
        .iter()
        .all(|(name, ty)| assignable(&Type::None, ty, types) || entries.iter().any(|(n, _)| n == name))
}

pub(super) fn choices(
    draft: &ValueDraft,
    control: &Control,
    types: &EditorContext<'_>,
    scope: &EditorScope,
) -> Vec<Choice> {
    let choice = |label: &str, pick| Choice { label: label.into(), pick };
    match control {
        Control::If { otherwise, .. } => {
            let mut out = Vec::new();
            if otherwise.is_none() {
                out.push(choice("else", Pick::Field("else".into())))
            }
            out.push(choice("finish", Pick::Finish));
            out
        }
        Control::Match { .. } | Control::TupleSubject { .. } | Control::PatternList { .. } => {
            vec![choice("add item", Pick::AddItem), choice("finish", Pick::Finish)]
        }
        Control::Pattern { context, tuple, alternatives } => {
            let mut out = vec![choice("_", Pick::Value(expr(Node::Wild)))];
            if tuple.is_some() {
                out.push(choice(
                    ValueForm::Pattern(MatchPatternForm::Tuple).label(),
                    Pick::Form(ValueForm::Pattern(MatchPatternForm::Tuple)),
                ));
            } else {
                for candidate in literals(draft, context, types) {
                    out.push(match candidate {
                        Candidate::Value(value) => value_choice(&draft.state.line.key, value),
                        Candidate::Input(input) => {
                            Choice { label: input.kind.label(), pick: Pick::Input(input) }
                        }
                    });
                }
                if context.test {
                    out.extend(
                        reads(draft, context, types, scope)
                            .into_iter()
                            .map(|v| value_choice(&draft.state.line.key, v)),
                    );
                    out.extend(
                        [ValueForm::Read, ValueForm::Call, ValueForm::Conditional]
                            .into_iter()
                            .chain(operator_forms())
                            .filter(|f| form_part(*f, context, types).is_some())
                            .map(|f| choice(f.label(), Pick::Form(f))),
                    );
                } else {
                    if form_part(ValueForm::Symbol, context, types).is_some() {
                        out.push(choice(ValueForm::Symbol.label(), Pick::Form(ValueForm::Symbol)));
                    }
                    let builtins = [
                        "boolean", "number", "text", "color", "length", "duration", "time", "angle",
                        "symbol", "path", "thing", "image", "vector", "font", "file",
                    ];
                    let type_values = builtins
                        .into_iter()
                        .map(|name| expr(Node::TBuiltin { name: name.into(), args: Vec::new() }))
                        .chain(
                            types
                                .local_names()
                                .map(|name| expr(Node::TNamed { package: None, name: name.into() })),
                        )
                        .chain(types.engine().names().map(|name| {
                            expr(Node::TNamed { package: Some("desen".into()), name: name.into() })
                        }));
                    for ty in type_values {
                        let value = expr(Node::TypeTest { ty });
                        if let Some(label) = crate::syntax::printer::format_pattern(&value) {
                            out.push(Choice { label, pick: Pick::Value(value) });
                        }
                    }
                }
            }
            if *alternatives && !context.test {
                out.push(choice(
                    ValueForm::Pattern(MatchPatternForm::Alternatives).label(),
                    Pick::Form(ValueForm::Pattern(MatchPatternForm::Alternatives)),
                ))
            }
            out
        }
        Control::InvokeTarget(_) => invocations(draft, types, scope)
            .into_iter()
            .map(|(name, _)| choice(&name, Pick::ContractAction(name.to_string())))
            .collect(),
        Control::Invoke { params, entries, .. } => params
            .iter()
            .filter(|(name, _)| !entries.iter().any(|(n, _)| n == name))
            .map(|(name, _)| {
                choice(
                    &if &**name == "finish" { "<parameter finish>".into() } else { name.to_string() },
                    Pick::Field(name.to_string()),
                )
            })
            .chain(std::iter::once(choice("finish", Pick::Finish)))
            .collect(),
        Control::Reload => source_choices(draft, types, scope)
            .into_iter()
            .map(|value| value_choice(&draft.state.line.key, value))
            .collect(),
        Control::TuplePattern { .. } | Control::Value(_) | Control::Expression(_) => Vec::new(),
    }
}

fn match_scope(
    base: &EditorScope,
    subject: &MatchSubject,
    arms: &[(Part, Part)],
    index: usize,
) -> EditorScope {
    let mut scope = base.clone();
    scope.push_match(subject.clone(), arms.iter().take(index + 1).map(|(p, _)| p.value()).collect(), index);
    scope
}

pub(super) fn walk_scope(control: &Control, scope: &mut EditorScope, walk: fn(&Part, &mut EditorScope)) {
    match control {
        Control::Expression(part) => walk(part, scope),
        Control::If { test, then, otherwise, .. } => {
            if !test.complete() {
                walk(test, scope)
            } else if !then.complete() {
                scope.push((test.value(), true));
                walk(then, scope)
            } else if let Some(otherwise) = otherwise.as_ref().filter(|p| !p.complete()) {
                scope.push((test.value(), false));
                walk(otherwise, scope)
            }
        }
        Control::Match { subject, arms, .. } => {
            if let Some(part) = subject.part().filter(|p| !p.complete()) {
                walk(part, scope)
            } else if let Some((i, (pattern, value))) =
                arms.iter().enumerate().find(|(_, (p, v))| !p.complete() || !v.complete())
            {
                if !pattern.complete() {
                    if matches!(subject, Subject::Guard) {
                        scope.push_match(
                            subject.value(),
                            arms.iter().take(i).map(|(p, _)| p.value()).collect(),
                            i,
                        );
                    }
                    walk(pattern, scope)
                } else {
                    *scope = match_scope(scope, &subject.value(), arms, i);
                    walk(value, scope)
                }
            }
        }
        Control::TupleSubject { items, .. }
        | Control::PatternList { items, .. }
        | Control::TuplePattern { items } => {
            if let Some(part) = items.iter().find(|p| !p.complete()) {
                walk(part, scope)
            }
        }
        Control::Invoke { entries, .. } => {
            if let Some((_, p)) = entries.iter().find(|(_, p)| !p.complete()) {
                walk(p, scope)
            }
        }
        _ => {}
    }
}

pub(super) fn refresh(
    control: &mut Control,
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    scope: &EditorScope,
) {
    match control {
        Control::Expression(part) => refresh_operands(part, draft, types, scope),
        Control::If { test, then, otherwise, .. } => {
            refresh_operands(test, draft, types, scope);
            if test.complete() {
                let mut inner = scope.clone();
                inner.push((test.value(), true));
                refresh_operands(then, draft, types, &inner);
                if let Some(otherwise) = otherwise {
                    inner.pop();
                    inner.push((test.value(), false));
                    refresh_operands(otherwise, draft, types, &inner)
                }
            }
        }
        Control::Match { subject, arms, .. } => {
            if let Some(part) = subject.part_mut() {
                refresh_operands(part, draft, types, scope)
            }
            if subject.part().is_none_or(Part::complete) {
                let value = subject.value();
                let mut joined = Vec::new();
                for i in 0..arms.len() {
                    let inner = match_scope(scope, &value, arms, i);
                    refresh_operands(&mut arms[i].0, draft, types, scope);
                    if arms[i].0.complete() {
                        open_records::inherit_scoped(&mut arms[i].1, draft, types, &joined);
                        refresh_operands(&mut arms[i].1, draft, types, &inner);
                        if arms[i].1.complete() {
                            joined.push((arms[i].1.value(), inner));
                        }
                    }
                }
            }
        }
        Control::TupleSubject { items, .. }
        | Control::PatternList { items, .. }
        | Control::TuplePattern { items } => {
            items.iter_mut().for_each(|p| refresh_operands(p, draft, types, scope))
        }
        Control::Invoke { entries, .. } => {
            entries.iter_mut().for_each(|(_, p)| refresh_operands(p, draft, types, scope))
        }
        _ => {}
    }
}

pub(super) fn completions(
    draft: &ValueDraft,
    control: &Control,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    seen: &mut Search,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    match control {
        Control::Value(value) => accept(value.clone()),
        Control::Expression(part) => super::completions(draft, part, types, scope, seen, accept),
        Control::If { test, then, otherwise, closed } => {
            let inherited = seen.clone();
            super::completions(draft, test, types, scope, seen, &mut |test| {
                let mut yes = scope.clone();
                yes.push((test.clone(), true));
                let prefix = |then| {
                    boxed(Control::If {
                        test: Box::new(Part::Value(test.clone())),
                        then: Box::new(then),
                        otherwise: otherwise.clone(),
                        closed: *closed,
                    })
                };
                let witness = witness_part(draft, &boxed(control.clone()), prefix((**then).clone()));
                super::completions(&witness, then, types, &yes, &mut inherited.clone(), &mut |then| {
                    if let Some(otherwise) = otherwise {
                        let mut no = scope.clone();
                        no.push((test.clone(), false));
                        let witness =
                            witness_part(draft, &boxed(control.clone()), prefix(Part::Value(then.clone())));
                        super::completions(
                            &witness,
                            otherwise,
                            types,
                            &no,
                            &mut inherited.clone(),
                            &mut |otherwise| {
                                accept(expr(Node::If {
                                    test: test.clone(),
                                    then: then.clone(),
                                    otherwise: Some(otherwise),
                                }))
                            },
                        )
                    } else {
                        accept(expr(Node::If { test: test.clone(), then, otherwise: None }))
                    }
                })
            })
        }
        Control::Match { subject, arms, context, closed } => {
            let mut accept_subject = |subject: MatchSubject| {
                complete_arms(
                    draft,
                    &boxed(control.clone()),
                    &subject,
                    arms,
                    context,
                    *closed,
                    types,
                    scope,
                    &mut seen.clone(),
                    &mut Vec::new(),
                    accept,
                )
            };
            match subject {
                Subject::Guard => accept_subject(MatchSubject::Guard),
                Subject::One(part) => {
                    super::completions(draft, part, types, scope, &mut seen.fresh(), &mut |value| {
                        accept_subject(MatchSubject::Subject(value))
                    })
                }
                Subject::Tuple(part) => {
                    super::completions(draft, part, types, scope, &mut seen.fresh(), &mut |value| {
                        let Some(Node::Tuple { items }) = value.as_node() else { return false };
                        accept_subject(MatchSubject::Tuple(items.clone()))
                    })
                }
            }
        }
        Control::TupleSubject { items, context, closed } => {
            let sequence =
                |items| boxed(Control::TupleSubject { items, context: context.clone(), closed: *closed });
            if items.len() >= 2
                && sequence_parts(
                    draft,
                    &boxed(control.clone()),
                    items,
                    false,
                    &sequence,
                    types,
                    scope,
                    seen,
                    &mut Vec::new(),
                    &mut |items| accept(expr(Node::Tuple { items })),
                )
            {
                return true;
            }
            if !closed {
                let mut items = items.clone();
                while items.len() < 2 {
                    items.push(Part::Hole(context.clone()));
                }
                return sequence_parts(
                    draft,
                    &boxed(control.clone()),
                    &items,
                    false,
                    &sequence,
                    types,
                    scope,
                    seen,
                    &mut Vec::new(),
                    &mut |items| accept(expr(Node::Tuple { items })),
                );
            }
            false
        }
        Control::Pattern { context, .. } => {
            if accept(expr(Node::Wild)) {
                return true;
            }
            for candidate in literals(draft, context, types) {
                let values = match candidate {
                    Candidate::Value(v) => vec![v],
                    Candidate::Input(input) => input_samples(draft, &input, Some(context), types),
                };
                if values.into_iter().any(&mut *accept) {
                    return true;
                }
            }
            false
        }
        Control::PatternList { items, pattern, closed } => {
            let sequence =
                |items| boxed(Control::PatternList { items, pattern: pattern.clone(), closed: *closed });
            if items.len() >= 2
                && sequence_parts(
                    draft,
                    &boxed(control.clone()),
                    items,
                    false,
                    &sequence,
                    types,
                    scope,
                    seen,
                    &mut Vec::new(),
                    &mut |options| accept(expr(Node::Alt { options })),
                )
            {
                return true;
            }
            if !closed {
                let mut items = items.clone();
                while items.len() < 2 {
                    items.push(boxed((**pattern).clone()));
                }
                return sequence_parts(
                    draft,
                    &boxed(control.clone()),
                    &items,
                    false,
                    &sequence,
                    types,
                    scope,
                    seen,
                    &mut Vec::new(),
                    &mut |options| accept(expr(Node::Alt { options })),
                );
            }
            false
        }
        Control::TuplePattern { items } => {
            let sequence = |items| boxed(Control::TuplePattern { items });
            sequence_parts(
                draft,
                &boxed(control.clone()),
                items,
                false,
                &sequence,
                types,
                scope,
                seen,
                &mut Vec::new(),
                &mut |items| accept(expr(Node::Tuple { items })),
            )
        }
        Control::InvokeTarget(context) => {
            invocations(draft, types, scope).into_iter().any(|(name, params)| {
                let next = Control::Invoke {
                    name,
                    params,
                    entries: Vec::new(),
                    context: context.clone(),
                    closed: false,
                };
                let witness = witness_part(draft, &boxed(control.clone()), boxed(next.clone()));
                self::completions(&witness, &next, types, scope, seen, accept)
            })
        }
        Control::Invoke { name, params, entries, context, closed } => {
            let mut entries = entries.clone();
            if !closed {
                for (name, ty) in params.iter().filter(|(_, ty)| !assignable(&Type::None, ty, types)) {
                    if !entries.iter().any(|(n, _)| n == name) {
                        entries.push((name.clone(), Part::Hole(child(ty.clone()))))
                    }
                }
            } else if !required_filled(params, &entries, types) {
                return false;
            }
            let names: Vec<_> = entries.iter().map(|(n, _)| n.clone()).collect();
            let parts: Vec<_> = entries.into_iter().map(|(_, p)| p).collect();
            sequence_parts(
                draft,
                &boxed(control.clone()),
                &parts,
                false,
                &|parts| {
                    boxed(Control::Invoke {
                        name: name.clone(),
                        params: params.clone(),
                        entries: names.iter().cloned().zip(parts).collect(),
                        context: context.clone(),
                        closed: *closed,
                    })
                },
                types,
                scope,
                seen,
                &mut Vec::new(),
                &mut |values| {
                    let value = expr(Node::Invoke {
                        target: NameOrHole::Name(name.clone()),
                        arguments: names.iter().cloned().zip(values).collect(),
                    });
                    (!context.write_rhs || expression_valid(draft, types, &value, context, scope))
                        && accept(value)
                },
            )
        }
        Control::Reload => source_choices(draft, types, scope).into_iter().any(|value| {
            let Some(Node::Var { name }) = value.as_node() else { return false };
            accept(expr(Node::Reload { source: NameOrHole::Name(name.clone()) }))
        }),
    }
}

#[allow(clippy::too_many_arguments)]
fn complete_arms(
    draft: &ValueDraft,
    origin: &Part,
    subject: &MatchSubject,
    remaining: &[(Part, Part)],
    context: &Hole,
    closed: bool,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    seen: &mut Search,
    arms: &mut Vec<MatchArm>,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    let prefix = |arms: &[MatchArm], rest: Vec<(Part, Part)>| {
        let subject = match subject {
            MatchSubject::Subject(value) => Subject::One(Box::new(Part::Value(value.clone()))),
            MatchSubject::Tuple(items) => {
                Subject::Tuple(Box::new(Part::Value(expr(Node::Tuple { items: items.clone() }))))
            }
            MatchSubject::Guard => Subject::Guard,
        };
        boxed(Control::Match {
            subject,
            arms: arms
                .iter()
                .map(|arm| (Part::Value(arm.pattern.clone()), Part::Value(arm.value.clone())))
                .chain(rest)
                .collect(),
            context: context.clone(),
            closed,
        })
    };
    let Some(((pattern, body), rest)) = remaining.split_first() else {
        let value = expr(Node::Match { subject: subject.clone(), arms: arms.clone() });
        if expression_valid(draft, types, &value, context, scope) && accept(value) {
            return true;
        }
        if !closed {
            let mut inner = scope.clone();
            inner.push_match(
                subject.clone(),
                arms.iter().map(|arm| arm.pattern.clone()).chain(std::iter::once(expr(Node::Wild))).collect(),
                arms.len(),
            );
            let part = Part::Hole(context.clone());
            let witness = witness_part(
                draft,
                origin,
                prefix(arms, vec![(Part::Value(expr(Node::Wild)), part.clone())]),
            );
            return super::completions(&witness, &part, types, &inner, seen, &mut |value| {
                let mut arms = arms.clone();
                arms.push(MatchArm { pattern: expr(Node::Wild), value });
                let value = expr(Node::Match { subject: subject.clone(), arms });
                expression_valid(draft, types, &value, context, scope) && accept(value)
            });
        }
        return false;
    };
    let mut pattern_scope = scope.clone();
    if matches!(subject, MatchSubject::Guard) {
        pattern_scope.push_match(
            subject.clone(),
            arms.iter().map(|arm| arm.pattern.clone()).collect(),
            arms.len(),
        );
    }
    let witness = witness_part(draft, origin, prefix(arms, remaining.to_vec()));
    super::completions(&witness, pattern, types, &pattern_scope, &mut seen.clone(), &mut |pattern| {
        let patterns: Vec<_> =
            arms.iter().map(|a| a.pattern.clone()).chain(std::iter::once(pattern.clone())).collect();
        let line = &draft.state.line;
        if !crate::check::editor_match_patterns_valid(
            types,
            &line.thing.identity(),
            &line.key,
            scope,
            subject,
            &patterns,
        ) {
            return false;
        }
        let mut inner = scope.clone();
        inner.push_match(subject.clone(), patterns, arms.len());
        let mut next = vec![(Part::Value(pattern.clone()), body.clone())];
        next.extend_from_slice(rest);
        let witness = witness_part(draft, origin, prefix(arms, next));
        super::completions(&witness, body, types, &inner, &mut seen.clone(), &mut |value| {
            arms.push(MatchArm { pattern: pattern.clone(), value });
            let accepted = complete_arms(
                draft, origin, subject, rest, context, closed, types, scope, seen, arms, accept,
            );
            arms.pop();
            accepted
        })
    })
}
