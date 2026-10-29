//! Index and selector steps, shared by reads (spec 05 §9) and lvalue
//! writes (06 §2.4) so both resolve a step the same way.
//!
//! Reads never fail: a step that does not apply gives `none`. Writes need
//! every step to resolve and fail with R7002 otherwise; only the last step
//! may name a map key that does not exist yet, which the write creates.
//!
//! A tree is a record with a `children` field holding a list of records of
//! the same shape; `children: none` counts as no children. Descendants never
//! include the root, and they are visited in pre-order (05 §9, §15.8).

use std::rc::Rc;

use super::env::{Env, EvalError, EvalResult, Locals};
use super::evaluate;
use super::limits::{VALUE_NESTING, too_deep};
use super::ops::equal_counting;
use crate::syntax::node::Node;
use crate::value::{Record, Value};

/// The field that links a tree node to its children.
pub const CHILDREN: &str = "children";

/// A resolved lvalue (01 §6.9): the `$name` it starts with and its steps,
/// with every index and selector value already evaluated.
#[derive(Debug, Clone, PartialEq)]
pub struct Lvalue {
    pub name: Rc<str>,
    pub steps: Vec<Step>,
}

/// Resolves a write target: a `var` followed by `member`, `index` and
/// `select` nodes. The index and selector expressions are evaluated from
/// the base outwards, left to right (06 §2.2 item 2), before the runtime
/// applies the write with [`update`]. Anything else is D0112.
pub fn lvalue(target: &Value, locals: &mut Locals, env: &mut dyn Env) -> EvalResult<Lvalue> {
    let not_lvalue =
        || EvalError::new("D0112", "The write target is not a `$name` followed by `.f`, `[i]` or selectors.");
    let mut chain: Vec<&Node> = Vec::new();
    let mut current = target.as_node().ok_or_else(not_lvalue)?;
    let name = loop {
        match current {
            Node::Var { name } => break name.clone(),
            Node::Member { target, .. } | Node::Index { target, .. } | Node::Select { target, .. } => {
                chain.push(current);
                current = target.as_node().ok_or_else(not_lvalue)?;
            }
            _ => return Err(not_lvalue()),
        }
    };
    let mut steps = Vec::with_capacity(chain.len());
    for node in chain.into_iter().rev() {
        steps.push(match node {
            Node::Member { name, .. } => Step::Field(name.clone()),
            Node::Index { index, .. } => Step::Index(evaluate(index, locals, env)?),
            Node::Select { field, value, tree: false, .. } => {
                Step::Select { field: field.clone(), value: evaluate(value, locals, env)? }
            }
            Node::Select { field, value, .. } => {
                Step::Tree { field: field.clone(), value: evaluate(value, locals, env)? }
            }
            _ => return Err(not_lvalue()),
        });
    }
    Ok(Lvalue { name, steps })
}

/// One step of a read or an lvalue after its base.
#[derive(Debug, Clone, PartialEq)]
pub enum Step {
    /// `.f`: a record field or a map key.
    Field(Rc<str>),
    /// `[i]` on a list (a number) or `[k]` on a map (a text).
    Index(Value),
    /// `[f: v]`: the first list item whose field `f` deep-equals `v`.
    Select { field: Rc<str>, value: Value },
    /// `[tree f: v]`: the first descendant, in pre-order, whose field `f`
    /// deep-equals `v`.
    Tree { field: Rc<str>, value: Value },
}

/// The list position `index` names: an integer with `0 ≤ index < len`.
/// Negative, fractional, out-of-range and non-number indices name nothing.
pub fn list_position(len: usize, index: &Value) -> Option<usize> {
    match index {
        Value::Number(i) if i.fract() == 0.0 && *i >= 0.0 && *i < len as f64 => Some(*i as usize),
        _ => None,
    }
}

/// The value of `field` in a record item; a missing field reads as `none`.
fn field_of<'a>(item: &'a Value, field: &str) -> Option<&'a Value> {
    match item {
        Value::Record(record) => Some(record.get(field).unwrap_or(&Value::None)),
        _ => None,
    }
}

/// The position of the first item that is a record whose `field`
/// deep-equals `value` (`xs[f: v]`). Items that are not records never
/// match; a missing field reads as `none`, so `[f: none]` finds it.
pub fn field_position(list: &[Value], field: &str, value: &Value) -> Option<usize> {
    field_position_with(list, field, value, &mut |_| Ok(())).ok().flatten()
}

fn field_position_with(
    list: &[Value],
    field: &str,
    value: &Value,
    spend: &mut dyn FnMut(u64) -> EvalResult<()>,
) -> EvalResult<Option<usize>> {
    for (i, item) in list.iter().enumerate() {
        spend(1)?;
        if matches_field(item, field, value, spend)? {
            return Ok(Some(i));
        }
    }
    Ok(None)
}

fn matches_field(
    item: &Value,
    field: &str,
    value: &Value,
    spend: &mut dyn FnMut(u64) -> EvalResult<()>,
) -> EvalResult<bool> {
    let Some(found) = field_of(item, field) else { return Ok(false) };
    let mut cost = 0;
    let matches = equal_counting(found, value, &mut cost);
    spend(cost)?;
    Ok(matches)
}

