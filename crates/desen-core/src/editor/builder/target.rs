//! A builder edits a real document value. Type sites have no expression Cx.

use crate::editor::{Command, Editor, LineRef, Rejection, declaration, tree};
use crate::syntax::{
    identity,
    node::{Node, expr},
};
use crate::value::Value;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BuilderTarget {
    Line(LineRef),
    Entry { line: LineRef, name: String, event: bool },
    DeclarationType(String),
    EntryType { line: LineRef, name: String },
}

impl BuilderTarget {
    pub fn identity(&self) -> String {
        match self {
            Self::Line(line) => line.identity(),
            Self::Entry { line, name, event } => identity::entry_identity(&line.identity(), name, !event),
            Self::DeclarationType(identity) => identity.clone(),
            Self::EntryType { line, name } => identity::entry_identity(&line.identity(), name, true),
        }
    }

    pub fn is_type(&self) -> bool {
        matches!(self, Self::DeclarationType(_) | Self::EntryType { .. })
    }

    pub(super) fn format(&self, value: &Value) -> Option<String> {
        match self {
            Self::Line(line) | Self::Entry { line, .. } => {
                crate::syntax::format_value(&line.key, value, true)
            }
            _ => crate::syntax::format_type(
                value,
                matches!(self, Self::EntryType { line, .. } if line.key == "structure.parameters"),
            ),
        }
    }

    pub(super) fn format_with(&self, value: &Value, observe: &mut dyn FnMut(&str) -> bool) -> Option<String> {
        match self {
            Self::Line(line) | Self::Entry { line, .. } => {
                crate::syntax::printer::format_value_with(&line.key, value, true, observe)
            }
            _ => crate::syntax::printer::format_type_with(
                value,
                matches!(self, Self::EntryType { line, .. } if line.key == "structure.parameters"),
                observe,
            ),
        }
    }

    pub(super) fn format_key(&self) -> &str {
        match self {
            Self::Line(line) | Self::Entry { line, .. } => &line.key,
            _ => "value",
        }
    }

    pub(super) fn line(&self) -> Result<&LineRef, Rejection> {
        match self {
            Self::Line(line) | Self::Entry { line, .. } => Ok(line),
            _ => Err(Rejection::new("A type site has no expression reference scope.")),
        }
    }

    pub(super) fn entry_at(editor: &Editor, target: &str) -> Option<Self> {
        let (owner, encoded) = target.rsplit_once(':')?;
        let event = !encoded.starts_with('$');
        let name = identity::unescape(encoded.strip_prefix('$').unwrap_or(encoded))?;
        let line = LineRef::from_identity(owner)?;
        let node = tree::thing(editor.document(), &line.thing)?.property(&line.key)?.value.as_node()?;
        let exists = match node {
            Node::Declarations { entries } if !event => {
                entries.iter().any(|entry| entry.name.as_ref() == name)
            }
            Node::EventDeclarations { entries } if event => {
                entries.iter().any(|entry| entry.name.as_ref() == name)
            }
            _ => false,
        };
        (exists && super::declaration::Kind::of(&line.key).is_some()).then_some(Self::Entry {
            line,
            name,
            event,
        })
    }

    pub(super) fn type_at(editor: &Editor, target: &str, entry: bool) -> Result<Self, Rejection> {
        if !entry && declaration::get_type(editor.document(), target).is_some() {
            return Ok(Self::DeclarationType(target.to_string()));
        }
        if entry && let Some((owner, name)) = target.rsplit_once(":$") {
            let line = LineRef::from_identity(owner).filter(|line| {
                matches!(line.key.as_str(), "structure.parameters" | "state.local" | "state.derived")
            });
            if let (Some(line), Some(name)) = (line, identity::unescape(name))
                && crate::syntax::lexer::is_name(&name)
                && let Some(Node::Declarations { entries }) = tree::thing(editor.document(), &line.thing)
                    .and_then(|thing| thing.property(&line.key))
                    .and_then(|member| member.value.as_node())
                && entries.iter().any(|entry| entry.name.as_ref() == name)
            {
                return Ok(Self::EntryType { line, name });
            }
        }
        Err(Rejection::new("There is no supported type value at this document identity."))
    }

    pub(super) fn current_type(&self, editor: &Editor) -> Option<Value> {
        match self {
            Self::DeclarationType(target) => declaration::get_type(editor.document(), target).cloned(),
            Self::EntryType { line, name } => {
                let Node::Declarations { entries } =
                    tree::thing(editor.document(), &line.thing)?.property(&line.key)?.value.as_node()?
                else {
                    return None;
                };
                entries.iter().find(|entry| entry.name.as_ref() == name).and_then(|entry| entry.ty.clone())
            }
            Self::Line(_) | Self::Entry { .. } => None,
        }
    }

    pub(super) fn command(&self, editor: &Editor, value: Value) -> Result<Command, Rejection> {
        match self {
            Self::Line(line) | Self::Entry { line, .. } => Ok(Command::Set(line.clone(), value)),
            Self::DeclarationType(target) => Ok(Command::SetDeclaration(target.clone(), value)),
            Self::EntryType { line, name } => {
                let Some(Node::Declarations { entries }) = tree::thing(editor.document(), &line.thing)
                    .and_then(|thing| thing.property(&line.key))
                    .and_then(|member| member.value.as_node())
                else {
                    return Err(Rejection::new("The declaration entry no longer exists."));
                };
                let mut entries = entries.clone();
                let entry = entries
                    .iter_mut()
                    .find(|entry| entry.name.as_ref() == name)
                    .ok_or_else(|| Rejection::new("The declaration entry no longer exists."))?;
                entry.ty = Some(value);
                Ok(Command::Set(line.clone(), expr(Node::Declarations { entries })))
            }
        }
    }
}
