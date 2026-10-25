//! Native token sub-value references share the normal evaluator and mode selection.

use std::collections::{BTreeMap, BTreeSet};

use super::{At, Checker, Cx, constant, model::Model};
use crate::eval::{EvalError, EvalResult, Statics};
use crate::syntax::node::Node;
use crate::types::Type;
use crate::value::Value;

pub(super) struct TokenFailure {
    pub message: String,
    pub invalid_source: bool,
}
impl TokenFailure {
    fn unknown(message: impl Into<String>) -> Self {
        Self { message: message.into(), invalid_source: false }
    }
}
impl Checker<'_> {
    pub(super) fn variable_part(&mut self, at: &Value, variable: &Value, path: &Value, cx: &Cx) -> Type {
        if !matches!(variable.as_node(), Some(Node::Variable { .. }))
            || !crate::syntax::node::variable_path(path)
        {
            self.report("D2506", "A token part needs a variable and a literal data path.", At::Value(at));
            return Type::Any;
        }
        let ty = self.expr(variable, None, cx);
        if ty == Type::Any {
            return ty;
        }
        let Value::List(steps) = path else { return Type::Any };
        let Some(found) = self.part_type(&ty, steps, 0) else {
            self.report("D2506", "The token path does not name a part of its declared type.", At::Value(at));
            return Type::Any;
        };
        if let Err(problem) = self.token_values(at) {
            if problem.invalid_source {
                return found;
            }
            let message = problem.message;
            self.report(
                "D2506",
                format!("The token part is not available in every reachable mode: {message}"),
                At::Value(at),
            );
            return Type::Any;
        }
        found
    }

    fn part_type(&self, ty: &Type, steps: &[Value], depth: u32) -> Option<Type> {
        if depth > super::MAX_DEPTH {
            return None;
        }
        if steps.is_empty() {
            return Some(ty.clone());
        }
        let ty = self.expand(ty);
        let element = match (&ty, &steps[0]) {
            (Type::Optional(inner), _) => return self.part_type(inner, steps, depth + 1),
            (Type::Union(members), _) => {
                return Type::union_in(
                    members
                        .iter()
                        .map(|t| self.part_type(t, steps, depth + 1))
                        .collect::<Option<Vec<_>>>()?,
                    self.types,
                )
                .ok();
            }
            (Type::List(inner), Value::Number(_)) | (Type::Map(inner), Value::Text(_)) => &**inner,
            (Type::Record(fields), Value::Text(name)) => &fields.iter().find(|f| f.name == *name)?.ty,
            _ => return None,
        };
        self.part_type(element, &steps[1..], depth + 1)
    }

    /// All reachable values. An unresolved value is distinct from an empty set.
    pub(super) fn token_values(&self, value: &Value) -> Result<Vec<Value>, TokenFailure> {
        let model = self
            .model
            .ok_or_else(|| TokenFailure { message: "No package context.".into(), invalid_source: true })?;
        let budget = constant::Budget::default();
        let mut pending = vec![self.token_modes.clone()];
        let mut out = Vec::new();
        while let Some(modes) = pending.pop() {
            let mut resolver = Tokens {
                model,
                budget: &budget,
                calls: 0,
                types: self.types,
                statics: &self.statics,
                modes,
                missing: None,
                active: Vec::new(),
                active_set: BTreeSet::new(),
                index: BTreeMap::new(),
                memo: BTreeMap::new(),
                failure: None,
                invalid_source: false,
            };
            let result = resolver.evaluate(value);
            budget.step(0).map_err(|e| TokenFailure::unknown(e.message))?;
            if let Some((axis, modes)) = resolver.missing {
                for mode in modes {
                    let copy_cost = resolver.modes.iter().map(|(a, m)| a.len() + m.len() + 1).sum::<usize>()
                        + axis.len()
                        + mode.len()
                        + 1;
                    budget.step(copy_cost as u64).map_err(|e| TokenFailure::unknown(e.message))?;
                    let mut next = resolver.modes.clone();
                    next.insert(axis.clone(), mode);
                    pending.push(next);
                }
                continue;
            }
            match result {
                constant::Outcome::Value(value) => out.push(value),
                constant::Outcome::Fails(message) => {
                    return Err(TokenFailure { message, invalid_source: resolver.invalid_source });
                }
                constant::Outcome::Unknown => {
                    return Err(TokenFailure {
                        message: resolver
                            .failure
                            .unwrap_or_else(|| "The constant value cannot be resolved.".into()),
                        invalid_source: resolver.invalid_source,
                    });
                }
            }
        }
        if out.is_empty() {
            return Err(TokenFailure::unknown("No reachable token value."));
        }
        Ok(out)
    }
}

