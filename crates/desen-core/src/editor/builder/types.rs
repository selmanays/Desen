//! Type construction uses real type nodes and the outer native command judge.
//! Seeds below are private completions, never authored leaf answers.

use super::draft::Draft;
use super::{BuilderChoice, BuilderPick, InputKind, Rejection};
use crate::syntax::{
    lexer,
    node::{Node, expr},
};
use crate::value::Value;
use std::rc::Rc;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TypeForm {
    Optional,
    Bind,
    List,
    Map,
    Source,
    Handle,
    Stream,
    Union,
    Record,
    Symbol,
}

impl TypeForm {
    pub fn label(self) -> &'static str {
        match self {
            Self::Optional => "optional type",
            Self::Bind => "bind type",
            Self::List => "list type",
            Self::Map => "map type",
            Self::Source => "source type",
            Self::Handle => "handle type",
            Self::Stream => "stream type",
            Self::Union => "union type",
            Self::Record => "record type",
            Self::Symbol => "symbol member",
        }
    }
}

#[derive(Debug, Clone)]
pub(super) struct TypeDraft {
    pub form: TypeForm,
    pub parts: Vec<Draft>,
    pub names: Vec<Rc<str>>,
    pub pending_name: bool,
    pub open: bool,
    generated_name: Rc<str>,
}

pub(super) fn builtin(name: &str) -> Value {
    expr(Node::TBuiltin { name: name.into(), args: Vec::new() })
}

impl TypeDraft {
    pub fn new(form: TypeForm, seed: Value, generated_name: String) -> Self {
        let parts = match form {
            TypeForm::Record | TypeForm::Symbol => Vec::new(),
            TypeForm::Union => vec![Draft::TypeHole(seed.clone()), Draft::TypeHole(builtin("text"))],
            _ => vec![Draft::TypeHole(seed.clone())],
        };
        Self {
            generated_name: generated_name.into(),
            form,
            parts,
            names: if form == TypeForm::Symbol {
                vec![match seed.as_node() {
                    Some(Node::TSymbol { name }) => name.clone(),
                    _ => "symbol-1".into(),
                }]
            } else {
                Vec::new()
            },
            pending_name: form == TypeForm::Symbol,
            open: matches!(form, TypeForm::Record | TypeForm::Union | TypeForm::Symbol),
        }
    }

    pub fn fresh_name(&self) -> String {
        if self.form == TypeForm::Symbol {
            return self.generated_name.to_string();
        }
        let mut n = 1;
        while self.names.iter().any(|name| **name == format!("field-{n}")) {
            n += 1;
        }
        format!("field-{n}")
    }

    pub fn input_name(&self) -> String {
        if self.form == TypeForm::Symbol { self.names[0].to_string() } else { self.fresh_name() }
    }

    pub fn value(&self, complete: bool) -> Value {
        let parts = self.parts.iter().map(|part| part.value(complete)).collect::<Vec<_>>();
        expr(match self.form {
            TypeForm::Optional => Node::TOptional { ty: parts[0].clone() },
            TypeForm::Bind => Node::TBind { ty: parts[0].clone() },
            TypeForm::Union => Node::TUnion { members: parts },
            TypeForm::Record => {
                let mut fields = self.names.iter().cloned().zip(parts).collect::<Vec<_>>();
                if self.pending_name && complete {
                    fields.push((self.fresh_name().into(), builtin("number")));
                }
                Node::TRecord { fields }
            }
            TypeForm::Symbol => {
                if complete {
                    Node::TSymbol { name: self.names[0].clone() }
                } else {
                    Node::Hole
                }
            }
            TypeForm::List => Node::TBuiltin { name: "list".into(), args: parts },
            TypeForm::Map => Node::TBuiltin { name: "map".into(), args: parts },
            TypeForm::Source => Node::TBuiltin { name: "source".into(), args: parts },
            TypeForm::Handle => Node::TBuiltin { name: "handle".into(), args: parts },
            TypeForm::Stream => Node::TBuiltin { name: "stream".into(), args: parts },
        })
    }

    pub fn choices(&self) -> Vec<BuilderChoice> {
        let mut out = Vec::new();
        let mut add = |label: &str, pick| out.push(BuilderChoice { label: label.to_string(), pick });
        if self.pending_name {
            let fresh = self.fresh_name();
            add(&fresh, BuilderPick::TypeName(fresh.clone()));
            add("<name>", BuilderPick::Input(InputKind::Name));
        } else if self.open {
            match self.form {
                TypeForm::Union => add("add type", BuilderPick::AddType),
                TypeForm::Record => add("add field", BuilderPick::AddTypeField),
                _ => {}
            }
            add("finish", BuilderPick::Done);
        }
        out
    }

    pub fn choose(&self, pick: &BuilderPick) -> Result<Self, Rejection> {
        let mut next = self.clone();
        match pick {
            BuilderPick::AddType if self.open && self.form == TypeForm::Union => {
                next.parts.push(Draft::TypeHole(builtin("boolean")));
            }
            BuilderPick::AddTypeField if self.open && self.form == TypeForm::Record && !self.pending_name => {
                next.pending_name = true;
            }
            BuilderPick::Done if self.open && !self.pending_name => next.open = false,
            _ => return Err(Rejection::new("This answer cannot complete this type part.")),
        }
        Ok(next)
    }

    pub fn enter(&self, name: &str) -> Result<Draft, Rejection> {
        if !self.open
            || !self.pending_name
            || !lexer::is_name(name)
            || (self.form == TypeForm::Record && self.names.iter().any(|old| &**old == name))
        {
            return Err(Rejection::new("Enter a distinct valid type field or symbol name."));
        }
        if self.form == TypeForm::Symbol {
            return Ok(Draft::Value(expr(Node::TSymbol { name: name.into() })));
        }
        let mut next = self.clone();
        next.names.push(name.into());
        next.parts.push(Draft::TypeHole(builtin("number")));
        next.pending_name = false;
        Ok(Draft::Type(next))
    }
}
