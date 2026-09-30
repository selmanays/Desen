//! `logic.functions.data` (spec 05 §15.8): datapath access and the tree
//! functions.
//!
//! Records and maps share one runtime representation; the static type of
//! the value tells them apart. `put`, `merge` and `delete-at` walk that type,
//! the call's result type `T` the checker recorded, alongside the value: a
//! record's steps name its fields, a map's steps name keys and create the
//! last one, and the result is cast back to `T` (R7006 when it no longer
//! fits). A call no checker typed treats records as maps. A lambda runs
//! exactly once per visited node, in pre-order; its second parameter is the
//! depth, 1 for the root's children.

use std::rc::Rc;

use super::{Args, Lambda, kind_error};
use crate::eval::cast::{self, ALIAS_DEPTH};
use crate::eval::env::{EvalError, EvalResult};
use crate::eval::expr::Eval;
use crate::eval::limits::{self, VALUE_NESTING};
use crate::eval::node_map::{node_fields, node_from_fields};
use crate::eval::select::{self, CHILDREN, list_position, with_key};
use crate::types::{Field, Type, TypeEnv};
use crate::value::{Record, Value};

/// Successful record merging preserves the containing root's kind. A scalar
/// has no record datapath; this domain describes results, not argument types.
pub(crate) fn data_result_kinds(function: &str) -> &'static [crate::types::KindClass] {
    use crate::types::KindClass::{Expr, List, Object};
    match function {
        "merge" => &[Object, List, Expr],
        _ => &[],
    }
}

fn missing_path() -> EvalError {
    EvalError::new("R7002", "The datapath names nothing to write to.")
}

/// What the static type says about a position of the walk.
#[derive(Clone, Copy)]
enum Shape<'t> {
    /// A record: its steps name these fields.
    Record(&'t [Field]),
    /// A map with this value type.
    Map(&'t Type),
    /// A list with this element type.
    List(&'t Type),
    /// Nothing: `any`, or a value no checker typed.
    Unknown,
}

/// The shape `ty` gives `value`: named types are expanded, an optional is
/// its present value's type and a union its member of the value's kind
/// class (05 §3.2 item 2).
fn shape<'t>(value: &Value, ty: &'t Type, types: &'t dyn TypeEnv, depth: usize) -> Shape<'t> {
    if depth > ALIAS_DEPTH {
        return Shape::Unknown;
    }
    match (ty, value) {
        (Type::Named(name), _) => match types.named(name) {
            Some(named) => shape(value, &named.definition, types, depth + 1),
            None => Shape::Unknown,
        },
        (Type::Optional(inner), _) => shape(value, inner, types, depth + 1),
        (Type::Union(members), _) => members
            .iter()
            .map(|member| shape(value, member, types, depth + 1))
            .find(|found| !matches!(found, Shape::Unknown))
            .unwrap_or(Shape::Unknown),
        (Type::Record(fields), Value::Record(_)) => Shape::Record(fields),
        (Type::Map(element), Value::Record(_)) => Shape::Map(element),
        (Type::List(element), Value::List(_)) => Shape::List(element),
        _ => Shape::Unknown,
    }
}

/// The result of `put`, `merge` or `delete-at` cast back to `T` (05 §15.8).
fn cast_back(value: Value, t: Option<&Type>, types: &dyn TypeEnv) -> EvalResult<Value> {
    limits::check_nesting(&value)?;
    match t {
        Some(t) => cast::convert(value, t, types),
        None => Ok(value),
    }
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
    node_from_fields(&op, fields).map(Value::expr).map_err(|message| EvalError::new("R7006", message))
}

/// What a walk does where its path ends: given the value there (`None`
/// where the last step names a key to create) and its shape, the new
/// value, or `None` to delete it.
type Visit<'f> = dyn FnMut(Option<&Value>, Shape<'_>) -> EvalResult<Option<Value>> + 'f;

/// The walk of `put`, `merge` and `delete-at`.
struct Walk<'w> {
    types: &'w dyn TypeEnv,
    /// The last step may create a map key, or append at `count` to a list.
    append: bool,
}

