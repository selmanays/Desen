//! Operator types and construction forms share the native rules (05 §7).

use super::types::is_numeric;
use super::{Checker, PackageTypes, locate::TextMap};
use crate::syntax::node::{BinaryOp, UnaryOp};
use crate::types::Type;

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct BinaryPrototype {
    pub op: BinaryOp,
    pub left: Type,
    pub right: Type,
}

pub(crate) fn negatable(ty: &Type) -> bool {
    is_numeric(ty) || *ty == Type::Flex
}

pub(crate) fn unary_prototypes() -> Vec<(UnaryOp, Type)> {
    let mut out = vec![(UnaryOp::Not, Type::Boolean)];
    out.extend(
        [Type::Number, Type::Length, Type::Duration, Type::Angle, Type::Flex]
            .into_iter()
            .map(|ty| (UnaryOp::Minus, ty)),
    );
    out
}

pub(crate) fn ordered_pair(a: &Type, b: &Type) -> bool {
    let ordered = |t: &Type| is_numeric(t) || matches!(t, Type::Time | Type::Text);
    let same = a == b
        || matches!(
            (a, b),
            (Type::Number, Type::Length | Type::Angle) | (Type::Length | Type::Angle, Type::Number)
        );
    ordered(a) && ordered(b) && same
}

impl Checker<'_> {
    /// Operands are already resolved and present. Literal fitting,
    /// optional diagnostics and dynamic casts stay in the expression walk.
    pub(super) fn arithmetic_result(&self, op: BinaryOp, a: &Type, b: &Type) -> Option<Type> {
        let widened = |x: &Type, y: &Type| -> Option<Type> {
            match (x, y) {
                _ if x == y => Some(x.clone()),
                (Type::Number, t) | (t, Type::Number) if matches!(t, Type::Length | Type::Angle) => {
                    Some(t.clone())
                }
                _ => None,
            }
        };
        match op {
            BinaryOp::Add | BinaryOp::Sub => match (a, b) {
                (Type::Time, Type::Duration) => Some(Type::Time),
                (Type::Duration, Type::Time) if op == BinaryOp::Add => Some(Type::Time),
                (Type::Time, Type::Time) if op == BinaryOp::Sub => Some(Type::Duration),
                (Type::Flex, Type::Flex) => Some(Type::Flex),
                (x, y) if is_numeric(x) && is_numeric(y) => widened(x, y),
                _ if op == BinaryOp::Add => match (self.list_element(a), self.list_element(b)) {
                    (Some(x), Some(y)) => self.join(&x, &y).map(Type::list),
                    _ => None,
                },
                _ => None,
            },
            BinaryOp::Mul => match (a, b) {
                (Type::Number, t) | (t, Type::Number) if negatable(t) => Some(t.clone()),
                _ => None,
            },
            BinaryOp::Div => match (a, b) {
                (t, Type::Number) if is_numeric(t) => Some(t.clone()),
                (x, y) if is_numeric(x) && x == y => Some(Type::Number),
                (Type::Number, Type::Length | Type::Angle) => Some(Type::Number),
                _ => None,
            },
            _ => None,
        }
    }
}

/// Direct types only: never expand record fields or multiply visible
/// binding domains. Real answers are still checked in their whole draft.
pub(crate) fn binary_prototypes(
    types: &PackageTypes,
    expected: &Type,
    visible: impl Iterator<Item = Type>,
) -> Vec<BinaryPrototype> {
    let text = TextMap::empty();
    let checker = Checker::new(None, types, &text);
    let mut domains = vec![
        Type::Boolean,
        Type::Number,
        Type::Text,
        Type::Length,
        Type::Duration,
        Type::Angle,
        Type::Flex,
        Type::Time,
        Type::list(Type::Any),
        Type::map(Type::Any),
    ];
    for ty in std::iter::once(expected.clone()).chain(visible) {
        if !domains.contains(&ty) {
            domains.push(ty);
        }
    }
    let mut out = Vec::new();
    let mut add = |op, left: Type, right: Type| {
        let prototype = BinaryPrototype { op, left, right };
        if !out.contains(&prototype) {
            out.push(prototype);
        }
    };
    for op in [BinaryOp::And, BinaryOp::Or] {
        add(op, Type::Boolean, Type::Boolean);
    }
    for ty in domains {
        for op in [BinaryOp::Eq, BinaryOp::Ne] {
            add(op, ty.clone(), ty.clone());
        }
        let Some(view) = ty.receiver_in(types) else { continue };
        let present = view.present;
        let base = view.base;
        {
            let op = BinaryOp::Coalesce;
            let optional = if view.nullable { ty.clone() } else { Type::optional(present.clone()) };
            add(op, optional.clone(), present.clone());
            add(op, optional.clone(), optional);
            add(op, Type::Any, present.clone());
            add(op, Type::Any, ty.clone());
        }
        if matches!(base, Type::Any | Type::Never) {
            continue;
        }
        for op in [BinaryOp::Add, BinaryOp::Sub, BinaryOp::Mul, BinaryOp::Div] {
            for (left, right) in [
                (present.clone(), present.clone()),
                (present.clone(), Type::Number),
                (Type::Number, present.clone()),
                (present.clone(), Type::Duration),
                (Type::Duration, present.clone()),
            ] {
                let (Some(a), Some(b)) = (left.receiver_in(types), right.receiver_in(types)) else {
                    continue;
                };
                if checker.arithmetic_result(op, &a.base, &b.base).is_some() {
                    add(op, left, right);
                }
            }
        }
        for op in [BinaryOp::Lt, BinaryOp::Le, BinaryOp::Gt, BinaryOp::Ge] {
            for (left, right) in [
                (present.clone(), present.clone()),
                (present.clone(), Type::Number),
                (Type::Number, present.clone()),
            ] {
                let (Some(a), Some(b)) = (left.receiver_in(types), right.receiver_in(types)) else {
                    continue;
                };
                if ordered_pair(&a.base, &b.base) {
                    add(op, left, right);
                }
            }
        }
        if !view.nullable {
            let element = match &base {
                Type::List(element) => Some((**element).clone()),
                Type::Map(_) => Some(Type::Text),
                _ => None,
            };
            if let Some(element) = element {
                for op in [BinaryOp::In, BinaryOp::NotIn] {
                    add(op, element.clone(), ty.clone());
                    add(op, Type::optional(element.clone()), ty.clone());
                }
            }
        }
    }
    out
}
