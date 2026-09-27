//! Operators (spec 05 §7): arithmetic with numeric widening, deep
//! equality, ordering and membership.
//!
//! Operand kinds are checked statically; a mismatch that still reaches
//! these functions comes through an `any` whose cast failed, so it is R7006.
//! The runtime's `increment` and `toggle` use the same functions.

use std::cmp::Ordering;

use super::env::{EvalError, EvalResult};
use super::limits;
use crate::syntax::node::BinaryOp;
use crate::value::Value;

/// The largest time magnitude in ms (05 §2.1).
pub const TIME_LIMIT: f64 = 8.64e15;

/// A numeric operand after reading its kind.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Num {
    Number(f64),
    /// (px, pct); a number widened to a length has pct 0.
    Length(f64, f64),
    Duration(f64),
    Angle(f64),
}

impl Num {
    pub(crate) fn of(value: &Value) -> Option<Num> {
        match value {
            Value::Number(x) => Some(Num::Number(*x)),
            Value::Length { px, pct } => Some(Num::Length(*px, *pct)),
            Value::Duration(x) => Some(Num::Duration(*x)),
            Value::Angle(x) => Some(Num::Angle(*x)),
            _ => None,
        }
    }

    /// Back to a value; a non-finite part is R7004 and `-0` becomes `0`.
    pub(crate) fn value(self) -> EvalResult<Value> {
        match self {
            Num::Number(x) => Value::number(x),
            Num::Length(px, pct) => Value::length(px, pct),
            Num::Duration(x) => Value::duration(x),
            Num::Angle(x) => Value::angle(x),
        }
        .ok_or_else(not_finite)
    }

    /// Applies `f` to every component (both parts of a length).
    pub(crate) fn map(self, f: impl Fn(f64) -> f64) -> Num {
        match self {
            Num::Number(x) => Num::Number(f(x)),
            Num::Length(px, pct) => Num::Length(f(px), f(pct)),
            Num::Duration(x) => Num::Duration(f(x)),
            Num::Angle(x) => Num::Angle(f(x)),
        }
    }
}

/// Number widening (05 §7): a number next to a length or an angle becomes
/// that kind. `None` when the kinds differ otherwise.
pub(crate) fn widen(a: Num, b: Num) -> Option<(Num, Num)> {
    Some(match (a, b) {
        (Num::Number(x), Num::Length(..)) => (Num::Length(x, 0.0), b),
        (Num::Length(..), Num::Number(y)) => (a, Num::Length(y, 0.0)),
        (Num::Number(x), Num::Angle(_)) => (Num::Angle(x), b),
        (Num::Angle(_), Num::Number(y)) => (a, Num::Angle(y)),
        (Num::Number(_), Num::Number(_))
        | (Num::Length(..), Num::Length(..))
        | (Num::Duration(_), Num::Duration(_))
        | (Num::Angle(_), Num::Angle(_)) => (a, b),
        _ => return None,
    })
}

pub(crate) fn not_finite() -> EvalError {
    EvalError::new("R7004", "The result is not a finite number.")
}

pub(crate) fn division_by_zero() -> EvalError {
    EvalError::new("R7004", "Division by zero.")
}

pub(crate) fn mixed_lengths() -> EvalError {
    EvalError::new("R7004", "Lengths with both px and % parts cannot be compared or divided.")
}

/// R7006 for operands whose kinds do not fit the operator.
pub(crate) fn mismatch(operator: &str, a: &Value, b: &Value) -> EvalError {
    EvalError::new("R7006", format!("`{operator}` does not take a {} and a {}.", kind_name(a), kind_name(b)))
}

/// The runtime kind of a value, for messages.
pub fn kind_name(value: &Value) -> &'static str {
    match value {
        Value::None => "none",
        Value::Boolean(_) => "boolean",
        Value::Number(_) => "number",
        Value::Length { .. } => "length",
        Value::Flex(_) => "desen::Flex",
        Value::Duration(_) => "duration",
        Value::Angle(_) => "angle",
        Value::Color(_) => "color",
        Value::Text(_) => "text",
        Value::Symbol(_) => "symbol",
        Value::Path(_) => "path",
        Value::List(_) => "list",
        Value::Record(_) => "record",
        Value::Expr(_) => "expr",
        Value::Thing(_) => "thing",
        Value::Time(_) => "time",
    }
}

/// A time result: floored to whole ms, R7004 outside ±8.64e15 (05 §2.1).
pub fn time_value(ms: f64) -> EvalResult<Value> {
    let floored = ms.floor();
    if !floored.is_finite() || floored.abs() > TIME_LIMIT {
        return Err(EvalError::new("R7004", "The time is out of range."));
    }
    Ok(Value::Time(floored + 0.0))
}

