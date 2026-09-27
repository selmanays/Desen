//! `logic.functions.data` (spec 05 §15.8): datapath access and the tree
//! functions.
//!
//! Records and maps share one runtime representation, so these functions
//! treat both as maps; the boundary conversion that follows the call
//! (05 §3.8) projects the result back onto the declared type and fails
//! with R7006 when a required field went missing. A lambda runs exactly
//! once per visited node, in pre-order; its second parameter is the depth,
//! 1 for the root's children.

use std::rc::Rc;

use super::{Args, Lambda, kind_error};
use crate::eval::env::{EvalError, EvalResult};
use crate::eval::expr::Eval;
use crate::eval::limits::{self, VALUE_NESTING};
use crate::eval::node_map::{node_fields, node_from_fields};
use crate::eval::select::{self, CHILDREN, list_position, with_key};
use crate::value::{Record, Value};

fn missing_path() -> EvalError {
    EvalError::new("R7002", "The datapath names nothing to write to.")
}

fn path_arg<'c>(a: &Args<'c, '_>, i: usize) -> EvalResult<&'c [Value]> {
    let path = a.list(i)?;
    match path.iter().find(|step| !matches!(step, Value::Text(_) | Value::Number(_))) {
        Some(bad) => Err(kind_error(a.name, "a datapath of texts and numbers", bad)),
        None => Ok(path),
    }
}

/// One `get` step: a map key or record field, a list index, or an `expr`
/// field; `none` when it does not apply.
fn get_step(value: &Value, step: &Value) -> Value {
    match (value, step) {
        (Value::Record(record), Value::Text(key)) => record.get(key).cloned().unwrap_or(Value::None),
        (Value::List(items), index) => {
            list_position(items.len(), index).and_then(|i| items.get(i)).cloned().unwrap_or(Value::None)
        }
        (Value::Expr(node), Value::Text(field)) => {
            node_fields(node).get(field).cloned().unwrap_or(Value::None)
        }
        _ => Value::None,
    }
}

/// Rebuilds an `expr` from edited fields; a result that no longer fits the
/// op table is R7006.
fn rebuilt_expr(fields: &Record) -> EvalResult<Value> {
    let op = match fields.get("op") {
        Some(Value::Text(op)) => op.clone(),
        _ => return Err(EvalError::new("R7006", "An `expr` needs a text `op`.")),
    };
    node_from_fields(&op, fields)
        .map(|node| Value::Expr(Rc::new(node)))
        .map_err(|message| EvalError::new("R7006", message))
}

/// Replaces the value at `path` below `value` with `f(current)`. The last
/// step may create a map key or append at `count` when `append` is set.
fn edit(
    value: &Value,
    path: &[Value],
    append: bool,
    f: &mut dyn FnMut(Option<&Value>) -> EvalResult<Option<Value>>,
) -> EvalResult<Option<Value>> {
    let Some((step, rest)) = path.split_first() else {
        return f(Some(value));
    };
    // Every resolved step goes one level down, so a path longer than the
    // nesting limit cannot resolve; this also bounds the recursion.
    if path.len() > VALUE_NESTING + 1 {
        return Err(limits::too_deep());
    }
    match (value, step) {
        (Value::Record(record), Value::Text(key)) => {
            let new = match record.get(key) {
                Some(child) => edit(child, rest, append, f)?,
                None if rest.is_empty() => f(None)?,
                None => return Err(missing_path()),
            };
            let mut out = (**record).clone();
            match new {
                Some(new) => out.insert(key.clone(), new),
                None => {
                    out = out.iter().filter(|(k, _)| *k != key).map(|(k, v)| (k.clone(), v.clone())).collect()
                }
            }
            Ok(Some(Value::record(out)))
        }
        (Value::List(items), index) => {
            let mut out = items.to_vec();
            match list_position(items.len(), index) {
                Some(i) => {
                    let current = items.get(i).ok_or_else(missing_path)?;
                    match edit(current, rest, append, f)? {
                        Some(new) => {
                            if let Some(slot) = out.get_mut(i) {
                                *slot = new;
                            }
                        }
                        None => {
                            out.remove(i);
                        }
                    }
                }
                None if append && rest.is_empty() && *index == Value::Number(items.len() as f64) => {
                    limits::check_entries(items.len() + 1)?;
                    match f(None)? {
                        Some(new) => out.push(new),
                        None => return Ok(Some(value.clone())),
                    }
                }
                None => return Err(missing_path()),
            }
            Ok(Some(Value::list(out)))
        }
        (Value::Expr(node), Value::Text(field)) => {
            let mut fields = node_fields(node);
            let current = fields.get(field).cloned().ok_or_else(missing_path)?;
            let new = edit(&current, rest, append, f)?.unwrap_or(Value::None);
            fields.insert(field.clone(), new);
            rebuilt_expr(&fields).map(Some)
        }
        _ => Err(missing_path()),
    }
}

