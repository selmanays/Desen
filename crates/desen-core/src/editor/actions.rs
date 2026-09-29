//! State-write action forms (06 §2.4). Target and operand choices remain
//! separate; the enclosing draft checks the completed action in its slot.

use crate::syntax::node::{Node, expr};
use crate::types::{Type, TypeEnv, assignable, equivalent};
use crate::value::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionForm {
    Set,
    Toggle,
    Increment,
}

impl ActionForm {
    pub(crate) const ALL: [Self; 3] = [Self::Set, Self::Toggle, Self::Increment];

    pub fn label(self) -> &'static str {
        match self {
            Self::Set => "<set>",
            Self::Toggle => "<toggle>",
            Self::Increment => "<increment>",
        }
    }

    /// `None` rejects a target type; `Some(None)` is a complete action
    /// once the target is chosen. An increment asks for its amount rather
    /// than supplying one on the designer's behalf.
    pub(crate) fn operand(self, target: &Type, types: &dyn TypeEnv) -> Option<Option<Type>> {
        match self {
            Self::Set => Some(Some(target.clone())),
            Self::Toggle if assignable(&Type::Boolean, target, types) => Some(None),
            Self::Increment => [Type::Number, Type::Length, Type::Angle, Type::Duration, Type::Time]
                .into_iter()
                .find(|ty| equivalent(&target.non_optional(), ty, types))
                .map(|ty| Some(if ty == Type::Time { Type::Duration } else { ty })),
            _ => None,
        }
    }

    pub(crate) fn value(self, target: Value, operand: Value) -> Value {
        expr(match self {
            Self::Set => Node::Set { target, value: operand },
            Self::Toggle => Node::Toggle { target, item: None },
            Self::Increment => Node::Increment { target, by: Some(operand) },
        })
    }
}

/// The editor writes a single action bare (08 §8.10 item 2). Expression
/// lists keep their ordinary list shape, including one-item lists.
pub(crate) fn list(item_type: &Type, values: Vec<Value>) -> Value {
    match values.as_slice() {
        [only] if *item_type == Type::Action => only.clone(),
        _ => crate::syntax::normal::list_value(values),
    }
}
