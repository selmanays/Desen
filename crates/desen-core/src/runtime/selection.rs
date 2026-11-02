//! Reactive M3 selected membership and the native scope's real state owners.

use std::collections::BTreeMap;
use std::mem::size_of;
use std::rc::Rc;

use crate::base::bytes::Count;
use crate::base::hash::WordSet;
use crate::eval::EvalResult;
use crate::leaf;
use crate::value::{List, ThingRef, Value};

use super::scope::Cx;
use super::world::G;

struct Members {
    source: List,
    ids: WordSet<Rc<str>>,
}

#[derive(Default)]
struct Scope {
    anchor: Option<ThingRef>,
    members: Option<Members>,
}

/// Each scope keeps one index of its actual immutable list, never another list.
#[derive(Default)]
pub(crate) struct Scopes(BTreeMap<ThingRef, Scope>);

impl Scopes {
    pub(super) fn anchor(&self, scope: ThingRef) -> Option<ThingRef> {
        self.0.get(&scope).and_then(|scope| scope.anchor)
    }

    pub(super) fn set_anchor(&mut self, scope: ThingRef, anchor: Option<ThingRef>) {
        self.0.entry(scope).or_default().anchor = anchor;
    }

    fn contains(&mut self, scope: ThingRef, values: List, id: &str) -> bool {
        let entry = self.0.entry(scope).or_default();
        if entry.members.as_ref().is_none_or(|members| !List::ptr_eq(&members.source, &values)) {
            let ids = values
                .iter()
                .filter_map(|value| match value {
                    Value::Text(id) => Some(id.clone()),
                    _ => None,
                })
                .collect();
            entry.members = Some(Members { source: values, ids });
        }
        entry.members.as_ref().is_some_and(|members| members.ids.contains(id))
    }

    fn clear_members(&mut self, scope: ThingRef) {
        if let Some(scope) = self.0.get_mut(&scope) {
            scope.members = None;
        }
    }

    pub(super) fn remove(&mut self, scope: ThingRef) {
        self.0.remove(&scope);
    }

    /// Index and anchor allocations belong to this world, not to immutable Values.
    pub(super) fn owned_bytes(&self, count: Count) -> usize {
        count.map(self.0.len(), size_of::<ThingRef>(), size_of::<Scope>())
            + self
                .0
                .values()
                .filter_map(|scope| scope.members.as_ref())
                .map(|members| count.table(members.ids.capacity(), size_of::<Rc<str>>()))
                .sum::<usize>()
    }

    pub(super) fn heap_bytes(&self, seen: &mut WordSet<usize>) -> usize {
        self.owned_bytes(Count::Most)
            + self
                .0
                .values()
                .filter_map(|scope| scope.members.as_ref())
                .map(|members| {
                    // The same list already owns every text held by its index.
                    Value::List(members.source.clone()).heap_bytes(seen)
                })
                .sum::<usize>()
    }
}

pub(super) fn selected(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) -> EvalResult<Value> {
    if super::props::leaf(cx, g, thing, leaf!("manipulation.selectable"))? != Value::Boolean(true) {
        return Ok(Value::Boolean(false));
    }
    let Value::Text(id) = super::props::leaf(cx, g, thing, leaf!("identity.id"))? else {
        return Ok(Value::Boolean(false));
    };
    let mut at = cx.w.thing(thing).and_then(|thing| thing.parent);
    while let Some(scope) = at {
        let mode = super::props::leaf(cx, g, scope, leaf!("manipulation.selection.mode"))?;
        match mode {
            Value::Symbol(mode) if &*mode == "single" => {
                cx.w.selections.clear_members(scope);
                let selected = super::props::leaf(cx, g, scope, leaf!("manipulation.selection.value"))?;
                return Ok(Value::Boolean(matches!(selected, Value::Text(selected) if selected == id)));
            }
            Value::Symbol(mode) if &*mode == "multiple" => {
                let values = super::props::leaf(cx, g, scope, leaf!("manipulation.selection.values"))?;
                return Ok(Value::Boolean(match values {
                    Value::List(values) => cx.w.selections.contains(scope, values, &id),
                    _ => false,
                }));
            }
            _ => cx.w.selections.clear_members(scope),
        }
        at = cx.w.thing(scope).and_then(|thing| thing.parent);
    }
    Ok(Value::Boolean(false))
}

#[cfg(test)]
impl Scopes {
    pub(super) fn oracle_snapshot<'a>(&'a self, o: &super::oracle::Observer<'a>) -> super::OracleValue {
        use super::oracle::*;
        // Membership is a derived index, not an additional selection source.
        // Check its real content, but cache presence is allowed to vary by mode.
        for scope in self.0.values() {
            if let Some(m) = &scope.members {
                let mut actual = m.ids.iter().map(|id| id.to_string()).collect::<Vec<_>>();
                actual.sort();
                let mut expected = m
                    .source
                    .iter()
                    .filter_map(|v| if let Value::Text(v) = v { Some(v.to_string()) } else { None })
                    .collect::<Vec<_>>();
                expected.sort();
                expected.dedup();
                assert_eq!(
                    actual, expected,
                    "the retained membership index matches its actual immutable source"
                );
            }
        }
        sorted(self.0.iter().filter_map(|(&scope, s)| {
            s.anchor.map(|anchor| {
                record([("scope", o.thing_semantic(scope)), ("anchor", o.thing_semantic(anchor))])
            })
        }))
    }
}
