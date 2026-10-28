use super::draft::Draft;
use super::{BuilderChoice, BuilderPick, ValueBuilder};
use crate::editor::{InputKind, Pick, Rejection};
use crate::syntax::node::{MatchArm, MatchSubject, Node, expr};
use crate::types::Type;
use crate::value::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MatchForm {
    Subject,
    Tuple,
    Guard,
}

#[derive(Debug, Clone)]
pub(super) enum Shape {
    One(Type),
    Tuple(Vec<Type>),
}

#[derive(Debug, Clone)]
enum Pattern {
    Hole(Shape),
    Value(Value),
    Tuple(Vec<Pattern>),
    Alternatives { items: Vec<Pattern>, shape: Shape, open: bool },
}

impl Pattern {
    fn value(&self, complete: bool) -> Value {
        match self {
            Self::Hole(_) => expr(if complete { Node::Wild } else { Node::Hole }),
            Self::Value(value) => value.clone(),
            Self::Tuple(items) => {
                expr(Node::Tuple { items: items.iter().map(|p| p.value(complete)).collect() })
            }
            Self::Alternatives { items, .. } => {
                expr(Node::Alt { options: items.iter().map(|p| p.value(complete)).collect() })
            }
        }
    }
    fn current(&self) -> Option<&Self> {
        match self {
            Self::Hole(_) => Some(self),
            Self::Tuple(items) => items.iter().find_map(Self::current),
            Self::Alternatives { items, open, .. } => {
                items.iter().find_map(Self::current).or_else(|| open.then_some(self))
            }
            _ => None,
        }
    }
    fn current_mut(&mut self) -> Option<&mut Self> {
        let own = match &*self {
            Self::Hole(_) => true,
            Self::Alternatives { items, open, .. } => *open && items.iter().all(|p| p.current().is_none()),
            _ => false,
        };
        if own {
            return Some(self);
        }
        match self {
            Self::Tuple(items) | Self::Alternatives { items, .. } => {
                items.iter_mut().find_map(Self::current_mut)
            }
            _ => None,
        }
    }
    fn choose(&mut self, pick: &BuilderPick) -> Result<(), Rejection> {
        let invalid = || Rejection::new("This answer does not complete the current pattern.");
        let active = self.current_mut().ok_or_else(invalid)?;
        match (&*active, pick) {
            (Self::Hole(_), BuilderPick::Pattern(value)) => *active = Self::Value(value.clone()),
            (Self::Hole(Shape::Tuple(types)), BuilderPick::PatternTuple) => {
                *active = Self::Tuple(types.iter().cloned().map(|ty| Self::Hole(Shape::One(ty))).collect());
            }
            (Self::Hole(shape), BuilderPick::PatternAlternatives) => {
                *active = Self::Alternatives {
                    items: vec![Self::Hole(shape.clone()), Self::Hole(shape.clone())],
                    shape: shape.clone(),
                    open: true,
                };
            }
            (Self::Alternatives { .. }, BuilderPick::AddPattern) => {
                let Self::Alternatives { items, shape, .. } = active else { unreachable!() };
                items.push(Self::Hole(shape.clone()));
            }
            (Self::Alternatives { .. }, BuilderPick::UsePattern) => {
                let Self::Alternatives { open, .. } = active else { unreachable!() };
                *open = false;
            }
            _ => return Err(invalid()),
        }
        Ok(())
    }
}

#[derive(Debug, Clone)]
struct Arm {
    pattern: Value,
    guard: Option<Draft>,
    body: Draft,
}

#[derive(Debug, Clone)]
pub(super) struct MatchDraft {
    pub form: MatchForm,
    subjects: Vec<Draft>,
    subjects_open: bool,
    arms: Vec<Arm>,
    pending: Option<Pattern>,
    pub open: bool,
    pub partial: bool,
    pub fallback_needed: bool,
    expected: Type,
    pub fallback: Value,
    pub pending_seed: Value,
    pub constant: bool,
}

