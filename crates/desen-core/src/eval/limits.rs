//! The value size limits of spec 07 §16 that evaluation enforces.

use std::rc::Rc;

use super::env::{EvalError, EvalResult};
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
/// `expr` node. Containers know their depth, so this is cheap.
pub fn nesting(value: &Value) -> usize {
    value.nesting()
}

/// Fails with R7008 when `value` nests deeper than the limit.
pub(crate) fn check_nesting(value: &Value) -> EvalResult<()> {
    if value.nesting() > VALUE_NESTING { Err(too_deep()) } else { Ok(()) }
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

fn value_work_sum(left: u64, right: u64) -> EvalResult<u64> {
    left.checked_add(right).ok_or_else(|| EvalError::new("R7201", "The native value work cost overflows."))
}

/// A summary retains its native immutable owner, so a temporary field view
/// cannot leave a dangling pointer key that later aliases a different value.
struct ValueSummary {
    _owner: Value,
    cost: u64,
}

pub(crate) struct ValueWork<'a> {
    step: &'a mut dyn FnMut(u64) -> EvalResult<()>,
    total: u64,
    summaries: std::collections::BTreeMap<(u8, usize, usize), ValueSummary>,
}

impl<'a> ValueWork<'a> {
    pub(crate) fn new(step: &'a mut dyn FnMut(u64) -> EvalResult<()>) -> Self {
        Self { step, total: 0, summaries: std::collections::BTreeMap::new() }
    }
    pub(crate) fn total(&self) -> u64 {
        self.total
    }

    pub(crate) fn charge(&mut self, cost: u64) -> EvalResult<()> {
        self.total = value_work_sum(self.total, cost)?;
        (self.step)(cost)
    }

    pub(crate) fn text(&mut self, text: &str) -> EvalResult<()> {
        // At most four UTF-8 bytes encode one code point. Charge this proven
        // lower bound before scanning text, then the remaining exact work.
        let prepaid = (text.len() as u64).div_ceil(64);
        self.charge(prepaid)?;
        check_text(text)?;
        let exact = (text.chars().count() as u64).div_ceil(16);
        self.charge(exact.saturating_sub(prepaid))
    }

    /// Validates actual immutable Values. Borrowed node-field wrappers describe
    /// their real collections; they do not add runtime nesting levels.
    pub(crate) fn validate(&mut self, value: &Value) -> EvalResult<u64> {
        check_nesting(value)?;
        let key = match value {
            Value::List(items) => Some((0, items.as_ptr() as usize, items.len())),
            Value::Record(fields) => Some((1, Rc::as_ptr(fields) as usize, 0)),
            Value::Expr(node) => Some((2, &**node as *const crate::syntax::node::Node as usize, 0)),
            Value::Text(text) | Value::Symbol(text) | Value::Path(text) => {
                Some((3, text.as_ptr() as usize, text.len()))
            }
            _ => None,
        };
        if let Some(summary) = key.and_then(|key| self.summaries.get(&key)) {
            let cost = summary.cost;
            self.charge(cost)?;
            return Ok(cost);
        }
        let before = self.total;
        match value {
            Value::Text(text) | Value::Symbol(text) | Value::Path(text) => self.text(text)?,
            Value::List(items) => {
                check_entries(items.len())?;
                self.charge(items.len() as u64)?;
                for item in items.iter() {
                    self.validate(item)?;
                }
            }
            Value::Record(fields) => {
                check_entries(fields.len())?;
                self.charge(fields.len() as u64)?;
                for (name, item) in fields.iter() {
                    self.validate(&Value::Text(name.clone()))?;
                    self.validate(item)?;
                }
            }
            Value::Expr(node) => self.map(crate::eval::node_map::FieldMap::Node(node))?,
            _ => {}
        }
        let cost = self.total - before;
        if let Some(key) = key {
            self.summaries.insert(key, ValueSummary { _owner: value.clone(), cost });
        }
        Ok(cost)
    }

    fn map(&mut self, map: crate::eval::node_map::FieldMap<'_>) -> EvalResult<()> {
        check_entries(map.entry_count())?;
        self.charge(map.entry_count() as u64)?;
        map.visit(&mut |name, value| {
            self.text(name)?;
            self.field(value)
        })
    }

    fn field(&mut self, field: crate::eval::node_map::FieldValue<'_>) -> EvalResult<()> {
        use crate::eval::node_map::FieldValue;
        match field {
            FieldValue::Native(value) => {
                self.validate(value)?;
            }
            FieldValue::Text(text) => {
                self.validate(&Value::Text(text.clone()))?;
            }
            FieldValue::StaticText(text) | FieldValue::Symbol(text) => self.text(text)?,
            FieldValue::List(items) => {
                check_entries(items.entry_count())?;
                self.charge(items.entry_count() as u64)?;
                for i in 0..items.entry_count() {
                    self.field(items.at(i))?;
                }
            }
            FieldValue::Map(map) => self.map(map)?,
            FieldValue::Hole => {
                self.validate(&crate::syntax::node::expr(crate::syntax::node::Node::Hole))?;
            }
            FieldValue::Boolean(_) | FieldValue::None => {}
        }
        Ok(())
    }
}

/// Exact canonical byte cost, independent of a formatter grammar. Internal
/// checked file strings keep native file diagnostics; they are not runtime
/// text Values and acquire no new runtime text limit here.
pub(crate) struct ByteWork<'w, 'a> {
    work: &'w mut ValueWork<'a>,
    bytes: u64,
}
impl<'w, 'a> ByteWork<'w, 'a> {
    pub(crate) fn new(work: &'w mut ValueWork<'a>) -> Self {
        Self { work, bytes: 0 }
    }
    pub(crate) fn write(&mut self, chunk: &str) -> EvalResult<()> {
        self.write_bytes(chunk.as_bytes())
    }
    /// Charge the actual bytes that a pure reader consumes, including invalid
    /// UTF-8. They share the same canonical-source rounding accumulator.
    pub(crate) fn write_bytes(&mut self, chunk: &[u8]) -> EvalResult<()> {
        let bytes = value_work_sum(self.bytes, chunk.len() as u64)?;
        self.work.charge(bytes.div_ceil(16) - self.bytes.div_ceil(16))?;
        self.bytes = bytes;
        Ok(())
    }
}

/// A real runtime source text uses the same exact byte sink and the existing
/// code-point limit. Check each chunk before a destination allocates it.
pub(crate) struct SourceWork<'w, 'a> {
    bytes: ByteWork<'w, 'a>,
    points: usize,
}
impl<'w, 'a> SourceWork<'w, 'a> {
    pub(crate) fn new(work: &'w mut ValueWork<'a>) -> Self {
        Self { bytes: ByteWork::new(work), points: 0 }
    }
    pub(crate) fn write(&mut self, chunk: &str) -> EvalResult<()> {
        let points = self.points.checked_add(chunk.chars().count()).ok_or_else(too_long_text)?;
        if points > TEXT_CODE_POINTS {
            return Err(too_long_text());
        }
        self.bytes.write(chunk)?;
        self.points = points;
        Ok(())
    }
}