/// The children of a tree node: `Some(&[])` for `children: none` or a
/// record without the field, `None` when `node` is not a record or its
/// `children` is not a list.
pub fn children(node: &Value) -> Option<&[Value]> {
    match node {
        Value::Record(record) => match record.get(CHILDREN) {
            None | Some(Value::None) => Some(&[]),
            Some(Value::List(items)) => Some(items),
            Some(_) => None,
        },
        _ => None,
    }
}

/// Every descendant of `root` in pre-order with its path of child indices
/// from the root (`[2, 0]` is the first child of the root's third child).
pub fn descendants(root: &Value) -> Vec<(Vec<usize>, &Value)> {
    let mut out = Vec::new();
    let mut stack: Vec<(Vec<usize>, &Value)> = Vec::new();
    push_children(&mut stack, &[], root);
    while let Some((path, node)) = stack.pop() {
        push_children(&mut stack, &path, node);
        out.push((path, node));
    }
    out
}

fn push_children<'a>(stack: &mut Vec<(Vec<usize>, &'a Value)>, path: &[usize], node: &'a Value) {
    let _ = push_children_with(stack, path, node, &mut |_| Ok(()));
}

fn push_children_with<'a>(
    stack: &mut Vec<(Vec<usize>, &'a Value)>,
    path: &[usize],
    node: &'a Value,
    spend: &mut dyn FnMut(u64) -> EvalResult<()>,
) -> EvalResult<()> {
    if let Some(items) = children(node) {
        for (i, child) in items.iter().enumerate().rev() {
            spend(path.len() as u64 + 1)?;
            let mut child_path = path.to_vec();
            child_path.push(i);
            stack.push((child_path, child));
        }
    }
    Ok(())
}

/// The path of child indices, from `root` through `children`, to the first
/// descendant in pre-order whose `field` deep-equals `value`
/// (`x[tree f: v]`). The root itself is never a match.
pub fn tree_path(root: &Value, field: &str, value: &Value) -> Option<Vec<usize>> {
    tree_path_with(root, field, value, &mut |_| Ok(())).ok().flatten()
}

fn tree_path_with(
    root: &Value,
    field: &str,
    value: &Value,
    spend: &mut dyn FnMut(u64) -> EvalResult<()>,
) -> EvalResult<Option<Vec<usize>>> {
    let mut stack: Vec<(Vec<usize>, &Value)> = Vec::new();
    push_children_with(&mut stack, &[], root, spend)?;
    while let Some((path, node)) = stack.pop() {
        spend(1)?;
        if matches_field(node, field, value, spend)? {
            return Ok(Some(path));
        }
        push_children_with(&mut stack, &path, node, spend)?;
    }
    Ok(None)
}

/// A physical field or list position, independent of the written selector.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum LocationStep {
    Field(Rc<str>),
    Index(usize),
}

/// Resolves the same target as `update`, including a final new map key.
/// Missing intermediate values have no current location. Selection shares
/// the native first-match traversal with reads and writes.
pub(crate) fn location(
    root: &Value,
    steps: &[Step],
    spend: &mut dyn FnMut(u64) -> EvalResult<()>,
) -> EvalResult<Option<Vec<LocationStep>>> {
    let mut at = root;
    let mut path = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        spend(1)?;
        at = match (at, step) {
            (Value::Record(record), Step::Field(key))
            | (Value::Record(record), Step::Index(Value::Text(key))) => {
                path.push(LocationStep::Field(key.clone()));
                match record.get(key) {
                    Some(child) => child,
                    None if index + 1 == steps.len() => return Ok(Some(path)),
                    None => return Ok(None),
                }
            }
            (Value::List(items), Step::Index(value)) => {
                let Some(i) = list_position(items.len(), value) else { return Ok(None) };
                path.push(LocationStep::Index(i));
                let Some(child) = items.get(i) else { return Ok(None) };
                child
            }
            (Value::List(items), Step::Select { field, value }) => {
                let Some(i) = field_position_with(items, field, value, spend)? else {
                    return Ok(None);
                };
                path.push(LocationStep::Index(i));
                let Some(child) = items.get(i) else { return Ok(None) };
                child
            }
            (Value::Record(_), Step::Tree { field, value }) => {
                let Some(indices) = tree_path_with(at, field, value, spend)? else {
                    return Ok(None);
                };
                for &i in &indices {
                    spend(2)?;
                    path.push(LocationStep::Field(Rc::from(CHILDREN)));
                    path.push(LocationStep::Index(i));
                }
                let Some(child) = node_at(at, &indices) else { return Ok(None) };
                child
            }
            _ => return Ok(None),
        };
    }
    Ok(Some(path))
}

/// The node at a path of child indices; the root for `[]`.
pub fn node_at<'a>(root: &'a Value, path: &[usize]) -> Option<&'a Value> {
    let mut node = root;
    for &i in path {
        node = children(node)?.get(i)?;
    }
    Some(node)
}

