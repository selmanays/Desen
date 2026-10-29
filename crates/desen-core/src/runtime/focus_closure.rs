//! A closing scope's current source value survives only until focus reconciliation.
use super::scope::Cx;
use super::world::{Effect, G};
use crate::interaction::focus::{ClosedScope, Restore};
use crate::leaf;
use crate::value::{ThingRef, Value};

pub(super) fn record(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, implicit: bool) {
    let Some(scope) = cx.w.thing(thing).map(|record| record.mount_seq) else { return };
    if cx.w.task.as_ref().is_some_and(|task| {
        task.effects
            .iter()
            .any(|effect| matches!(effect, Effect::ClosedFocus(closed) if closed.scope == scope))
    }) {
        return;
    }
    let active = implicit
        || matches!(
            super::props::leaf(cx, g, thing, leaf!("interaction.focus.focus-scope.trap")),
            Ok(Value::Boolean(true))
        )
        || matches!(
            super::props::leaf(cx, g, thing, leaf!("interaction.focus.focus-scope.navigation")),
            Ok(Value::Symbol(_))
        )
        || matches!(
            super::props::leaf(cx, g, thing, leaf!("interaction.focus.focus-scope.typeahead")),
            Ok(Value::Boolean(true))
        );
    if !active {
        return;
    }
    let restore = match super::props::leaf(cx, g, thing, leaf!("interaction.focus.focus-scope.restore")) {
        Ok(Value::Symbol(value)) if &*value == "skip" => Restore::Skip,
        Ok(Value::Thing(target)) => {
            cx.w.thing(target).map_or(Restore::Skip, |record| Restore::Thing(record.mount_seq))
        }
        _ => Restore::Previous,
    };
    if let Some(task) = &mut cx.w.task {
        task.effects.push(Effect::ClosedFocus(ClosedScope { scope, restore }));
    }
}
