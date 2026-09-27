//! `logic.functions.collection` (spec 05 §15.4).
//!
//! A lambda runs exactly once per element, in list order (05 §14.4 item
//! 4); functions that look for a first match still run it on every element.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::rc::Rc;

use super::{Args, Lambda, domain, kind_error};
use crate::eval::cast;
use crate::eval::env::{EvalError, EvalResult};
use crate::eval::expr::Eval;
use crate::eval::limits::{self, COLLECTION_ENTRIES};
use crate::eval::ops::{self, Num, equal, equality_key, kind_name, mixed_lengths, widen};
use crate::eval::text::Aligned;
use crate::types::{Type, TypeEnv, zero_value};
use crate::unicode::grapheme_count;
use crate::value::{Record, Value};

pub(super) fn call(ev: &mut Eval<'_>, a: &Args<'_, '_>) -> EvalResult<Value> {
    match a.name {
        "count" => {
            a.arity(1, 2)?;
            let form = a.form(|| match (a.len(), a.value(0)) {
                (2, _) => 3,
                (_, Ok(Value::Record(_))) => 1,
                (_, Ok(Value::Text(_))) => 2,
                _ => 0,
            });
            let count = match form {
                1 => a.map(0)?.len(),
                2 => grapheme_count(a.text(0)?),
                3 => run_tests(ev, a.list(0)?, a.lambda(1)?)?.iter().filter(|t| **t).count(),
                _ => a.list(0)?.len(),
            };
            Ok(Value::Number(count as f64))
        }
        "first" | "last" => {
            a.arity(1, 1)?;
            let items = a.list(0)?;
            let item = if a.name == "first" { items.first() } else { items.last() };
            Ok(item.cloned().unwrap_or(Value::None))
        }
        "find" | "find-index" => {
            a.arity(2, 2)?;
            let items = a.list(0)?;
            let tests = run_tests(ev, items, a.lambda(1)?)?;
            let found = tests.iter().position(|t| *t);
            Ok(match (found, a.name) {
                (Some(i), "find") => items.get(i).cloned().unwrap_or(Value::None),
                (Some(i), _) => Value::Number(i as f64),
                (None, _) => Value::None,
            })
        }
        "index-of" => {
            a.arity(2, 2)?;
            match a.form(|| usize::from(matches!(a.value(0), Ok(Value::Text(_))))) {
                1 => {
                    let (t, part) = (a.text(0)?, a.text(1)?);
                    if part.is_empty() {
                        return Ok(Value::Number(0.0));
                    }
                    let aligned = Aligned::new(t);
                    Ok(aligned
                        .find(part, 0)
                        .map_or(Value::None, |at| Value::Number(aligned.index_of_offset(at) as f64)))
                }
                _ => {
                    let (items, v) = (a.list(0)?, a.value(1)?);
                    Ok(items
                        .iter()
                        .position(|item| equal(item, v))
                        .map_or(Value::None, |i| Value::Number(i as f64)))
                }
            }
        }
        "filter" => {
            a.arity(2, 2)?;
            let items = a.list(0)?;
            let tests = run_tests(ev, items, a.lambda(1)?)?;
            Ok(limits::sublist(
                items.iter().zip(tests).filter(|(_, t)| *t).map(|(item, _)| item.clone()).collect(),
            ))
        }
        "map" => {
            a.arity(2, 2)?;
            let f = a.lambda(1)?;
            let mut out = Vec::new();
            for (i, item) in a.list(0)?.iter().enumerate() {
                out.push(f.run(ev, item, i as f64)?);
            }
            limits::list(out)
        }
        "all" | "some" => {
            a.arity(2, 2)?;
            let tests = run_tests(ev, a.list(0)?, a.lambda(1)?)?;
            Ok(Value::Boolean(if a.name == "all" {
                tests.iter().all(|t| *t)
            } else {
                tests.iter().any(|t| *t)
            }))
        }
        "sort" => sort(ev, a),
        "reverse" => {
            a.arity(1, 1)?;
            Ok(limits::sublist(a.list(0)?.iter().rev().cloned().collect()))
        }
        "slice" => {
            a.arity(2, 3)?;
            let start = a.number(1)?;
            let end = match a.optional(2)? {
                Some(Value::Number(end)) => Some(*end),
                Some(other) => return Err(kind_error(a.name, "a number", other)),
                None => None,
            };
            match a.form(|| usize::from(matches!(a.value(0), Ok(Value::Text(_))))) {
                1 => {
                    let text = a.text(0)?;
                    let aligned = Aligned::new(text);
                    let (from, to) = slice_range(aligned.count(), start, end);
                    Ok(Value::text(text.get(aligned.offset(from)..aligned.offset(to)).unwrap_or_default()))
                }
                _ => {
                    let items = a.list(0)?;
                    let (from, to) = slice_range(items.len(), start, end);
                    Ok(limits::sublist(items.get(from..to).unwrap_or_default().to_vec()))
                }
            }
        }
        "concat" => {
            a.arity(2, usize::MAX)?;
            let mut out = Vec::new();
            for i in 0..a.len() {
                let items = a.list(i)?;
                limits::check_entries(out.len() + items.len())?;
                out.extend(items.iter().cloned());
            }
            Ok(limits::sublist(out))
        }
        "flatten" => {
            a.arity(1, 1)?;
            let mut out = Vec::new();
            for item in a.list(0)? {
                match item {
                    Value::List(inner) => {
                        limits::check_entries(out.len() + inner.len())?;
                        out.extend(inner.iter().cloned());
                    }
                    other => return Err(kind_error(a.name, "a list of lists", other)),
                }
            }
            Ok(limits::sublist(out))
        }
        "compact" => {
            a.arity(1, 1)?;
            Ok(limits::sublist(a.list(0)?.iter().filter(|item| !item.is_none()).cloned().collect()))
        }
        "unique" => {
            a.arity(1, 2)?;
            let items = a.list(0)?;
            let by_key = a.form(|| usize::from(a.len() == 2)) == 1;
            let keys = if by_key { run_keys(ev, items, a.lambda(1)?)? } else { items.to_vec() };
            let mut seen = Seen::default();
            let mut out = Vec::new();
            for (item, key) in items.iter().zip(&keys) {
                if seen.find_or_add(key, out.len()).is_none() {
                    out.push(item.clone());
                }
            }
            Ok(limits::sublist(out))
        }
        "group-by" => {
            a.arity(2, 2)?;
            let items = a.list(0)?;
            let keys = run_keys(ev, items, a.lambda(1)?)?;
            let mut seen = Seen::default();
            let mut groups: Vec<(&Value, Vec<Value>)> = Vec::new();
            for (item, key) in items.iter().zip(&keys) {
                match seen.find_or_add(key, groups.len()) {
                    Some(group) => {
                        if let Some((_, members)) = groups.get_mut(group) {
                            members.push(item.clone());
                        }
                    }
                    None => groups.push((key, vec![item.clone()])),
                }
            }
            let out = groups
                .into_iter()
                .map(|(key, members)| {
                    Value::record(Record::from_iter([
                        (Rc::from("key"), key.clone()),
                        (Rc::from("items"), Value::list(members)),
                    ]))
                })
                .collect();
            limits::list(out)
        }
        "sum" => {
            a.arity(1, 2)?;
            let items = a.list(0)?;
            let mapped = a.form(|| usize::from(a.len() == 2)) == 1;
            let terms = if mapped { run_keys(ev, items, a.lambda(1)?)? } else { items.to_vec() };
            if terms.is_empty() {
                return Ok(empty_sum(a.result_type(ev), ev.env.types()));
            }
            let mut total = Value::Number(0.0);
            for (i, term) in terms.iter().enumerate() {
                if Num::of(term).is_none() {
                    return Err(kind_error(a.name, "numbers, lengths, durations or angles", term));
                }
                // The first term sets the kind.
                total = if i == 0 {
                    term.clone()
                } else {
                    ops::arithmetic(crate::syntax::node::BinaryOp::Add, &total, term)?
                };
            }
            Ok(total)
        }
        "keys" | "values" | "entries" => {
            a.arity(1, 1)?;
            let map = a.map(0)?;
            let out: Vec<Value> = map
                .iter()
                .map(|(key, value)| match a.name {
                    "keys" => Value::Text(key.clone()),
                    "values" => value.clone(),
                    _ => Value::record(Record::from_iter([
                        (Rc::from("key"), Value::Text(key.clone())),
                        (Rc::from("value"), value.clone()),
                    ])),
                })
                .collect();
            limits::list(out)
        }
        "to-map" => {
            a.arity(2, 3)?;
            let items = a.list(0)?;
            let keys = run_keys(ev, items, a.lambda(1)?)?;
            let mapped = a.form(|| usize::from(a.len() == 3)) == 1;
            let values = if mapped { run_keys(ev, items, a.lambda(2)?)? } else { items.to_vec() };
            let mut out = Record::new();
            for (key, value) in keys.into_iter().zip(values) {
                match key {
                    // A repeated key keeps its first place and takes the last value.
                    Value::Text(key) => out.insert(key, value),
                    other => return Err(kind_error(a.name, "text keys", &other)),
                }
            }
            let value = Value::record(out);
            limits::check_nesting(&value)?;
            Ok(value)
        }
        "range" => {
            a.arity(1, 3)?;
            let (start, end) = match a.form(|| usize::from(a.len() > 1)) {
                0 => (0.0, a.number(0)?),
                _ => (a.number(0)?, a.number(1)?),
            };
            let step = if a.len() == 3 { a.number(2)? } else { 1.0 };
            if step == 0.0 {
                return Err(domain("The step of `range` cannot be 0."));
            }
            let mut out = Vec::new();
            for k in 0.. {
                let x = start + k as f64 * step;
                if !x.is_finite() {
                    return Err(ops::not_finite());
                }
                if (step > 0.0 && x >= end) || (step < 0.0 && x <= end) {
                    break;
                }
                if out.len() >= COLLECTION_ENTRIES {
                    return Err(limits::too_many_entries());
                }
                out.push(Value::Number(x + 0.0));
            }
            Ok(Value::list(out))
        }
        _ => Err(EvalError::new("D2602", format!("There is no function `{}`.", a.name))),
    }
}