impl MatchDraft {
    pub fn new(form: MatchForm, expected: Type, seed: Value, constant: bool) -> Self {
        let count = match form {
            MatchForm::Subject => 1,
            MatchForm::Tuple => 2,
            MatchForm::Guard => 0,
        };
        Self {
            form,
            subjects: (0..count).map(|_| Draft::hole(Type::Any, Value::None, constant, false)).collect(),
            subjects_open: form == MatchForm::Tuple,
            arms: Vec::new(),
            pending: None,
            open: true,
            partial: false,
            fallback_needed: true,
            expected,
            fallback: seed.clone(),
            pending_seed: seed,
            constant,
        }
    }
    pub fn subject(&self, complete: bool) -> MatchSubject {
        match self.form {
            MatchForm::Subject => MatchSubject::Subject(self.subjects[0].value(complete)),
            MatchForm::Tuple => {
                MatchSubject::Tuple(self.subjects.iter().map(|s| s.value(complete)).collect())
            }
            MatchForm::Guard => MatchSubject::Guard,
        }
    }
    pub fn arms(&self, complete: bool) -> Vec<MatchArm> {
        let mut arms: Vec<_> = self
            .arms
            .iter()
            .map(|a| MatchArm {
                pattern: a.guard.as_ref().map_or_else(|| a.pattern.clone(), |g| g.value(complete)),
                value: a.body.value(complete),
            })
            .collect();
        if let Some(pattern) = &self.pending {
            arms.push(MatchArm {
                pattern: pattern.value(complete || self.partial),
                value: if complete { self.pending_seed.clone() } else { expr(Node::Hole) },
            });
        }
        arms
    }
    pub fn value(&self, complete: bool) -> Value {
        let mut arms = self.arms(complete);
        if self.open && self.fallback_needed && (complete || self.partial) {
            arms.push(MatchArm {
                pattern: expr(Node::Wild),
                value: if complete { self.fallback.clone() } else { expr(Node::Hole) },
            });
        }
        expr(Node::Match { subject: self.subject(complete), arms })
    }
    pub fn children(&self) -> Vec<&Draft> {
        let mut out: Vec<_> = self.subjects.iter().collect();
        for arm in &self.arms {
            if let Some(guard) = &arm.guard {
                out.push(guard);
            }
            out.push(&arm.body);
        }
        out
    }
    pub fn child_mut(&mut self, mut index: usize) -> Option<&mut Draft> {
        if index < self.subjects.len() {
            return self.subjects.get_mut(index);
        }
        index -= self.subjects.len();
        for arm in &mut self.arms {
            if let Some(guard) = &mut arm.guard {
                if index == 0 {
                    return Some(guard);
                }
                index -= 1;
            }
            if index == 0 {
                return Some(&mut arm.body);
            }
            index -= 1;
        }
        None
    }
    pub fn context_index(&self, mut index: usize) -> Option<usize> {
        let offset = self.subjects.len();
        if index < offset {
            return Some(index);
        }
        index -= offset;
        for (at, arm) in self.arms.iter().enumerate() {
            if arm.guard.is_some() {
                if index == 0 {
                    return Some(offset + at * 2);
                }
                index -= 1;
            }
            if index == 0 {
                return Some(offset + at * 2 + 1);
            }
            index -= 1;
        }
        None
    }
    pub fn generated_slots(&self) -> Vec<(bool, usize, Value)> {
        if !self.open {
            return Vec::new();
        }
        let offset = self.subjects.len() + self.arms.len() * 2;
        let mut out = Vec::new();
        if self.pending.is_some() {
            out.push((true, offset + 1, self.pending_seed.clone()));
        }
        if self.fallback_needed {
            out.push((false, offset + usize::from(self.pending.is_some()) * 2 + 1, self.fallback.clone()));
        }
        out
    }
    pub fn earlier_bodies(&self, child: usize) -> Vec<Value> {
        let mut out = Vec::new();
        let mut at = self.subjects.len();
        for arm in &self.arms {
            at += usize::from(arm.guard.is_some());
            if at >= child {
                break;
            }
            out.push(arm.body.value(false));
            at += 1;
        }
        out
    }
    pub fn choices(&self, builder: &ValueBuilder) -> Vec<BuilderChoice> {
        let choice = |label: &str, pick| BuilderChoice { label: label.to_string(), pick };
        if let Some(pattern) = &self.pending {
            return match pattern.current() {
                Some(Pattern::Hole(shape)) => {
                    let mut out = vec![choice("_", BuilderPick::Pattern(expr(Node::Wild)))];
                    match shape {
                        Shape::One(ty) => {
                            let options = crate::check::query::pattern_options(&builder.context.types, ty);
                            for value in options.values {
                                if let Some(label) = crate::syntax::format_pattern(&value) {
                                    out.push(choice(&label, BuilderPick::Pattern(value)));
                                }
                            }
                            for literal in options.literals {
                                for kind in builder.kinds(&literal, 0) {
                                    out.push(choice(&kind.label(), BuilderPick::Input(kind)));
                                }
                            }
                            if options.named_literal {
                                out.push(choice(
                                    &InputKind::Name.label(),
                                    BuilderPick::Input(InputKind::Name),
                                ));
                            }
                        }
                        Shape::Tuple(_) => out.push(choice("tuple", BuilderPick::PatternTuple)),
                    }
                    out.push(choice("alternatives", BuilderPick::PatternAlternatives));
                    out
                }
                Some(Pattern::Alternatives { .. }) => vec![
                    choice("add alternative", BuilderPick::AddPattern),
                    choice("use pattern", BuilderPick::UsePattern),
                ],
                _ => Vec::new(),
            };
        }
        if self.subjects_open {
            return vec![
                choice("add subject", BuilderPick::AddMatchSubject),
                choice("build arms", BuilderPick::MatchArms),
            ];
        }
        let mut out = vec![choice("add arm", BuilderPick::AddMatchArm)];
        if self.form == MatchForm::Guard {
            out.push(choice("default arm", BuilderPick::DefaultMatchArm));
        }
        if !self.arms.is_empty() {
            out.push(choice("finish", BuilderPick::Done));
        }
        out
    }
    pub fn choose(&self, pick: &BuilderPick, shape: Option<Shape>) -> Result<Self, Rejection> {
        let mut next = self.clone();
        if let Some(pattern) = &mut next.pending {
            pattern.choose(pick)?;
            if pattern.current().is_none() {
                let pattern = pattern.value(false);
                next.arms.push(Arm {
                    pattern,
                    guard: None,
                    body: Draft::hole(next.expected.clone(), next.pending_seed.clone(), next.constant, false),
                });
                next.pending = None;
            }
            return Ok(next);
        }
        match pick {
            BuilderPick::AddMatchSubject if self.subjects_open => {
                next.subjects.push(Draft::hole(Type::Any, Value::None, self.constant, false))
            }
            BuilderPick::MatchArms if self.subjects_open => next.subjects_open = false,
            BuilderPick::AddMatchArm if !self.subjects_open => {
                if self.form == MatchForm::Guard {
                    next.arms.push(Arm {
                        pattern: expr(Node::Wild),
                        guard: Some(
                            Draft::hole(Type::Boolean, Value::Boolean(true), self.constant, false).test(),
                        ),
                        body: Draft::hole(self.expected.clone(), self.fallback.clone(), self.constant, false),
                    });
                } else {
                    next.pending = Some(Pattern::Hole(
                        shape.ok_or_else(|| Rejection::new("The match subject has no native type."))?,
                    ));
                    next.pending_seed = next.fallback.clone();
                }
            }
            BuilderPick::DefaultMatchArm if self.form == MatchForm::Guard => next.arms.push(Arm {
                pattern: expr(Node::Wild),
                guard: None,
                body: Draft::hole(self.expected.clone(), self.fallback.clone(), self.constant, false),
            }),
            BuilderPick::Done if !self.subjects_open => next.open = false,
            _ => return Err(Rejection::new("This answer is not part of this match.")),
        }
        Ok(next)
    }
    pub fn enter(&self, pick: Pick) -> Result<Self, Rejection> {
        let value = match pick {
            Pick::Value(value) => value,
            Pick::Name(name) => {
                crate::syntax::parse_value("value", &name).map_err(|diagnostics| Rejection {
                    message: "Enter a literal symbol, path or qualified asset pattern.".to_string(),
                    diagnostics,
                })?
            }
            _ => return Err(Rejection::new("This answer is not a literal pattern.")),
        };
        if crate::syntax::format_pattern(&value).is_none() {
            return Err(Rejection::new("This value is not a literal pattern."));
        }
        self.choose(&BuilderPick::Pattern(value), None)
    }
}
