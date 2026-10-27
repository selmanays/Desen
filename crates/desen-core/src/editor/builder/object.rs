use std::rc::Rc;

use crate::editor::Rejection;
use crate::syntax::{
    lexer,
    node::{Node, expr},
};
use crate::types::Type;
use crate::value::{Record, Value};

use super::draft::Draft;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ObjectKind {
    Map,
    Record,
}

/// Keys are answered before their values. The pending entry has a private
/// completion witness; it is never included in a finished document value.
#[derive(Debug, Clone)]
pub(super) struct Object {
    pub kind: ObjectKind,
    pub element: Type,
    pub entries: Vec<(Rc<str>, Draft)>,
    pub witness: Value,
    pub constant: bool,
    pub pending_key: bool,
    pub open: bool,
}

impl Object {
    pub fn new(kind: ObjectKind, element: Type, witness: Value, constant: bool) -> Self {
        Self { kind, element, entries: Vec::new(), witness, constant, pending_key: true, open: true }
    }

    pub fn has_key(&self, key: &str) -> bool {
        self.entries.iter().any(|(name, _)| &**name == key)
    }

    pub fn fresh_name(&self) -> String {
        let mut n = 1;
        while self.has_key(&format!("field-{n}")) {
            n += 1;
        }
        format!("field-{n}")
    }

    pub fn with_key(&self, key: &str) -> Result<Self, Rejection> {
        if !self.open || !self.pending_key {
            return Err(Rejection::new("This object is not waiting for a key."));
        }
        let Value::Text(key) = Value::text(key) else { unreachable!() };
        if self.kind == ObjectKind::Record && !lexer::is_name(&key) {
            return Err(Rejection::new("Enter a valid record field name."));
        }
        if self.has_key(&key) {
            return Err(Rejection::new("This key already has a value in the draft."));
        }
        let mut next = self.clone();
        next.entries
            .push((key, Draft::hole(self.element.clone(), self.witness.clone(), self.constant, false)));
        next.pending_key = false;
        Ok(next)
    }

    pub fn value(&self, complete: bool) -> Value {
        let mut record = Record::new();
        for (name, value) in &self.entries {
            record.insert(name.clone(), value.value(complete));
        }
        if self.open && self.pending_key {
            record.insert(
                Rc::from(self.fresh_name()),
                if complete { self.witness.clone() } else { expr(Node::Hole) },
            );
        }
        Value::record(record)
    }

    pub fn nesting(&self) -> usize {
        1 + self
            .entries
            .iter()
            .map(|(_, value)| value.nesting())
            .chain((self.open && self.pending_key).then(|| self.witness.nesting()))
            .max()
            .unwrap_or(0)
    }
}

/// Follows the same structural position in a previous joined value.
/// Lists join all element types, so their indices are not paired.
pub(super) fn joined_fields(value: &Value, draft: &Draft, path: &[usize], names: &mut Vec<String>) {
    let Some((index, rest)) = path.split_first() else {
        if let Value::Record(record) = value {
            for (name, _) in record.iter() {
                if lexer::is_name(name) && !names.iter().any(|found| found == &**name) {
                    names.push(name.to_string());
                }
            }
        }
        return;
    };
    match (draft, value) {
        (Draft::List { items, .. }, Value::List(previous)) => {
            if let Some(child) = items.get(*index) {
                for item in previous.iter() {
                    joined_fields(item, child, rest, names);
                }
            }
        }
        (Draft::Object(Object { entries, .. }) | Draft::Record { entries, .. }, Value::Record(record)) => {
            if let Some((key, child)) = entries.get(*index)
                && let Some(value) = record.get(key)
            {
                joined_fields(value, child, rest, names);
            }
        }
        _ => {}
    }
}