/// The sum of an empty list: the zero value of the call's `N` (05 §15.4,
/// §2.3). An `N` no argument bound, as for `list<never>`, is a number.
fn empty_sum(n: Option<&Type>, types: &dyn TypeEnv) -> Value {
    n.filter(|n| matches!(n, Type::Number | Type::Length | Type::Duration | Type::Angle))
        .and_then(|n| zero_value(n, types))
        .map_or(Value::Number(0.0), |zero| cast::zero(&zero))
}

/// Runs a test lambda once per element, in order.
fn run_tests(ev: &mut Eval<'_>, items: &[Value], f: Lambda<'_>) -> EvalResult<Vec<bool>> {
    items.iter().enumerate().map(|(i, item)| f.test(ev, item, i as f64)).collect()
}

/// Runs a key or value lambda once per element, in order.
fn run_keys(ev: &mut Eval<'_>, items: &[Value], f: Lambda<'_>) -> EvalResult<Vec<Value>> {
    items.iter().enumerate().map(|(i, item)| f.run(ev, item, i as f64)).collect()
}

/// The distinct values seen so far by deep equality (05 §7.2), found
/// through their equality keys in log n instead of a pairwise scan.
#[derive(Default)]
struct Seen<'v> {
    keys: BTreeMap<Vec<u8>, Vec<(&'v Value, usize)>>,
}

