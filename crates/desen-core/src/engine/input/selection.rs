//! One native M3 owner for pointer, keyboard and Assist selection.

use std::rc::Rc;

use desen_frame::{KeyInput, Modifiers};

use crate::interaction::pointer::PointerTree;
use crate::leaf;
use crate::runtime::BindSource;
use crate::schema::Leaf;
use crate::value::Value;

use super::{Cx, InputState};
use crate::engine::scene::ThingId;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Single,
    Multiple,
}

impl Mode {
    fn leaf(self) -> Leaf {
        match self {
            Self::Single => leaf!("manipulation.selection.value"),
            Self::Multiple => leaf!("manipulation.selection.values"),
        }
    }
}

struct Item {
    thing: ThingId,
    scope: ThingId,
    mode: Mode,
    id: Rc<str>,
}

/// A selected multiple item collapses only if its own unclaimed click arrives.
#[derive(Clone, Copy)]
pub(super) struct Deferred {
    scope: ThingId,
    thing: ThingId,
}

#[derive(Default)]
pub(super) struct Selection {
    pub(super) pending: Option<Deferred>,
}

fn mode(cx: &mut Cx<'_, '_>, thing: ThingId) -> Option<Mode> {
    match cx.leaf(thing, leaf!("manipulation.selection.mode")) {
        Value::Symbol(mode) if &*mode == "single" => Some(Mode::Single),
        Value::Symbol(mode) if &*mode == "multiple" => Some(Mode::Multiple),
        _ => None,
    }
}

fn scope(cx: &mut Cx<'_, '_>, thing: ThingId) -> Option<(ThingId, Mode)> {
    let chain: Vec<_> = cx.tree().chain(thing).skip(1).collect();
    chain.into_iter().find_map(|parent| mode(cx, parent).map(|mode| (parent, mode)))
}

fn direct_item(cx: &mut Cx<'_, '_>, thing: ThingId) -> Option<Item> {
    if cx.leaf(thing, leaf!("manipulation.selectable")) != Value::Boolean(true) {
        return None;
    }
    let Value::Text(id) = cx.leaf(thing, leaf!("identity.id")) else { return None };
    let (scope, mode) = scope(cx, thing)?;
    Some(Item { thing, scope, mode, id })
}

fn item(cx: &mut Cx<'_, '_>, target: ThingId) -> Option<Item> {
    let chain: Vec<_> = cx.tree().chain(target).collect();
    chain.into_iter().find_map(|thing| cx.tree().can_receive(thing).then(|| direct_item(cx, thing)).flatten())
}

fn members(cx: &mut Cx<'_, '_>, scope: ThingId) -> Vec<Item> {
    let things: Vec<_> = cx.pipeline.things().collect();
    things.into_iter().filter_map(|thing| direct_item(cx, thing)).filter(|item| item.scope == scope).collect()
}