struct Tokens<'c, 'a> {
    model: &'c Model<'a>,
    budget: &'c constant::Budget,
    calls: u32,
    types: &'c super::env::PackageTypes,
    statics: &'c Statics,
    modes: BTreeMap<String, String>,
    missing: Option<(String, Vec<String>)>,
    active: Vec<(String, String)>,
    active_set: BTreeSet<(String, String)>,
    index: BTreeMap<String, BTreeMap<String, usize>>,
    memo: BTreeMap<(String, String), Value>,
    failure: Option<String>,
    invalid_source: bool,
}

impl Tokens<'_, '_> {
    fn evaluate(&mut self, value: &Value) -> constant::Outcome {
        let (types, statics, budget) = (self.types, self.statics, self.budget);
        constant::evaluate_tokens(
            value,
            types,
            statics,
            &mut |c, e| {
                let result = self.read(c, e);
                if let Err(error) = &result {
                    self.invalid_source |= matches!(error.code, "D1104" | "D2201" | "D2204");
                }
                result
            },
            budget,
        )
    }

    fn read(&mut self, collection: &str, entry: &str) -> EvalResult<Value> {
        if self.calls >= super::MAX_DEPTH {
            return Err(EvalError::new("D2605", "The token value nests too deeply."));
        }
        let start = self.active.len();
        self.calls += 1;
        let result = self.read_chain(collection, entry, start);
        self.calls -= 1;
        for key in self.active.drain(start..) {
            self.active_set.remove(&key);
        }
        result
    }

    fn read_chain(&mut self, collection: &str, entry: &str, start: usize) -> EvalResult<Value> {
        let mut key = (collection.to_string(), entry.to_string());
        let value = loop {
            self.budget.step(1)?;
            if let Some(value) = self.memo.get(&key) {
                break value.clone();
            }
            if self.active_set.contains(&key) {
                return Err(EvalError::new("D2201", "The token reference is cyclic."));
            }
            let collection = self
                .model
                .collection(&key.0)
                .ok_or_else(|| EvalError::new("D1104", "Unknown token collection."))?;
            if !self.index.contains_key(&key.0) {
                let cost = collection.entries.iter().map(|entry| entry.name.len() + 1).sum::<usize>();
                self.budget.step(cost as u64)?;
                self.index.insert(
                    key.0.clone(),
                    collection.entries.iter().enumerate().map(|(i, e)| (e.name.clone(), i)).collect(),
                );
            }
            let entry = self
                .index
                .get(&key.0)
                .and_then(|entries| entries.get(&key.1))
                .and_then(|i| collection.entries.get(*i))
                .ok_or_else(|| EvalError::new("D1104", "Unknown token entry."))?;
            let value = match &entry.modes {
                None => &entry.value,
                Some(values) => {
                    let axis = collection
                        .axis
                        .as_ref()
                        .ok_or_else(|| EvalError::new("D2204", "Token modes have no axis."))?;
                    let Some(mode) = self.modes.get(&axis.name) else {
                        self.missing = Some((axis.name.clone(), axis.modes.clone()));
                        return Err(EvalError::new("D2605", "A token mode has not been chosen."));
                    };
                    &values
                        .iter()
                        .find(|v| &v.mode == mode)
                        .ok_or_else(|| EvalError::new("D2204", "Missing token mode."))?
                        .value
                }
            };
            self.active_set.insert(key.clone());
            self.active.push(key.clone());
            if let Some(Node::Variable { collection, entry }) = value.as_node() {
                key = (collection.to_string(), entry.to_string());
                continue;
            }
            match self.evaluate(value) {
                constant::Outcome::Value(value) => break value,
                constant::Outcome::Fails(message) => {
                    self.failure = Some(message.clone());
                    self.invalid_source = true;
                    return Err(EvalError::new("R7002", message));
                }
                constant::Outcome::Unknown => {
                    return Err(EvalError::new("D2605", "The token value is unknown."));
                }
            }
        };
        for alias in &self.active[start..] {
            self.memo.insert(alias.clone(), value.clone());
        }
        Ok(value)
    }
}