/// Reads one step (05 §9): `none` when the step does not apply.
pub fn read(target: &Value, step: &Step) -> Value {
    let found = match (target, step) {
        (Value::Record(record), Step::Field(name)) => record.get(name),
        (Value::List(items), Step::Index(index)) => {
            list_position(items.len(), index).and_then(|i| items.get(i))
        }
        (Value::Record(record), Step::Index(Value::Text(key))) => record.get(key),
        (Value::List(items), Step::Select { field, value }) => {
            field_position(items, field, value).and_then(|i| items.get(i))
        }
        (Value::Record(_), Step::Tree { field, value }) => {
            tree_path(target, field, value).and_then(|path| node_at(target, &path))
        }
        _ => None,
    };
    found.cloned().unwrap_or(Value::None)
}

fn missing(step: &Step) -> EvalError {
    let step = match step {
        Step::Field(name) => format!("`.{name}`"),
        Step::Index(_) => "`[…]`".to_string(),
        Step::Select { field, .. } => format!("`[{field}: …]`"),
        Step::Tree { field, .. } => format!("`[tree {field}: …]`"),
    };
    EvalError::new("R7002", format!("The step {step} names nothing to write to."))
}

/// Writes through `steps` below `root` and returns the new root (06 §2.4).
///
/// `f` receives the current value at the target, or `None` when the last
/// step names a map key that does not exist yet, and returns the value to
/// store there. A step that does not resolve is R7002; a result that would
/// nest deeper than the limit is R7008.
pub fn update(
    root: &Value,
    steps: &[Step],
    f: &mut dyn FnMut(Option<&Value>) -> EvalResult<Value>,
) -> EvalResult<Value> {
    update_at(root, steps, 0, f)
}

fn checked(depth: usize, value: Value) -> EvalResult<Value> {
    if depth + super::limits::nesting(&value) > VALUE_NESTING { Err(too_deep()) } else { Ok(value) }
}

fn update_at(
    value: &Value,
    steps: &[Step],
    depth: usize,
    f: &mut dyn FnMut(Option<&Value>) -> EvalResult<Value>,
) -> EvalResult<Value> {
    let Some((step, rest)) = steps.split_first() else {
        return checked(depth, f(Some(value))?);
    };
    match (value, step) {
        (Value::Record(record), Step::Field(key))
        | (Value::Record(record), Step::Index(Value::Text(key))) => {
            let new = match record.get(key) {
                Some(child) => update_at(child, rest, depth + 1, f)?,
                None if rest.is_empty() => checked(depth + 1, f(None)?)?,
                None => return Err(missing(step)),
            };
            Ok(with_key(record, key, new))
        }
        (Value::List(items), Step::Index(index)) => {
            let i = list_position(items.len(), index).ok_or_else(|| missing(step))?;
            replace_item(items, i, rest, depth, f)
        }
        (Value::List(items), Step::Select { field, value }) => {
            let i = field_position(items, field, value).ok_or_else(|| missing(step))?;
            replace_item(items, i, rest, depth, f)
        }
        (Value::Record(_), Step::Tree { field, value: key }) => {
            let path = tree_path(value, field, key).ok_or_else(|| missing(step))?;
            update_tree(value, &path, rest, depth, f)
        }
        _ => Err(missing(step)),
    }
}

fn replace_item(
    items: &[Value],
    i: usize,
    rest: &[Step],
    depth: usize,
    f: &mut dyn FnMut(Option<&Value>) -> EvalResult<Value>,
) -> EvalResult<Value> {
    let current =
        items.get(i).ok_or_else(|| EvalError::new("R7002", "An index names nothing to write to."))?;
    let new = update_at(current, rest, depth + 1, f)?;
    let mut out = items.to_vec();
    if let Some(slot) = out.get_mut(i) {
        *slot = new;
    }
    Ok(Value::list(out))
}

fn update_tree(
    node: &Value,
    path: &[usize],
    rest: &[Step],
    depth: usize,
    f: &mut dyn FnMut(Option<&Value>) -> EvalResult<Value>,
) -> EvalResult<Value> {
    let Some((&i, below)) = path.split_first() else {
        return update_at(node, rest, depth, f);
    };
    let (Value::Record(record), Some(items)) = (node, children(node)) else {
        return Err(EvalError::new("R7002", "A tree step names nothing to write to."));
    };
    let child =
        items.get(i).ok_or_else(|| EvalError::new("R7002", "A tree step names nothing to write to."))?;
    let new_child = update_tree(child, below, rest, depth + 2, f)?;
    let mut new_items = items.to_vec();
    if let Some(slot) = new_items.get_mut(i) {
        *slot = new_child;
    }
    Ok(with_key(record, CHILDREN, Value::list(new_items)))
}

/// A copy of `record` with `key` set; a new key goes last.
pub fn with_key(record: &Record, key: &str, value: Value) -> Value {
    let mut out = record.clone();
    out.insert(Rc::from(key), value);
    Value::record(out)
}
