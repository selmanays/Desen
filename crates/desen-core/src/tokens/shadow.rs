//! Native references to Shadow array elements preserve their source and JSON pointer.

use super::{
    Reference,
    format::{Document, Raw, TokenType},
    map::{self, Kind},
};
use crate::{
    base::json::Json,
    binding::Pointer,
    check::ConstantBudget,
    syntax::{document::Package, node::Node},
    value::{Record, Value},
};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

pub(super) struct Index {
    elements: BTreeMap<String, (Vec<String>, usize)>,
    paths: BTreeMap<Vec<String>, usize>,
    terminals: BTreeMap<String, String>,
}

fn path_text(path: &[String]) -> String {
    format!("/{}", path.iter().map(|p| p.replace('~', "~0").replace('/', "~1")).collect::<Vec<_>>().join("/"))
}

impl Index {
    pub fn new(doc: &Document<'_>) -> Self {
        let mut elements = BTreeMap::new();
        let mut terminal = vec![None; doc.tokens.len()];
        let paths = doc.tokens.iter().enumerate().map(|(id, t)| (t.path.clone(), id)).collect();
        for (id, token) in doc.tokens.iter().enumerate() {
            if token.alias.is_none() {
                terminal[id] = Some(match &token.value {
                    Some(super::format::Value::Alias(Reference::Alias { path, .. })) => path.join("."),
                    _ => token.path.join("."),
                });
            }
            if token.ty == Some(TokenType::Shadow)
                && let Some(Raw::Value(node)) = &token.raw
                && let crate::binding::tree::JsonKind::Array(items) = &node.kind
            {
                for index in 0..items.len() {
                    elements.insert(
                        format!("{}/$value/{index}", path_text(&token.path)),
                        (token.path.clone(), index),
                    );
                }
            }
        }
        for start in 0..doc.tokens.len() {
            if terminal[start].is_some() {
                continue;
            }
            let mut at = start;
            let mut path = Vec::new();
            while terminal[at].is_none() && path.len() < doc.tokens.len() {
                path.push(at);
                let Some(next) = doc.tokens[at].alias else { break };
                at = next.0;
            }
            if let Some(end) = terminal[at].clone() {
                for id in path {
                    terminal[id] = Some(end.clone());
                }
            }
        }
        let terminals = doc
            .tokens
            .iter()
            .enumerate()
            .filter_map(|(id, t)| Some((t.path.join("."), terminal[id].clone()?)))
            .collect();
        Self { elements, paths, terminals }
    }

    pub fn element(&self, pointer: &Pointer) -> Option<&(Vec<String>, usize)> {
        self.elements.get(&pointer.text())
    }
    pub fn token(&self, path: &[String]) -> Option<usize> {
        self.paths.get(path).copied()
    }
    pub fn canonical(&self, value: &Value) -> Option<String> {
        fn normalize(index: &Index, value: &Value) -> Value {
            match value {
                Value::Expr(node) => match &**node {
                    Node::Variable { collection, entry } => {
                        let name = format!("{collection}.{entry}");
                        let target = index.terminals.get(&name).unwrap_or(&name);
                        let Some((c, e)) = target.split_once('.') else { return value.clone() };
                        variable(c, e)
                    }
                    Node::List { items } => Value::list(items.iter().map(|v| normalize(index, v)).collect()),
                    Node::Record { entries } => {
                        Value::record(entries.iter().map(|(k, v)| (k.clone(), normalize(index, v))).collect())
                    }
                    Node::VariablePart { variable, path } => Value::expr(Node::VariablePart {
                        variable: normalize(index, variable),
                        path: path.clone(),
                    }),
                    _ => value.clone(),
                },
                Value::List(items) => Value::list(items.iter().map(|v| normalize(index, v)).collect()),
                Value::Record(fields) => {
                    Value::record(fields.iter().map(|(k, v)| (k.clone(), normalize(index, v))).collect())
                }
                _ => value.clone(),
            }
        }
        crate::syntax::format_value("value", &normalize(self, value), true)
    }
}