/// `a + b`, `a - b`, `a * b` and `a / b` (05 §7.1). Other operators are
/// not arithmetic and fail with R7006.
pub fn arithmetic(operator: BinaryOp, a: &Value, b: &Value) -> EvalResult<Value> {
    match operator {
        BinaryOp::Add | BinaryOp::Sub => add_sub(operator == BinaryOp::Add, a, b),
        BinaryOp::Mul => multiply(a, b),
        BinaryOp::Div => divide(a, b),
        _ => Err(mismatch(operator.text(), a, b)),
    }
}

fn add_sub(add: bool, a: &Value, b: &Value) -> EvalResult<Value> {
    let op = if add { "+" } else { "-" };
    let apply = |x: f64, y: f64| if add { x + y } else { x - y };
    match (a, b) {
        (Value::Flex(x), Value::Flex(y)) => Value::flex(apply(*x, *y)).ok_or_else(not_finite),
        (Value::Time(t), Value::Duration(d)) => time_value(apply(*t, *d)),
        (Value::Duration(d), Value::Time(t)) if add => time_value(d + t),
        (Value::Time(x), Value::Time(y)) if !add => Value::duration(x - y).ok_or_else(not_finite),
        (Value::List(x), Value::List(y)) if add => {
            limits::check_entries(x.len() + y.len())?;
            Ok(Value::list(x.iter().chain(y.iter()).cloned().collect()))
        }
        _ => {
            let (x, y) = Num::of(a)
                .zip(Num::of(b))
                .and_then(|(x, y)| widen(x, y))
                .ok_or_else(|| mismatch(op, a, b))?;
            match (x, y) {
                (Num::Length(xp, xq), Num::Length(yp, yq)) => {
                    Num::Length(apply(xp, yp), apply(xq, yq)).value()
                }
                (Num::Number(x), Num::Number(y)) => Num::Number(apply(x, y)).value(),
                (Num::Duration(x), Num::Duration(y)) => Num::Duration(apply(x, y)).value(),
                (Num::Angle(x), Num::Angle(y)) => Num::Angle(apply(x, y)).value(),
                _ => Err(mismatch(op, a, b)),
            }
        }
    }
}

fn multiply(a: &Value, b: &Value) -> EvalResult<Value> {
    match (a, b) {
        (Value::Number(n), Value::Flex(f)) | (Value::Flex(f), Value::Number(n)) => {
            Value::flex(n * f).ok_or_else(not_finite)
        }
        (Value::Number(n), other) | (other, Value::Number(n)) => match Num::of(other) {
            Some(k) => k.map(|x| x * n).value(),
            None => Err(mismatch("*", a, b)),
        },
        _ => Err(mismatch("*", a, b)),
    }
}

fn divide(a: &Value, b: &Value) -> EvalResult<Value> {
    let (x, y) = match (Num::of(a), Num::of(b)) {
        (Some(x), Some(y)) => (x, y),
        _ => return Err(mismatch("/", a, b)),
    };
    if let Num::Number(n) = y
        && !matches!(x, Num::Number(_))
    {
        // N ÷ number keeps the kind.
        if n == 0.0 {
            return Err(division_by_zero());
        }
        return x.map(|c| c / n).value();
    }
    let (x, y) = widen(x, y).ok_or_else(|| mismatch("/", a, b))?;
    let (top, bottom) = match (x, y) {
        (Num::Number(x), Num::Number(y))
        | (Num::Duration(x), Num::Duration(y))
        | (Num::Angle(x), Num::Angle(y)) => (x, y),
        (Num::Length(xp, xq), Num::Length(yp, yq)) => {
            if yp == 0.0 && yq == 0.0 {
                return Err(division_by_zero());
            }
            if xq == 0.0 && yq == 0.0 {
                (xp, yp)
            } else if xp == 0.0 && yp == 0.0 {
                (xq, yq)
            } else {
                return Err(mixed_lengths());
            }
        }
        _ => return Err(mismatch("/", a, b)),
    };
    if bottom == 0.0 {
        return Err(division_by_zero());
    }
    Value::number(top / bottom).ok_or_else(not_finite)
}

/// Unary `-` (05 §7.1).
pub fn negate(value: &Value) -> EvalResult<Value> {
    match value {
        Value::Flex(x) => Value::flex(-x).ok_or_else(not_finite),
        _ => match Num::of(value) {
            Some(n) => n.map(|x| -x).value(),
            None => Err(EvalError::new("R7006", format!("`-` does not take a {}.", kind_name(value)))),
        },
    }
}