impl<'v> Seen<'v> {
    /// The slot recorded for the first value equal to `value`; `None` after
    /// recording `value` with `slot` when it is the first.
    fn find_or_add(&mut self, value: &'v Value, slot: usize) -> Option<usize> {
        let candidates = self.keys.entry(equality_key(value)).or_default();
        if let Some((_, found)) = candidates.iter().find(|(seen, _)| equal(seen, value)) {
            return Some(*found);
        }
        candidates.push((value, slot));
        None
    }
}

/// The `[from, to)` range of `slice` over `len` items (05 §15.4):
/// negative indices count from the end, fractions truncate toward zero,
/// out-of-range indices clamp, and `end ≤ start` is empty.
fn slice_range(len: usize, start: f64, end: Option<f64>) -> (usize, usize) {
    let n = len as f64;
    let at = |x: f64| {
        let x = x.trunc();
        let x = if x < 0.0 { x + n } else { x };
        x.clamp(0.0, n) as usize
    };
    let from = at(start);
    let to = end.map_or(len, at);
    if to <= from { (from, from) } else { (from, to) }
}

/// A sort key (05 §14.3 item 5): an `Ord`, a boolean or a symbol; `none`
/// sorts last in both orders.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Key<'v> {
    None,
    Scalar(f64),
    Text(&'v str),
    Boolean(bool),
}