pub(super) fn call(ev: &mut Eval<'_>, a: &Args<'_, '_>) -> EvalResult<Value> {
    match a.name {
        "get" => {
            a.arity(2, 2)?;
            let mut current = a.value(0)?.clone();
            for step in path_arg(a, 1)? {
                current = get_step(&current, step);
            }
            Ok(current)
        }
        "put" => {
            a.arity(3, 3)?;
            let x = a.value(2)?;
            let result = edit(a.value(0)?, path_arg(a, 1)?, true, &mut |_| Ok(Some(x.clone())))?;
            checked(result.unwrap_or(Value::None))
        }
        "merge" => {
            a.arity(3, 3)?;
            let fields = a.map(2)?;
            let result = edit(a.value(0)?, path_arg(a, 1)?, false, &mut |current| match current {
                Some(Value::Record(record)) => {
                    let mut out = (**record).clone();
                    for (key, value) in fields.iter() {
                        out.insert(key.clone(), value.clone());
                    }
                    Ok(Some(Value::record(out)))
                }
                Some(other) => Err(kind_error("merge", "a record or a map at the path", other)),
                None => Err(missing_path()),
            })?;
            checked(result.unwrap_or(Value::None))
        }
        "delete-at" => {
            a.arity(2, 2)?;
            let (value, path) = (a.value(0)?, path_arg(a, 1)?);
            if path.is_empty() {
                return Ok(value.clone());
            }
            // A missing target leaves the value unchanged.
            match edit(value, path, false, &mut |_| Ok(None)) {
                Ok(result) => Ok(result.unwrap_or(Value::None)),
                Err(error) if error.code == "R7002" => Ok(value.clone()),
                Err(error) => Err(error),
            }
        }
        "tree-find" | "tree-path" => {
            a.arity(2, 2)?;
            let root = a.value(0)?;
            let f = a.lambda(1)?;
            let mut found = None;
            for (path, node) in tree_descendants(a, root)? {
                if f.test(ev, node, path.len() as f64)? && found.is_none() {
                    found = Some((path, node));
                }
            }
            Ok(match found {
                None => Value::None,
                Some((_, node)) if a.name == "tree-find" => node.clone(),
                Some((path, _)) => datapath(&path),
            })
        }
        "tree-flatten" => {
            a.arity(1, 1)?;
            let nodes = tree_descendants(a, a.value(0)?)?.into_iter().map(|(_, node)| node.clone()).collect();
            limits::list(nodes)
        }
        "tree-entries" => {
            a.arity(1, 1)?;
            let entries = tree_descendants(a, a.value(0)?)?
                .into_iter()
                .map(|(path, node)| {
                    Value::record(Record::from_iter([
                        (Rc::from("node"), node.clone()),
                        (Rc::from("depth"), Value::Number(path.len() as f64)),
                        (Rc::from("path"), datapath(&path)),
                    ]))
                })
                .collect();
            limits::list(entries)
        }
        "tree-map" => {
            a.arity(2, 2)?;
            let root = tree_root(a, a.value(0)?)?;
            checked(map_children(ev, root, a.lambda(1)?, 1)?)
        }
        "tree-filter" => {
            a.arity(2, 2)?;
            let root = tree_root(a, a.value(0)?)?;
            filter_children(ev, root, a.lambda(1)?, 1)
        }
        "tree-insert" => insert(ev, a),
        _ => Err(EvalError::new("D2602", format!("There is no function `{}`.", a.name))),
    }
}

fn checked(value: Value) -> EvalResult<Value> {
    limits::check_nesting(&value)?;
    Ok(value)
}

/// A tree root: a record whose `children` is a list or `none`.
fn tree_root<'v>(a: &Args<'_, '_>, root: &'v Value) -> EvalResult<&'v Value> {
    match select::children(root) {
        Some(_) => Ok(root),
        None => Err(kind_error(a.name, "a tree: a record with `children`", root)),
    }
}