/// Orders two values of one orderable kind (05 §7.3): numbers, lengths
/// (both pure px or both pure %, else R7004), durations, angles, times and
/// texts by code point.
pub fn order(a: &Value, b: &Value) -> EvalResult<Ordering> {
    match (a, b) {
        (Value::Text(x), Value::Text(y)) => return Ok(x.as_bytes().cmp(y.as_bytes())),
        (Value::Time(x), Value::Time(y)) => return Ok(x.total_cmp(y)),
        _ => {}
    }
    let (x, y) =
        Num::of(a).zip(Num::of(b)).and_then(|(x, y)| widen(x, y)).ok_or_else(|| mismatch("<", a, b))?;
    let (x, y) = match (x, y) {
        (Num::Number(x), Num::Number(y))
        | (Num::Duration(x), Num::Duration(y))
        | (Num::Angle(x), Num::Angle(y)) => (x, y),
        (Num::Length(xp, xq), Num::Length(yp, yq)) => {
            if xq == 0.0 && yq == 0.0 {
                (xp, yp)
            } else if xp == 0.0 && yp == 0.0 {
                (xq, yq)
            } else {
                return Err(mixed_lengths());
            }
        }
        _ => return Err(mismatch("<", a, b)),
    };
    Ok(x.partial_cmp(&y).unwrap_or(Ordering::Equal))
}

/// `<`, `<=`, `>` and `>=`.
pub fn compare(operator: BinaryOp, a: &Value, b: &Value) -> EvalResult<bool> {
    let ordering = order(a, b)?;
    Ok(match operator {
        BinaryOp::Lt => ordering == Ordering::Less,
        BinaryOp::Le => ordering != Ordering::Greater,
        BinaryOp::Gt => ordering == Ordering::Greater,
        BinaryOp::Ge => ordering != Ordering::Less,
        _ => return Err(mismatch(operator.text(), a, b)),
    })
}

/// Deep equality (05 §7.2): records as maps, lists in order, things by
/// identity, and a number equal to the length or angle it widens to. Unlike
/// `Value`'s own equality, which keeps kinds apart, this is the language's
/// `==`. The count is the number of value nodes compared, which `==`, `!=`
/// and `in` charge as steps (05 §13.4).
pub fn equal_counting(a: &Value, b: &Value, count: &mut u64) -> bool {
    let mut stack: Vec<(&Value, &Value)> = vec![(a, b)];
    while let Some((a, b)) = stack.pop() {
        *count += 1;
        let same = match (a, b) {
            (Value::List(x), Value::List(y)) => {
                if x.len() != y.len() {
                    false
                } else {
                    stack.extend(x.iter().zip(y.iter()).rev());
                    true
                }
            }
            (Value::Record(x), Value::Record(y)) => {
                if x.len() != y.len() {
                    false
                } else {
                    let mut pairs = Vec::with_capacity(x.len());
                    let mut all = true;
                    for (key, value) in x.iter() {
                        match y.get(key) {
                            Some(other) => pairs.push((value, other)),
                            None => {
                                all = false;
                                break;
                            }
                        }
                    }
                    stack.extend(pairs.into_iter().rev());
                    all
                }
            }
            // The checker widens a number next to an angle (05 §7.2), so a
            // number equals the angle of the same degrees.
            (Value::Number(x), Value::Angle(y)) | (Value::Angle(x), Value::Number(y)) => x == y,
            // Scalars, things by identity and `expr` values by structure.
            _ => a == b,
        };
        if !same {
            return false;
        }
    }
    true
}

/// Deep equality without counting.
pub fn equal(a: &Value, b: &Value) -> bool {
    let mut count = 0;
    equal_counting(a, b, &mut count)
}

/// `a in xs` (05 §7.4): list membership by deep equality, or key presence
/// in a map. Any other right side is R7006 (05 §12 item 6).
pub fn member_of(a: &Value, xs: &Value, count: &mut u64) -> EvalResult<bool> {
    match xs {
        Value::List(items) => Ok(items.iter().any(|item| equal_counting(a, item, count))),
        Value::Record(map) => {
            *count += 1;
            match a {
                Value::Text(key) => Ok(map.get(key).is_some()),
                Value::None => Ok(false),
                _ => Err(mismatch("in", a, xs)),
            }
        }
        _ => Err(EvalError::new("R7006", format!("`in` needs a list or a map, not a {}.", kind_name(xs)))),
    }
}
