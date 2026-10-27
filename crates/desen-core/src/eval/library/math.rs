//! `logic.functions.math` (spec 05 §15.1).

use std::cmp::Ordering;

use super::{Args, domain, kind_error};
use crate::base::math;
use crate::eval::env::{EvalError, EvalResult};
use crate::eval::ops::{self, Num, division_by_zero, not_finite, order, widen};
use crate::types::Type;
use crate::value::Value;

pub(crate) fn construction_witness(function: &str) -> Option<super::ConstructionWitness> {
    (function == "mod").then_some(super::ConstructionWitness {
        signature: "(x: M, y: M) → M",
        complete: |types| match types {
            [Type::Number, Type::Number] => Some(vec![Value::Number(0.0), Value::Number(1.0)]),
            [Type::Duration, Type::Duration] => Some(vec![Value::Duration(0.0), Value::Duration(1.0)]),
            [Type::Angle, Type::Angle] => Some(vec![Value::Angle(0.0), Value::Angle(1.0)]),
            _ => None,
        },
    })
}

pub(super) fn call(a: &Args<'_, '_>) -> EvalResult<Value> {
    match a.name {
        "abs" => {
            a.arity(1, 1)?;
            numeric(a, 0)?.map(f64::abs).value()
        }
        "floor" => to_step(a, math::floor_to_step),
        "ceil" => to_step(a, math::ceil_to_step),
        "round" => to_step(a, math::round_to_step),
        "min" => extreme(a, Ordering::Less),
        "max" => extreme(a, Ordering::Greater),
        "clamp" => {
            a.arity(3, 3)?;
            let (x, low, high) = (a.value(0)?, a.value(1)?, a.value(2)?);
            for i in 0..3 {
                numeric(a, i)?;
            }
            // max(low, min(x, high)); low wins when low > high.
            let upper = if order(x, high)? == Ordering::Greater { high } else { x };
            let result = if order(low, upper)? == Ordering::Greater { low } else { upper };
            widened(result, &[x, low, high])
        }
        "mod" => {
            a.arity(2, 2)?;
            let (x, y) = (numeric(a, 0)?, numeric(a, 1)?);
            let (x, y) = widen(x, y).ok_or_else(|| ops::mismatch("mod", a.args_value(0), a.args_value(1)))?;
            let (x, y, make): (f64, f64, fn(f64) -> Num) = match (x, y) {
                (Num::Number(x), Num::Number(y)) => (x, y, Num::Number),
                (Num::Duration(x), Num::Duration(y)) => (x, y, Num::Duration),
                (Num::Angle(x), Num::Angle(y)) => (x, y, Num::Angle),
                _ => return Err(ops::mismatch("mod", a.args_value(0), a.args_value(1))),
            };
            if y == 0.0 {
                return Err(division_by_zero());
            }
            make(math::floored_mod(x, y)).value()
        }
        "sqrt" => {
            a.arity(1, 1)?;
            let x = a.number(0)?;
            if x < 0.0 {
                return Err(domain(format!("`sqrt` needs a number that is not negative, not {x}.")));
            }
            Value::number(x.sqrt()).ok_or_else(not_finite)
        }
        "pow" => {
            a.arity(2, 2)?;
            let (x, y) = (a.number(0)?, a.number(1)?);
            if x < 0.0 && y.fract() != 0.0 {
                return Err(EvalError::new("R7004", "`pow` of a negative number needs a whole exponent."));
            }
            Value::number(math::pow(x, y)).ok_or_else(not_finite)
        }
        "sin" | "cos" => {
            a.arity(1, 1)?;
            let degrees = degrees(a, 0)?;
            let f = if a.name == "sin" { math::sin_degrees } else { math::cos_degrees };
            Value::number(f(degrees)).ok_or_else(not_finite)
        }
        "atan2" => {
            a.arity(2, 2)?;
            Value::angle(math::atan2_degrees(a.number(0)?, a.number(1)?)).ok_or_else(not_finite)
        }
        _ => Err(EvalError::new("D2602", format!("There is no function `{}`.", a.name))),
    }
}