fn tree_descendants<'v>(a: &Args<'_, '_>, root: &'v Value) -> EvalResult<Vec<(Vec<usize>, &'v Value)>> {
    Ok(select::descendants(tree_root(a, root)?))
}

/// `["children", i, "children", j, …]` for a path of child indices.
fn datapath(path: &[usize]) -> Value {
    let mut steps = Vec::with_capacity(path.len() * 2);
    for &i in path {
        steps.push(Value::text(CHILDREN));
        steps.push(Value::Number(i as f64));
    }
    Value::list(steps)
}

/// The node with its children replaced; `children: none` stays `none`.
fn with_children(node: &Value, children: Vec<Value>) -> Value {
    match node {
        Value::Record(record) if !matches!(record.get(CHILDREN), None | Some(Value::None)) => {
            with_key(record, CHILDREN, Value::list(children))
        }
        _ => node.clone(),
    }
}

fn map_children(ev: &mut Eval<'_>, node: &Value, f: Lambda<'_>, depth: usize) -> EvalResult<Value> {
    let Some(children) = select::children(node) else { return Ok(node.clone()) };
    if depth > VALUE_NESTING {
        return Err(limits::too_deep());
    }
    let mut out = Vec::with_capacity(children.len());
    for child in children {
        // The walk goes on into the mapped child's children (05 §15.8).
        let mapped = f.run(ev, child, depth as f64)?;
        out.push(map_children(ev, &mapped, f, depth + 1)?);
    }
    Ok(with_children(node, out))
}

fn filter_children(ev: &mut Eval<'_>, node: &Value, f: Lambda<'_>, depth: usize) -> EvalResult<Value> {
    let Some(children) = select::children(node) else { return Ok(node.clone()) };
    if depth > VALUE_NESTING {
        return Err(limits::too_deep());
    }
    let mut out = Vec::with_capacity(children.len());
    for child in children {
        if f.test(ev, child, depth as f64)? {
            out.push(filter_children(ev, child, f, depth + 1)?);
        }
    }
    Ok(with_children(node, out))
}

/// `tree-insert(root, node, parent, at)`.
fn insert(ev: &mut Eval<'_>, a: &Args<'_, '_>) -> EvalResult<Value> {
    a.arity(2, 4)?;
    let root = tree_root(a, a.value(0)?)?;
    let node = a.value(1)?;
    let target: Vec<usize> = if a.is_lambda(2) {
        let f = a.lambda(2)?;
        let mut found = None;
        for (path, candidate) in select::descendants(root) {
            if f.test(ev, candidate, path.len() as f64)? && found.is_none() {
                found = Some(path);
            }
        }
        found.ok_or_else(|| EvalError::new("R7002", "No node matches the `parent` of `tree-insert`."))?
    } else {
        a.optional(2)?.map_or(Ok(()), |other| Err(kind_error(a.name, "a lambda or `none`", other)))?;
        Vec::new()
    };
    let at = match a.optional(3)? {
        None => None,
        Some(Value::Number(at)) => Some(*at),
        Some(other) => return Err(kind_error(a.name, "a number", other)),
    };
    let result = insert_at(root, &target, node, at)?;
    checked(result)
}

fn insert_at(current: &Value, path: &[usize], node: &Value, at: Option<f64>) -> EvalResult<Value> {
    let Value::Record(record) = current else {
        return Err(EvalError::new("R7002", "The parent of `tree-insert` is not a tree node."));
    };
    let children = select::children(current).unwrap_or_default();
    let mut items = children.to_vec();
    match path.split_first() {
        Some((&i, rest)) => {
            let child = children.get(i).ok_or_else(missing_path)?;
            let new = insert_at(child, rest, node, at)?;
            if let Some(slot) = items.get_mut(i) {
                *slot = new;
            }
        }
        None => {
            let index = match at {
                None => items.len(),
                Some(at) if at.fract() == 0.0 && at >= 0.0 && at <= items.len() as f64 => at as usize,
                Some(_) => return Err(EvalError::new("R7002", "The `at` of `tree-insert` is out of range.")),
            };
            limits::check_entries(items.len() + 1)?;
            items.insert(index, node.clone());
        }
    }
    Ok(with_key(record, CHILDREN, Value::list(items)))
}
