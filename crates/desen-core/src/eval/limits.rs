//! The value size limits of spec 07 §16 that evaluation enforces.

use super::env::{EvalError, EvalResult};
use crate::syntax::normal::for_each_child;
use crate::value::Value;

/// COLLECTION_ENTRIES: the entries of one list or map.
pub const COLLECTION_ENTRIES: usize = 1_000_000;

/// TEXT_CODE_POINTS: the code points of one text.
pub const TEXT_CODE_POINTS: usize = 16_000_000;

/// VALUE_NESTING: how deep runtime values nest.
pub const VALUE_NESTING: usize = 256;

pub(crate) fn too_many_entries() -> EvalError {
    EvalError::new("R7007", format!("A list or map would hold more than {COLLECTION_ENTRIES} entries."))
}

pub(crate) fn too_long_text() -> EvalError {
    EvalError::new("R7007", format!("A text would hold more than {TEXT_CODE_POINTS} code points."))
}

pub(crate) fn too_deep() -> EvalError {
    EvalError::new("R7008", format!("A value would nest deeper than {VALUE_NESTING} levels."))
}

/// Fails with R7007 when a collection of `count` entries is over the limit.
pub(crate) fn check_entries(count: usize) -> EvalResult<()> {
    if count > COLLECTION_ENTRIES { Err(too_many_entries()) } else { Ok(()) }
}

/// Fails with R7007 when `text` has more code points than the limit. Byte
/// length bounds the code point count from above, so short texts are cheap.
pub(crate) fn check_text(text: &str) -> EvalResult<()> {
    if text.len() > TEXT_CODE_POINTS && text.chars().count() > TEXT_CODE_POINTS {
        Err(too_long_text())
    } else {
        Ok(())
    }
}

/// How deep `value` nests: 0 for a scalar, 1 for a flat list, record or
/// `expr` node. Stops counting once the limit is passed.
pub fn nesting(value: &Value) -> usize {
    // Parts are shared through `Rc`, so the owned stack is cheap.
    let mut deepest = 0;
    let mut stack: Vec<(Value, usize)> = vec![(value.clone(), 0)];
    while let Some((value, depth)) = stack.pop() {
        let container = matches!(value, Value::List(_) | Value::Record(_) | Value::Expr(_));
        deepest = deepest.max(depth + usize::from(container));
        if deepest > VALUE_NESTING {
            break;
        }
        match &value {
            Value::List(items) => stack.extend(items.iter().map(|item| (item.clone(), depth + 1))),
            Value::Record(record) => stack.extend(record.iter().map(|(_, v)| (v.clone(), depth + 1))),
            Value::Expr(node) => for_each_child(node, &mut |child| stack.push((child.clone(), depth + 1))),
            _ => {}
        }
    }
    deepest
}

/// Fails with R7008 when `value` nests deeper than the limit.
pub(crate) fn check_nesting(value: &Value) -> EvalResult<()> {
    if nesting(value) > VALUE_NESTING { Err(too_deep()) } else { Ok(()) }
}

/// A list value, checked against the entry and nesting limits.
pub(crate) fn list(items: Vec<Value>) -> EvalResult<Value> {
    check_entries(items.len())?;
    let value = Value::list(items);
    check_nesting(&value)?;
    Ok(value)
}

/// A list whose items come from an already checked value, so its nesting
/// cannot grow (a slice, a filter, a reorder).
pub(crate) fn sublist(items: Vec<Value>) -> Value {
    Value::list(items)
}

/// A text value, NFC-normalized and checked against the length limit.
pub(crate) fn text(text: &str) -> EvalResult<Value> {
    check_text(text)?;
    Ok(Value::text(text))
}
