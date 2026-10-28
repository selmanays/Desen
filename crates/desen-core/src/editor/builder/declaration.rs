//! Declaration entries reuse type and value drafts; only their grammar lives here.

use super::{BuilderChoice, BuilderPick, Draft, InputKind, Rejection, types};
use crate::syntax::node::{DeclEntry, EventDecl, Node, expr};
use crate::value::Value;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Parameter,
    Local,
    Derived,
    Persistence,
    History,
    Binding,
    Event,
}

impl Kind {
    pub fn of(key: &str) -> Option<Self> {
        match key {
            "structure.parameters" => Some(Self::Parameter),
            "state.local" => Some(Self::Local),
            "state.derived" => Some(Self::Derived),
            "state.persistence" => Some(Self::Persistence),
            "state.history" => Some(Self::History),
            "data.binding" => Some(Self::Binding),
            "events.custom" => Some(Self::Event),
            _ => None,
        }
    }

    pub fn prefix(self) -> &'static str {
        match self {
            Self::Parameter => "param",
            Self::Local => "state",
            Self::Derived => "derived",
            Self::Persistence | Self::History => "state",
            Self::Binding => "source",
            Self::Event => "event-",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum TextPart {
    Range,
    Key,
}

#[derive(Debug, Clone)]
pub(super) struct Entry {
    pub name: String,
    pub position: Option<usize>,
    pub kind: Kind,
    pub typed: bool,
    pub range: Option<Rc<str>>,
    pub key: Option<Rc<str>>,
    pub key_generated: bool,
    pub pending_text: Option<TextPart>,
    pub ty: Box<Draft>,
    pub value: Option<Box<Draft>>,
    pub pending_name: bool,
    pub open: bool,
    pub witness: Option<Value>,
    pub provisional_default: bool,
}

impl Entry {
    pub fn new(kind: Kind, name: String) -> Self {
        let seed = if kind == Kind::Derived {
            types::builtin("number")
        } else {
            expr(Node::TOptional { ty: types::builtin("number") })
        };
        let typed = matches!(kind, Kind::Parameter | Kind::Local | Kind::Derived);
        Self {
            key: (kind == Kind::Persistence).then(|| Rc::from(name.as_str())),
            key_generated: kind == Kind::Persistence,
            range: None,
            pending_text: None,
            name,
            position: None,
            kind,
            typed,
            ty: Box::new(Draft::TypeHole(seed)),
            value: None,
            pending_name: true,
            open: true,
            witness: (kind == Kind::Derived).then_some(Value::Number(0.0)),
            provisional_default: kind == Kind::Derived,
        }
    }

    pub fn value(&self, complete: bool) -> DeclEntry {
        DeclEntry {
            name: self.name.as_str().into(),
            ty: (self.typed && !matches!(&*self.ty, Draft::InferredType)).then(|| self.ty.value(complete)),
            range: self.range.clone(),
            value: self.value.as_ref().map(|value| value.value(complete)).or_else(|| {
                if complete && self.open && self.provisional_default {
                    self.witness.clone()
                } else if self.kind == Kind::Binding {
                    Some(expr(Node::Hole))
                } else {
                    None
                }
            }),
            key: self.key.clone(),
        }
    }

    pub fn event(&self, complete: bool) -> EventDecl {
        EventDecl { name: self.name.as_str().into(), payload: self.typed.then(|| self.ty.value(complete)) }
    }

    pub fn choices(&self) -> Vec<BuilderChoice> {
        let mut out = Vec::new();
        let mut add = |label: &str, pick| out.push(BuilderChoice { label: label.to_string(), pick });
        if self.pending_name {
            add(&self.name, BuilderPick::EntryName(self.name.clone()));
            add("<name>", BuilderPick::Input(InputKind::Name));
        } else if self.pending_text.is_some() {
            add("<text>", BuilderPick::Input(InputKind::Text));
        } else if self.open {
            if self.value.is_none() && matches!(self.kind, Kind::Parameter | Kind::Local | Kind::Derived) {
                add("add default", BuilderPick::EntryDefault);
            }
            if self.kind == Kind::Parameter {
                add(if self.range.is_some() { "edit range" } else { "add range" }, BuilderPick::EntryRange);
            }
            if self.kind == Kind::Persistence {
                add("edit key", BuilderPick::EntryKey);
            }
            if self.kind == Kind::Event && !self.typed {
                add("add payload", BuilderPick::EntryPayload);
            }
            add("finish entry", BuilderPick::Done);
        }
        out
    }

    pub fn enter(&self, name: &str) -> Result<Self, Rejection> {
        if !self.pending_name || !crate::syntax::lexer::is_name(name) {
            return Err(Rejection::new("Enter a valid declaration name."));
        }
        let mut next = self.clone();
        next.name = name.to_string();
        next.pending_name = false;
        if self.kind == Kind::Persistence {
            next.key = Some(name.into());
        }
        Ok(next)
    }

    pub fn children(&self) -> Vec<&Draft> {
        if self.pending_name {
            return Vec::new();
        }
        let ty = (self.typed && !matches!(&*self.ty, Draft::InferredType)).then_some(&*self.ty);
        ty.into_iter().chain(self.value.as_deref()).collect()
    }

    pub fn child_mut(&mut self, index: usize) -> Option<&mut Draft> {
        if self.pending_name {
            return None;
        }
        let typed = self.typed && !matches!(&*self.ty, Draft::InferredType);
        if typed && index == 0 {
            return Some(&mut self.ty);
        }
        if index == usize::from(typed) { self.value.as_deref_mut() } else { None }
    }

    pub fn nodes(&self) -> usize {
        usize::from(self.typed && !matches!(&*self.ty, Draft::InferredType))
            + usize::from(
                self.value.is_some() || (self.open && self.provisional_default && self.witness.is_some()),
            )
    }

    pub fn enter_text(&self, text: &str) -> Result<Self, Rejection> {
        let mut next = self.clone();
        match self.pending_text {
            Some(TextPart::Range) => next.range = Some(text.into()),
            Some(TextPart::Key) => {
                next.key = Some(text.into());
                next.key_generated = false;
            }
            None => return Err(Rejection::new("Select a declaration text field first.")),
        }
        next.pending_text = None;
        Ok(next)
    }

    pub fn legacy(name: String, ty: crate::types::Type, value: Draft) -> Self {
        Self {
            name,
            position: None,
            kind: Kind::Local,
            typed: true,
            range: None,
            key: None,
            key_generated: false,
            pending_text: None,
            ty: Box::new(Draft::Value(types::builtin(&ty.to_string()))),
            value: Some(Box::new(value)),
            pending_name: false,
            open: false,
            witness: None,
            provisional_default: false,
        }
    }
}
