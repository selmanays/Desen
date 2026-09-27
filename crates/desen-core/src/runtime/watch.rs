//! `logic.when` watchers (spec 07 §6): baselines, pending flags, checks at
//! check points and rounds in tree pre-order.

use std::rc::Rc;

use super::dispatch;
use super::scope::Cx;
use super::world::{G, LayerKind, NodeKind, Payload, Site, Watcher, WatcherId};
use crate::value::{Record, ThingRef, Value};

/// A test value holds: `true`, or an optional that carries a value
/// (07 §6.1 item 1).
fn holds(value: &Value) -> bool {
    match value {
        Value::Boolean(b) => *b,
        Value::None => false,
        _ => true,
    }
}

pub(crate) fn add(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, layer: LayerKind, line: usize, changes: bool) {
    let test = g.derived();
    let id = cx.w.add_watcher(Watcher {
        thing,
        layer,
        line,
        changes,
        test,
        holds: false,
        baseline: Value::None,
        fresh: true,
        pending: false,
        previous: Value::None,
        dirty: true,
    });
    cx.w.nodes.insert(test, NodeKind::Test { watcher: id });
    g.set_eager(test, true);
    if let Some(t) = cx.w.thing_mut(thing) {
        t.watchers.push(id);
    }
}

pub(crate) fn remove(cx: &mut Cx<'_>, g: &mut G, id: WatcherId) {
    let Some(w) = cx.w.watcher(id).cloned() else { return };
    cx.remove_node(g, w.test);
    if let Some(entry) = cx.w.watchers.get_mut(id.0 as usize) {
        *entry = None;
        cx.w.free_watchers.push(id.0);
    }
}

fn report(cx: &mut Cx<'_>, id: WatcherId, error: crate::eval::EvalError) {
    let Some(thing) = cx.w.watcher(id).map(|w| w.thing) else { return };
    let identity = cx.w.thing(thing).map(|t| t.identity.clone());
    cx.w.report(error.code, format!("`logic.when`: {}", error.message), identity);
}

/// The check of 07 §6.3 for every watcher whose test is stale or new.
/// Returns whether any watcher is pending.
pub(crate) fn check(cx: &mut Cx<'_>, g: &mut G) -> bool {
    let ids: Vec<WatcherId> = (0..cx.w.watchers.len() as u32)
        .map(WatcherId)
        .filter(|id| cx.w.watcher(*id).is_some_and(|w| w.dirty || w.fresh))
        .collect();
    for id in ids {
        let Some(test) = cx.w.watcher(id).map(|w| w.test) else { continue };
        if let Some(w) = cx.w.watcher_mut(id) {
            w.dirty = false;
        }
        let value = match cx.read(g, test) {
            Ok(value) => value,
            Err(error) => {
                report(cx, id, error);
                continue;
            }
        };
        let Some(w) = cx.w.watcher_mut(id) else { continue };
        if w.changes {
            if w.fresh {
                w.baseline = value;
            } else {
                if value != w.baseline && !w.pending {
                    w.pending = true;
                    w.previous = w.baseline.clone();
                }
                w.baseline = value;
            }
        } else {
            let now = holds(&value);
            if now && !w.holds {
                w.pending = true;
            }
            w.holds = now;
        }
        w.fresh = false;
    }
    cx.w.watchers.iter().flatten().any(|w| w.pending)
}

/// Drops every pending flag; baselines keep their last values (07 §3.4).
pub(crate) fn discard_pending(cx: &mut Cx<'_>) {
    for w in cx.w.watchers.iter_mut().flatten() {
        w.pending = false;
    }
}

/// A round (07 §6.4): the pending watchers in tree pre-order, template
/// layer first, then canonical key order; each runs in its own transaction.
/// Returns false when the follow-up budget ran out.
pub(crate) fn round(cx: &mut Cx<'_>, g: &mut G) -> bool {
    let mut pending: Vec<(Vec<u32>, LayerKind, usize, WatcherId)> = Vec::new();
    for (i, w) in cx.w.watchers.iter().enumerate() {
        if let Some(w) = w
            && w.pending
        {
            pending.push((Vec::new(), w.layer, w.line, WatcherId(i as u32)));
        }
    }
    for entry in &mut pending {
        if let Some(thing) = cx.w.watcher(entry.3).map(|w| w.thing) {
            entry.0 = cx.w.order_key(thing);
        }
    }
    pending.sort();
    for (_, _, _, id) in pending {
        let Some(w) = cx.w.watcher(id).cloned() else { continue };
        if !cx.w.is_mounted(w.thing) {
            continue;
        }
        if let Some(watcher) = cx.w.watcher_mut(id) {
            watcher.pending = false;
        }
        let event = if w.changes {
            let current = match cx.read(g, w.test) {
                Ok(value) => value,
                Err(error) => {
                    report(cx, id, error);
                    continue;
                }
            };
            if current == w.previous {
                continue;
            }
            let fields: Record = [(Rc::from("value"), current), (Rc::from("previous"), w.previous.clone())]
                .into_iter()
                .collect();
            Some(Payload::record(Value::record(fields)))
        } else {
            None
        };
        if !super::task::start_follow_up(cx) {
            discard_pending(cx);
            return false;
        }
        let program = cx.w.program.clone();
        let site = Site::Thing(w.thing, w.layer);
        let value =
            cx.w.site_def(site)
                .and_then(|d| program.def(d))
                .and_then(|d| d.layer.handlers.get(w.line))
                .map(|h| h.value.clone());
        if let Some(value) = value {
            dispatch::run_value(cx, g, site, &value, event.as_ref());
            dispatch::drain(cx, g);
        }
    }
    true
}