/// Checks that every key can be compared with every other and returns them
/// in a form with a total order. Mixed kinds are R7006; lengths that are
/// neither all pure px nor all pure % are R7004.
fn sort_keys<'v>(keys: &'v [Value]) -> EvalResult<Vec<Key<'v>>> {
    #[derive(PartialEq, Clone, Copy)]
    enum Kind {
        Numeric(Num),
        Time,
        Text,
        Symbol,
        Boolean,
    }
    let kind_of = |value: &Value| match value {
        Value::Time(_) => Some(Kind::Time),
        Value::Text(_) => Some(Kind::Text),
        Value::Symbol(_) => Some(Kind::Symbol),
        Value::Boolean(_) => Some(Kind::Boolean),
        other => Num::of(other).map(Kind::Numeric),
    };
    let mut seen: Option<(Kind, &Value)> = None;
    let (mut any_px, mut any_pct) = (false, false);
    for key in keys.iter().filter(|k| !k.is_none()) {
        let kind = kind_of(key)
            .ok_or_else(|| EvalError::new("R7006", format!("A {} cannot be a sort key.", kind_name(key))))?;
        match kind {
            Kind::Numeric(Num::Length(px, pct)) => {
                any_px |= px != 0.0;
                any_pct |= pct != 0.0;
            }
            // A number next to lengths is a px length.
            Kind::Numeric(Num::Number(x)) => any_px |= x != 0.0,
            _ => {}
        }
        if let Some((first, first_value)) = seen {
            let compatible = match (first, kind) {
                (Kind::Numeric(x), Kind::Numeric(y)) => widen(x, y).is_some(),
                (x, y) => std::mem::discriminant(&x) == std::mem::discriminant(&y),
            };
            if !compatible {
                return Err(ops::mismatch("sort", first_value, key));
            }
        } else {
            seen = Some((kind, key));
        }
    }
    if any_px && any_pct {
        return Err(mixed_lengths());
    }
    Ok(keys
        .iter()
        .map(|key| match key {
            Value::None => Key::None,
            Value::Text(t) | Value::Symbol(t) => Key::Text(t),
            Value::Boolean(b) => Key::Boolean(*b),
            Value::Time(x) => Key::Scalar(*x + 0.0),
            // All lengths share one pure part, so the sum orders them.
            other => Key::Scalar(match Num::of(other) {
                Some(Num::Length(px, pct)) => px + pct,
                Some(Num::Number(x) | Num::Duration(x) | Num::Angle(x)) => x + 0.0,
                None => 0.0,
            }),
        })
        .collect())
}

fn compare_keys(a: &Key<'_>, b: &Key<'_>, descending: bool) -> Ordering {
    let ordering = match (a, b) {
        (Key::None, Key::None) => return Ordering::Equal,
        (Key::None, _) => return Ordering::Greater,
        (_, Key::None) => return Ordering::Less,
        (Key::Scalar(x), Key::Scalar(y)) => x.total_cmp(y),
        (Key::Text(x), Key::Text(y)) => x.as_bytes().cmp(y.as_bytes()),
        (Key::Boolean(x), Key::Boolean(y)) => x.cmp(y),
        _ => Ordering::Equal,
    };
    if descending { ordering.reverse() } else { ordering }
}

fn sort(ev: &mut Eval<'_>, a: &Args<'_, '_>) -> EvalResult<Value> {
    a.arity(1, 3)?;
    let items = a.list(0)?;
    let by_lambda = a.form(|| usize::from(a.is_lambda(1))) == 1;
    let order_at = if by_lambda { 2 } else { 1 };
    let descending = match a.optional(order_at)? {
        None => false,
        Some(Value::Symbol(name)) if &**name == "ascending" => false,
        Some(Value::Symbol(name)) if &**name == "descending" => true,
        Some(other) => return Err(kind_error(a.name, "`ascending` or `descending`", other)),
    };
    if a.len() > order_at + 1 {
        a.arity(0, order_at + 1)?;
    }
    let keys = if by_lambda { run_keys(ev, items, a.lambda(1)?)? } else { items.to_vec() };
    let sort_keys = sort_keys(&keys)?;
    let mut order: Vec<usize> = (0..items.len()).collect();
    order.sort_by(|&i, &j| match (sort_keys.get(i), sort_keys.get(j)) {
        (Some(x), Some(y)) => compare_keys(x, y, descending),
        _ => Ordering::Equal,
    });
    Ok(limits::sublist(order.into_iter().filter_map(|i| items.get(i).cloned()).collect()))
}