impl Args<'_, '_> {
    /// The value at `i`, or `none` for messages when it is missing.
    fn args_value(&self, i: usize) -> &Value {
        self.value(i).unwrap_or(&Value::None)
    }
}

fn numeric(a: &Args<'_, '_>, i: usize) -> EvalResult<Num> {
    let value = a.value(i)?;
    Num::of(value).ok_or_else(|| kind_error(a.name, "a number, length, duration or angle", value))
}

/// An angle argument in degrees; a number is degrees (05 §15.1).
fn degrees(a: &Args<'_, '_>, i: usize) -> EvalResult<f64> {
    match a.value(i)? {
        Value::Angle(x) | Value::Number(x) => Ok(*x),
        other => Err(kind_error(a.name, "an angle", other)),
    }
}

/// `result`, widened to an angle when another N argument is an angle (a
/// number is already a px length).
fn widened(result: &Value, all: &[&Value]) -> EvalResult<Value> {
    match result {
        Value::Number(x) if all.iter().any(|v| matches!(v, Value::Angle(_))) => Ok(Value::Angle(*x)),
        other => Ok(other.clone()),
    }
}

/// `floor`, `ceil` and `round` with an optional step.
fn to_step(a: &Args<'_, '_>, f: fn(f64, f64) -> f64) -> EvalResult<Value> {
    a.arity(1, 2)?;
    let x = numeric(a, 0)?;
    let Some(step_value) = a.optional(1)? else {
        // Whole units: 1, 1ms, 1deg; both parts of a length.
        return x.map(|c| f(c, 1.0)).value();
    };
    let step =
        Num::of(step_value).ok_or_else(|| kind_error(a.name, "a step of the same kind", step_value))?;
    let (x, step) = widen(x, step).ok_or_else(|| ops::mismatch(a.name, a.args_value(0), step_value))?;
    let bad_step = || domain(format!("The step of `{}` must be positive and pure px or pure %.", a.name));
    match (x, step) {
        (Num::Length(px, pct), Num::Length(sp, sq)) => {
            if sq == 0.0 && sp > 0.0 {
                Num::Length(f(px, sp), pct).value()
            } else if sp == 0.0 && sq > 0.0 {
                Num::Length(px, f(pct, sq)).value()
            } else {
                Err(bad_step())
            }
        }
        (Num::Number(_), Num::Number(s))
        | (Num::Duration(_), Num::Duration(s))
        | (Num::Angle(_), Num::Angle(s)) => {
            if s <= 0.0 {
                return Err(bad_step());
            }
            x.map(|c| f(c, s)).value()
        }
        _ => Err(ops::mismatch(a.name, a.args_value(0), step_value)),
    }
}

/// `min` and `max`: the first extreme value wins ties (05 §15.1).
fn extreme(a: &Args<'_, '_>, want: Ordering) -> EvalResult<Value> {
    let items: Vec<&Value> = match a.form(|| usize::from(a.len() == 1)) {
        1 => {
            a.arity(1, 1)?;
            let list = a.list(0)?;
            if list.is_empty() {
                return Ok(Value::None);
            }
            list.iter().collect()
        }
        _ => {
            a.arity(2, usize::MAX)?;
            (0..a.len()).map(|i| a.value(i)).collect::<EvalResult<_>>()?
        }
    };
    let mut best: Option<&Value> = None;
    for item in &items {
        if Num::of(item).is_none() {
            return Err(kind_error(a.name, "numbers, lengths, durations or angles", item));
        }
        best = Some(match best {
            Some(current) if order(item, current)? != want => current,
            _ => item,
        });
    }
    match best {
        Some(best) => widened(best, &items),
        None => Ok(Value::None),
    }
}