fn values(cx: &mut Cx<'_, '_>, item: &Item) -> Vec<Rc<str>> {
    match cx.leaf(item.scope, item.mode.leaf()) {
        Value::Text(id) if item.mode == Mode::Single => vec![id],
        Value::List(values) if item.mode == Mode::Multiple => values
            .iter()
            .filter_map(|value| match value {
                Value::Text(id) => Some(id.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    }
}

fn add_missing(to: &mut Vec<Rc<str>>, ids: impl IntoIterator<Item = Rc<str>>) {
    let mut present: crate::base::hash::WordSet<Rc<str>> = to.iter().cloned().collect();
    for id in ids {
        if present.insert(id.clone()) {
            to.push(id);
        }
    }
}

fn mod_down(modifiers: Modifiers, cx: &Cx<'_, '_>) -> bool {
    if crate::interaction::is_apple(cx.os()) { modifiers.cmd } else { modifiers.ctrl }
}

impl InputState {
    fn selection_write(&mut self, cx: &mut Cx<'_, '_>, item: &Item, ids: Vec<Rc<str>>) -> bool {
        if cx.bind_source(item.scope, item.mode.leaf()) == BindSource::OneWay {
            return false;
        }
        let value = match item.mode {
            Mode::Single => ids.into_iter().next().map_or(Value::None, Value::Text),
            Mode::Multiple => Value::list(ids.into_iter().map(Value::Text).collect()),
        };
        cx.bind(item.scope, item.mode.leaf(), value);
        cx.out.consumed = true;
        true
    }

    fn selection_range(&self, cx: &mut Cx<'_, '_>, item: &Item) -> Option<Vec<Rc<str>>> {
        let anchor = cx.program.selection_anchor(item.scope)?;
        let all = members(cx, item.scope);
        let from = all.iter().position(|item| item.thing == anchor)?;
        let to = all.iter().position(|member| member.thing == item.thing)?;
        let (from, to) = (from.min(to), from.max(to));
        let mut ids = Vec::new();
        add_missing(
            &mut ids,
            all.into_iter()
                .skip(from)
                .take(to - from + 1)
                .filter(|item| cx.tree().can_receive(item.thing))
                .map(|item| item.id),
        );
        Some(ids)
    }

    /// Called after the triggering dispatch, before its task settles.
    pub(super) fn selection_press(
        &mut self,
        cx: &mut Cx<'_, '_>,
        target: ThingId,
        modifiers: Modifiers,
    ) -> Option<Deferred> {
        let item = item(cx, target)?;
        if cx.bind_source(item.scope, item.mode.leaf()) == BindSource::OneWay {
            return None;
        }
        let selected = cx.program.selected(&cx.pipeline.geometry(), item.thing);
        let toggle = mod_down(modifiers, cx);
        let required = cx.leaf(item.scope, leaf!("manipulation.selection.required")) == Value::Boolean(true);
        if item.mode == Mode::Multiple
            && modifiers.shift
            && let Some(range) = self.selection_range(cx, &item)
        {
            let mut next = if toggle { values(cx, &item) } else { Vec::new() };
            add_missing(&mut next, range);
            if !next.is_empty() || !required {
                self.selection_write(cx, &item, next);
            }
            return None;
        }
        if item.mode == Mode::Multiple && !toggle && selected {
            cx.program.set_selection_anchor(item.scope, Some(item.thing));
            cx.out.builtins = true;
            cx.out.consumed = true;
            return Some(Deferred { scope: item.scope, thing: item.thing });
        }
        let old = values(cx, &item);
        let mut next = if item.mode == Mode::Multiple && toggle { old.clone() } else { Vec::new() };
        if toggle && selected {
            next.retain(|id| id != &item.id);
        } else {
            add_missing(&mut next, [item.id.clone()]);
        }
        if required && next.is_empty() {
            next = old;
        }
        if self.selection_write(cx, &item, next) {
            cx.program.set_selection_anchor(item.scope, Some(item.thing));
        }
        None
    }

    pub(super) fn selection_click(
        &mut self,
        cx: &mut Cx<'_, '_>,
        target: ThingId,
        pending: Option<Deferred>,
    ) {
        let Some(pending) = pending else { return };
        let Some(item) = item(cx, target) else { return };
        if item.scope == pending.scope && item.thing == pending.thing && item.mode == Mode::Multiple {
            self.selection_write(cx, &item, vec![item.id.clone()]);
        }
    }

    /// Selection effects of scope arrows/Home/End and typeahead share the same anchor.
    pub(super) fn selection_focus(
        &mut self,
        cx: &mut Cx<'_, '_>,
        target: ThingId,
        modifiers: Modifiers,
        navigation: bool,
    ) {
        if mod_down(modifiers, cx) {
            return;
        }
        let Some(item) = item(cx, target) else { return };
        if navigation && modifiers.shift && item.mode == Mode::Multiple {
            let had_anchor = cx.program.selection_anchor(item.scope).is_some();
            let range = self.selection_range(cx, &item).unwrap_or_else(|| vec![item.id.clone()]);
            if self.selection_write(cx, &item, range) && !had_anchor {
                cx.program.set_selection_anchor(item.scope, Some(item.thing));
            }
            return;
        }
        if cx.leaf(item.scope, leaf!("manipulation.selection.follows-focus")) == Value::Boolean(true)
            && self.selection_write(cx, &item, vec![item.id.clone()])
            && !modifiers.shift
        {
            cx.program.set_selection_anchor(item.scope, Some(item.thing));
        }
    }

    /// Step 8 does not consume repeats or modifier activation chords.
    pub(super) fn selection_key(&mut self, cx: &mut Cx<'_, '_>, target: ThingId, key: &KeyInput) -> bool {
        if key.repeat {
            return false;
        }
        let Some(item) = item(cx, target) else { return false };
        if mod_down(key.modifiers, cx)
            && key.key.eq_ignore_ascii_case("a")
            && !key.modifiers.alt
            && item.mode == Mode::Multiple
            && self.editing_thing(cx).is_none()
        {
            let members = members(cx, item.scope);
            let mut ids = Vec::new();
            let mut anchor = None;
            let mut present = crate::base::hash::WordSet::default();
            for member in members {
                if cx.tree().can_receive(member.thing) {
                    anchor = Some(member.thing);
                    if present.insert(member.id.clone()) {
                        ids.push(member.id);
                    }
                }
            }
            if self.selection_write(cx, &item, ids)
                && let Some(anchor) = anchor
            {
                cx.program.set_selection_anchor(item.scope, Some(anchor));
            }
            return true;
        }
        if !matches!(key.key.as_str(), "Space" | "Enter")
            || key.modifiers.alt
            || key.modifiers.ctrl
            || key.modifiers.cmd
        {
            return false;
        }
        let old = values(cx, &item);
        let mut next = if item.mode == Mode::Multiple { old.clone() } else { Vec::new() };
        if item.mode == Mode::Multiple && old.iter().any(|id| id == &item.id) {
            next.retain(|id| id != &item.id);
        } else {
            add_missing(&mut next, [item.id.clone()]);
        }
        if next.is_empty()
            && cx.leaf(item.scope, leaf!("manipulation.selection.required")) == Value::Boolean(true)
        {
            next = old;
        }
        if self.selection_write(cx, &item, next) && !key.modifiers.shift {
            cx.program.set_selection_anchor(item.scope, Some(item.thing));
        }
        true
    }

    pub(super) fn selection_reconcile(&mut self, cx: &mut Cx<'_, '_>) {
        if self.selection.pending.is_some_and(|pending| {
            !cx.tree().can_receive(pending.thing) || mode(cx, pending.scope) != Some(Mode::Multiple)
        }) {
            self.selection.pending = None;
        }
    }
}

#[cfg(test)]
impl Selection {
    pub(super) fn oracle_snapshot(
        &self,
        thing: &mut impl FnMut(ThingId) -> crate::runtime::OracleValue,
    ) -> crate::runtime::OracleValue {
        use crate::runtime::oracle::{optional, record};
        optional(self.pending.as_ref(), |d| record([("scope", thing(d.scope)), ("thing", thing(d.thing))]))
    }
}
