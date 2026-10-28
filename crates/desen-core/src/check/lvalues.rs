//! Definite source-path overlap of one instance's bind arguments (03 §4.3).

use std::collections::BTreeMap;
use std::rc::Rc;

use super::env::PackageTypes;
use crate::eval::Statics;
use crate::syntax::node::Node;
use crate::value::Value;

#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
enum Step {
    Root(Rc<str>),
    Key(Rc<str>),
    Index(String),
    Select { field: Rc<str>, value: String, tree: bool },
}

/// All arguments of an instance have the same host scope. Compare path
/// steps, so a member and its literal map index share a key, while two
/// unrelated dynamic expressions are never guessed to be equal.
#[derive(Default)]
pub(super) struct BindPaths(BTreeMap<Vec<Step>, String>);

impl BindPaths {
    /// Returns the earlier argument when this path is equal to it or
    /// either path is a prefix. Otherwise remembers this distinct path.
    pub fn insert(
        &mut self,
        value: &Value,
        name: &str,
        types: &PackageTypes,
        statics: &Statics,
    ) -> Option<String> {
        let path = path(value, types, statics)?;
        for end in 1..=path.len() {
            if let Some(previous) = self.0.get(&path[..end]) {
                return Some(previous.clone());
            }
        }
        if let Some((following, previous)) = self.0.range(path.clone()..).next()
            && following.starts_with(&path)
        {
            return Some(previous.clone());
        }
        self.0.insert(path, name.to_string());
        None
    }
}

fn path(mut value: &Value, types: &PackageTypes, statics: &Statics) -> Option<Vec<Step>> {
    let mut parts = Vec::new();
    loop {
        match value.as_node()? {
            Node::Var { name } => {
                parts.push(Step::Root(name.clone()));
                parts.reverse();
                return Some(parts);
            }
            Node::Member { target, name } => {
                parts.push(Step::Key(name.clone()));
                value = target;
            }
            Node::Index { target, index } => {
                let index = constant_operand(index, types, statics);
                parts.push(match &index {
                    Value::Text(key) => Step::Key(key.clone()),
                    _ => Step::Index(crate::syntax::format_value("value", &index, true)?),
                });
                value = target;
            }
            Node::Select { target, field, value: selected, tree } => {
                parts.push(Step::Select {
                    field: field.clone(),
                    value: crate::syntax::format_value(
                        "value",
                        &constant_operand(selected, types, statics),
                        true,
                    )?,
                    tree: *tree,
                });
                value = target;
            }
            _ => return None,
        }
    }
}

/// Only actual native constant results identify another spelling of a path.
/// Unknown or failing operands retain their source identity.
fn constant_operand(value: &Value, types: &PackageTypes, statics: &Statics) -> Value {
    match super::constant::evaluate_constant(value, types, statics) {
        super::constant::Outcome::Value(value) => value,
        _ => value.clone(),
    }
}