pub(super) fn key(doc: &Document<'_>) -> usize {
    doc.root as *const _ as usize
}
fn variable(collection: &str, entry: &str) -> Value {
    Value::expr(Node::Variable { collection: Rc::from(collection), entry: Rc::from(entry) })
}
fn part(collection: &str, entry: &str, index: usize) -> Value {
    Value::expr(Node::VariablePart {
        variable: variable(collection, entry),
        path: Value::list(vec![Value::Number(index as f64)]),
    })
}
pub(super) fn access(value: &Value) -> Option<(&str, &str, usize)> {
    let Node::VariablePart { variable, path } = value.as_node()? else { return None };
    let Node::Variable { collection, entry } = variable.as_node()? else { return None };
    let Value::List(path) = path else { return None };
    let [Value::Number(index)] = path.as_ref() else { return None };
    (index.is_finite()
        && *index >= 0.0
        && *index < crate::eval::limits::COLLECTION_ENTRIES as f64
        && index.fract() == 0.0)
        .then_some((collection, entry, *index as usize))
}
pub(super) fn pointer(value: &Value) -> Option<Json> {
    let (collection, entry, index) = access(value)?;
    let path = std::iter::once(collection.to_string())
        .chain(entry.split('.').map(str::to_string))
        .collect::<Vec<_>>();
    Some(Json::Object(vec![("$ref".into(), Json::String(format!("#{}/$value/{index}", path_text(&path))))]))
}
pub(super) fn has_reference(value: &Value) -> bool {
    match value {
        Value::List(items) => items.iter().any(has_reference),
        Value::Record(fields) => fields.iter().any(|(_, v)| has_reference(v)),
        Value::Expr(node) => {
            if matches!(&**node, Node::Variable { .. }) {
                return true;
            }
            let mut found = false;
            crate::syntax::normal::for_each_child(node, &mut |v| found |= has_reference(v));
            found
        }
        _ => false,
    }
}

fn rewrite(
    value: &Value,
    f: &mut impl FnMut(&str, &str, usize) -> Result<Value, String>,
) -> Result<Value, String> {
    if let Some((c, e, i)) = access(value) {
        return f(c, e, i);
    }
    match value {
        Value::Expr(node) => match &**node {
            Node::List { items } => items
                .iter()
                .map(|v| rewrite(v, f))
                .collect::<Result<Vec<_>, _>>()
                .map(|items| Value::expr(Node::List { items })),
            Node::Record { entries } => entries
                .iter()
                .map(|(k, v)| Ok((k.clone(), rewrite(v, f)?)))
                .collect::<Result<Vec<_>, String>>()
                .map(|entries| Value::expr(Node::Record { entries })),
            _ => Ok(value.clone()),
        },
        Value::List(items) => {
            items.iter().map(|v| rewrite(v, f)).collect::<Result<Vec<_>, _>>().map(Value::list)
        }
        Value::Record(fields) => fields
            .iter()
            .map(|(k, v)| Ok((k.clone(), rewrite(v, f)?)))
            .collect::<Result<Record, String>>()
            .map(Value::record),
        _ => Ok(value.clone()),
    }
}

#[derive(Clone)]
struct Walk {
    collection: String,
    entry: String,
    modes: BTreeMap<String, String>,
    active: BTreeSet<(String, String)>,
}

