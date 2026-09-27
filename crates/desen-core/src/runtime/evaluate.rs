//! The runtime's calls into the evaluator (`crate::eval`), in one place.

use crate::eval::{Env, EvalError, EvalResult, Locals};
use crate::syntax::node::{MatchArm, MatchSubject};
use crate::types::{Type, TypeEnv, Zero};
use crate::value::Value;

/// Evaluates a document value at a site.
pub(crate) fn value(value: &Value, _locals: &mut Locals, _env: &mut dyn Env) -> EvalResult<Value> {
    match value {
        Value::Expr(_) => Err(EvalError::new("R7005", "Expressions need the evaluator.")),
        plain => Ok(plain.clone()),
    }
}

/// A test position (05 §8.4): `true`, or an optional holding a value.
pub(crate) fn test(test: &Value, locals: &mut Locals, env: &mut dyn Env) -> EvalResult<bool> {
    Ok(match value(test, locals, env)? {
        Value::Boolean(b) => b,
        Value::None => false,
        _ => true,
    })
}

/// The index of the first `match` arm that matches (05 §10), if any.
pub(crate) fn match_arm(
    _subject: &MatchSubject,
    _arms: &[MatchArm],
    _locals: &mut Locals,
    _env: &mut dyn Env,
) -> EvalResult<Option<usize>> {
    Err(EvalError::new("R7005", "`match` needs the evaluator."))
}

/// The boundary conversion and `any` cast (05 §3.8, §12).
pub(crate) fn convert(value: Value, _ty: &Type, _types: &dyn TypeEnv) -> EvalResult<Value> {
    Ok(value)
}

/// Whether a value already is a value of the type.
pub(crate) fn fits(_value: &Value, _ty: &Type, _types: &dyn TypeEnv) -> bool {
    true
}

/// One step of an lvalue after its base.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Step {
    Field(std::rc::Rc<str>),
    Index(Value),
    Select { field: std::rc::Rc<str>, value: Value },
    Tree { field: std::rc::Rc<str>, value: Value },
}

fn missing() -> EvalError {
    EvalError::new("R7002", "The write target names nothing.")
}

fn children(node: &Value) -> Option<&[Value]> {
    match node {
        Value::Record(record) => match record.get("children") {
            None | Some(Value::None) => Some(&[]),
            Some(Value::List(items)) => Some(items),
            Some(_) => None,
        },
        _ => None,
    }
}

/// Writes through `steps` below `root` and returns the new root.
pub(crate) fn update(
    root: &Value,
    steps: &[Step],
    f: &mut dyn FnMut(Option<&Value>) -> EvalResult<Value>,
) -> EvalResult<Value> {
    let Some((step, rest)) = steps.split_first() else { return f(Some(root)) };
    match (root, step) {
        (Value::Record(record), Step::Field(key)) | (Value::Record(record), Step::Index(Value::Text(key))) => {
            let new = match record.get(key) {
                Some(child) => update(child, rest, f)?,
                None if rest.is_empty() => f(None)?,
                None => return Err(missing()),
            };
            let mut out = (**record).clone();
            out.insert(key.clone(), new);
            Ok(Value::record(out))
        }
        (Value::List(items), Step::Index(Value::Number(i)))
            if i.fract() == 0.0 && *i >= 0.0 && (*i as usize) < items.len() =>
        {
            let i = *i as usize;
            let mut out = items.to_vec();
            let child = out.get(i).cloned().ok_or_else(missing)?;
            if let Some(slot) = out.get_mut(i) {
                *slot = update(&child, rest, f)?;
            }
            Ok(Value::list(out))
        }
        (Value::List(items), Step::Select { field, value }) => {
            let i = items
                .iter()
                .position(|item| matches!(item, Value::Record(r) if r.get(field).unwrap_or(&Value::None) == value))
                .ok_or_else(missing)?;
            let mut out = items.to_vec();
            let child = out.get(i).cloned().ok_or_else(missing)?;
            if let Some(slot) = out.get_mut(i) {
                *slot = update(&child, rest, f)?;
            }
            Ok(Value::list(out))
        }
        (Value::Record(_), Step::Tree { field, value }) => {
            let items = children(root).ok_or_else(missing)?;
            for (i, child) in items.iter().enumerate() {
                let found = matches!(child, Value::Record(r) if r.get(field).unwrap_or(&Value::None) == value);
                let result = if found {
                    Some(update(child, rest, f)?)
                } else if contains(child, field, value) {
                    Some(update(child, steps, f)?)
                } else {
                    None
                };
                if let (Some(new), Value::Record(record)) = (result, root) {
                    let mut list = items.to_vec();
                    if let Some(slot) = list.get_mut(i) {
                        *slot = new;
                    }
                    let mut out = (**record).clone();
                    out.insert(std::rc::Rc::from("children"), Value::list(list));
                    return Ok(Value::record(out));
                }
            }
            Err(missing())
        }
        _ => Err(missing()),
    }
}

/// Whether a descendant of `node` has `field` equal to `value`.
fn contains(node: &Value, field: &str, value: &Value) -> bool {
    children(node).is_some_and(|items| {
        items.iter().any(|child| {
            matches!(child, Value::Record(r) if r.get(field).unwrap_or(&Value::None) == value)
                || contains(child, field, value)
        })
    })
}

/// Reads through steps; a step that does not apply gives `none`.
pub(crate) fn read_path(root: &Value, steps: &[Step]) -> Value {
    let mut out = Value::None;
    let _ = update(root, steps, &mut |current| {
        out = current.cloned().unwrap_or(Value::None);
        Ok(out.clone())
    });
    out
}

/// A zero value as a value (05 §2.3).
pub(crate) fn zero(zero: &Zero) -> Value {
    use crate::value::Color;
    use std::rc::Rc;
    match zero {
        Zero::False => Value::Boolean(false),
        Zero::Zero => Value::Number(0.0),
        Zero::Duration => Value::Duration(0.0),
        Zero::Angle => Value::Angle(0.0),
        Zero::Flex => Value::Flex(0.0),
        Zero::Color => Value::Color(Color { r: 0, g: 0, b: 0, a: 0 }),
        Zero::Time => Value::None,
        Zero::EmptyText => Value::Text(Rc::from("")),
        Zero::EmptyList => Value::list(Vec::new()),
        Zero::EmptyMap => Value::record(crate::value::Record::new()),
        Zero::None => Value::None,
        Zero::Symbol(name) => Value::Symbol(name.clone()),
        Zero::Record(fields) => Value::record(fields.iter().map(|(n, z)| (n.clone(), self::zero(z))).collect()),
    }
}
