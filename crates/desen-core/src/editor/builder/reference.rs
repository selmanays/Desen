//! Read-only reference navigation. Opening a prefix is not a value
//! answer: only using a checked terminal changes the private draft.

use super::{Draft, ValueBuilder};
use crate::check::query::{Binding, Scope};
use crate::editor::{Command, Rejection};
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
}

impl ValueBuilder {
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
        Ok(ReferenceBrowser { builder: self.clone(), current: None, entries })
    }

    pub(super) fn query_scope(&self, prefix: Option<&Value>) -> Result<Scope, Rejection> {
        let cursor = self.draft.cursor().ok_or_else(|| Rejection::new("The draft is already complete."))?;
        if !matches!(self.draft.at(&cursor.path), Some(Draft::Hole { .. })) {
            return Err(Rejection::new("Select a value hole before browsing references."));
        }
        let path = self
            .draft
            .context_path(&cursor.path)
            .ok_or_else(|| Rejection::new("The draft has no context path."))?;
        let outcome = self.editor.run(&Command::Set(self.line.clone(), self.draft.value(true)))?;
        let document = outcome.document.as_ref().unwrap_or(self.editor.document());
        crate::check::query::scope(
            document,
            &self.editor.context,
            &self.line.thing.identity(),
            &self.line.key,
            &path,
            prefix,
        )
        .ok_or_else(|| Rejection::new("This draft occurrence has no unambiguous checker context."))
    }
}

impl ReferenceBrowser {
    pub fn current(&self) -> Option<&ReferenceEntry> {
        self.current.as_ref()
    }

    pub fn entries(&self) -> &[ReferenceEntry] {
        &self.entries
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
        })
    }

    pub fn usable(&self) -> bool {
        self.use_current().is_ok()
    }

    pub fn use_current(&self) -> Result<ValueBuilder, Rejection> {
        let selected = self.current.as_ref().ok_or_else(|| Rejection::new("Select a reference first."))?;
        let cursor =
            self.builder.draft.cursor().ok_or_else(|| Rejection::new("The draft is already complete."))?;
        self.builder.replaced(&cursor, Draft::Value(selected.value.clone()))
    }
}

fn entry(binding: Binding) -> Option<ReferenceEntry> {
    let label = crate::syntax::format_value("value", &binding.value, true)?;
    Some(ReferenceEntry { label, ty: binding.ty, writable: binding.writable, value: binding.value })
}