/// A JSON pointer must reach a written array in every reachable context.
/// Unfixed modes may not silently choose the first of several alias targets.
pub(super) fn export_value_controlled(
    package: &Package,
    only: Option<&[String]>,
    value: &Value,
    mode: Option<(&str, &str)>,
    before: &mut dyn FnMut(super::export::ExportWork<'_>) -> Result<(), String>,
) -> Result<Value, String> {
    use super::export::ExportWork;
    let budget = ConstantBudget::default();
    let mut entries = BTreeMap::new();
    rewrite(value, &mut |c, e, index| {
        let modes = mode.into_iter().map(|(a, m)| (a.to_string(), m.to_string())).collect();
        let mut pending =
            vec![Walk { collection: c.into(), entry: e.into(), modes, active: BTreeSet::new() }];
        let mut visited = BTreeSet::new();
        let mut terminal = None;
        while let Some(mut walk) = pending.pop() {
            loop {
                let mode_cost = walk.modes.iter().map(|(a, m)| a.len() + m.len() + 1).sum::<usize>();
                budget
                    .step((walk.collection.len() + walk.entry.len() + mode_cost + 1) as u64)
                    .map_err(|e| e.message)?;
                before(ExportWork::Step((walk.collection.len() + walk.entry.len() + mode_cost + 1) as u64))?;
                let key = (walk.collection.clone(), walk.entry.clone());
                if walk.active.contains(&key) {
                    return Err("A shadow element reference cycles.".into());
                }
                if !visited.insert((
                    key.clone(),
                    walk.modes.iter().map(|(a, m)| (a.clone(), m.clone())).collect::<Vec<_>>(),
                )) {
                    break;
                }
                if only.is_some_and(|names| !names.contains(&walk.collection)) {
                    return Err("A shadow element pointer needs its target collection in this export.".into());
                }
                let group = package
                    .variables
                    .get(&walk.collection)
                    .ok_or("A shadow element collection is missing.")?;
                before(ExportWork::Value(&group.ty))?;
                let ty = crate::types::lower::lower(&group.ty, crate::types::lower::NameContext::Package)
                    .map_err(|_| "A shadow element collection has no type.")?
                    .to_string();
                if !map::export_type(group, &ty).is_ok_and(|(_, k)| k == Kind::Shadows) {
                    return Err("A shadow element target must be list<desen::Shadow>.".into());
                }
                if let std::collections::btree_map::Entry::Vacant(slot) =
                    entries.entry(walk.collection.clone())
                {
                    let cost = group.entries.iter().map(|entry| entry.name.len() + 1).sum::<usize>();
                    budget.step(cost as u64).map_err(|e| e.message)?;
                    before(ExportWork::Step(cost as u64))?;
                    slot.insert(
                        group
                            .entries
                            .iter()
                            .enumerate()
                            .map(|(i, e)| (e.name.clone(), i))
                            .collect::<BTreeMap<_, _>>(),
                    );
                }
                let token = entries
                    .get(&walk.collection)
                    .and_then(|index| index.get(&walk.entry))
                    .and_then(|i| group.entries.get(*i))
                    .ok_or("A shadow element entry is missing.")?;
                let item = match &token.modes {
                    None => &token.value,
                    Some(lines) => {
                        let axis = group.axis.as_ref().ok_or("Shadow modes have no axis.")?;
                        if let Some(mode) = walk.modes.get(&axis.name) {
                            &lines.iter().find(|l| &l.mode == mode).ok_or("A shadow mode is missing.")?.value
                        } else {
                            for line in lines {
                                let copy_cost =
                                    walk.active.iter().map(|(c, e)| c.len() + e.len() + 1).sum::<usize>()
                                        + mode_cost
                                        + axis.name.len()
                                        + line.mode.len()
                                        + 1;
                                budget.step(copy_cost as u64).map_err(|e| e.message)?;
                                before(ExportWork::Step(copy_cost as u64))?;
                                let mut branch = walk.clone();
                                branch.modes.insert(axis.name.clone(), line.mode.clone());
                                pending.push(branch);
                            }
                            break;
                        }
                    }
                };
                before(ExportWork::Value(item))?;
                walk.active.insert(key.clone());
                if let Some(Node::Variable { collection, entry }) = item.as_node() {
                    walk.collection = collection.to_string();
                    walk.entry = entry.to_string();
                    continue;
                }
                let items = match item {
                    Value::List(items) => items.as_ref(),
                    Value::Expr(node) => match &**node {
                        Node::List { items } => items.as_slice(),
                        _ => return Err("A shadow element pointer must reach a written array.".into()),
                    },
                    _ => return Err("A shadow element pointer must reach a written array.".into()),
                };
                if index >= items.len() {
                    return Err("A shadow element index is outside its array in some mode.".into());
                }
                if terminal.as_ref().is_some_and(|old| old != &key) {
                    return Err("The active modes need different written array paths; there is no stable JSON pointer.".into());
                }
                terminal = Some(key);
                break;
            }
        }
        let (c, e) = terminal.ok_or("A shadow element has no reachable array.")?;
        Ok(part(&c, &e, index))
    })
}

#[cfg(test)]
pub(super) fn export_value(
    package: &Package,
    only: Option<&[String]>,
    value: &Value,
    mode: Option<(&str, &str)>,
) -> Result<Value, String> {
    export_value_controlled(package, only, value, mode, &mut |_| Ok(()))
}