impl Walk<'_> {
    /// Replaces the value at `path` below `value` with what `f` gives.
    /// `ty` is the value's static type, when the checker typed the call.
    fn edit(
        &self,
        value: &Value,
        ty: Option<&Type>,
        path: &[Value],
        f: &mut Visit<'_>,
    ) -> EvalResult<Option<Value>> {
        let shape = ty.map_or(Shape::Unknown, |ty| shape(value, ty, self.types, 0));
        let Some((step, rest)) = path.split_first() else {
            return f(Some(value), shape);
        };
        // Every resolved step goes one level down, so a path longer than the
        // nesting limit cannot resolve; this also bounds the recursion.
        if path.len() > VALUE_NESTING + 1 {
            return Err(limits::too_deep());
        }
        match (value, step) {
            (Value::Record(record), Value::Text(key)) => {
                let (child_ty, field) = match shape {
                    Shape::Record(fields) => match fields.iter().find(|field| field.name == *key) {
                        Some(field) => (Some(&field.ty), Some(field)),
                        // A record's steps name its fields (05 §15.8).
                        None => return Err(missing_path()),
                    },
                    Shape::Map(element) => (Some(element), None),
                    Shape::List(_) | Shape::Unknown => (None, None),
                };
                let new = match record.get(key) {
                    Some(child) => self.edit(child, child_ty, rest, f)?,
                    None if rest.is_empty() => f(None, Shape::Unknown)?,
                    None => return Err(missing_path()),
                };
                let mut out = (**record).clone();
                match (new, field) {
                    (Some(new), _) => out.insert(key.clone(), new),
                    // A record keeps its fields: a deleted optional one is
                    // `none` (05 §15.8).
                    (None, Some(field)) if cast::fits(&Value::None, &field.ty, self.types) => {
                        out.insert(key.clone(), Value::None)
                    }
                    (None, Some(field)) => {
                        return Err(EvalError::new(
                            "R7006",
                            format!("The required field `{}` cannot be deleted.", field.name),
                        ));
                    }
                    (None, None) => {
                        out = out
                            .iter()
                            .filter(|(k, _)| *k != key)
                            .map(|(k, v)| (k.clone(), v.clone()))
                            .collect()
                    }
                }
                Ok(Some(Value::record(out)))
            }
            (Value::List(items), index) => {
                let element = match shape {
                    Shape::List(element) => Some(element),
                    _ => None,
                };
                let mut out = items.to_vec();
                match list_position(items.len(), index) {
                    Some(i) => {
                        let current = items.get(i).ok_or_else(missing_path)?;
                        match self.edit(current, element, rest, f)? {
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
                    None if self.append && rest.is_empty() && *index == Value::Number(items.len() as f64) => {
                        limits::check_entries(items.len() + 1)?;
                        match f(None, Shape::Unknown)? {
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
                let new = self.edit(&current, None, rest, f)?.unwrap_or(Value::None);
                fields.insert(field.clone(), new);
                rebuilt_expr(&fields).map(Some)
            }
            _ => Err(missing_path()),
        }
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
            let (v, path, x) = (a.value(0)?, path_arg(a, 1)?, a.value(2)?);
            let (t, types) = (a.result_type(ev), ev.env.types());
            let walk = Walk { types, append: true };
            let result = walk.edit(v, t, path, &mut |_, _| Ok(Some(x.clone())))?;
            cast_back(result.unwrap_or(Value::None), t, types)
        }
        "merge" => {
            a.arity(3, 3)?;
            let (v, path, fields) = (a.value(0)?, path_arg(a, 1)?, a.map(2)?);
            let (t, types) = (a.result_type(ev), ev.env.types());
            let walk = Walk { types, append: false };
            let result = walk.edit(v, t, path, &mut |current, shape| match current {
                Some(Value::Record(record)) => {
                    if let Shape::Record(declared) = shape
                        && let Some((key, _)) =
                            fields.iter().find(|(key, _)| !declared.iter().any(|field| field.name == **key))
                    {
                        return Err(EvalError::new(
                            "R7006",
                            format!("The record has no field `{key}` to merge."),
                        ));
                    }
                    let mut out = (**record).clone();
                    for (key, value) in fields.iter() {
                        out.insert(key.clone(), value.clone());
                    }
                    Ok(Some(Value::record(out)))
                }
                Some(other) => Err(kind_error("merge", "a record or a map at the path", other)),
                None => Err(missing_path()),
            })?;
            cast_back(result.unwrap_or(Value::None), t, types)
        }
        "delete-at" => {
            a.arity(2, 2)?;
            let (value, path) = (a.value(0)?, path_arg(a, 1)?);
            if path.is_empty() {
                return Ok(value.clone());
            }
            let (t, types) = (a.result_type(ev), ev.env.types());
            let walk = Walk { types, append: false };
            // A missing target leaves the value unchanged.
            match walk.edit(value, t, path, &mut |_, _| Ok(None)) {
                Ok(result) => cast_back(result.unwrap_or(Value::None), t, types),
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
