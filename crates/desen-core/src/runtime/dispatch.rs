//! Events (spec 06 §4): dispatch along the event path, handler values as
//! savepoints, custom events and the emit queue, lifecycle events.

use std::rc::Rc;

use desen_frame::{Direction, KeyInput, KeyPhase, Modifiers, Os};

use super::actions::Run;
use super::props;
use super::scope::Cx;
use super::world::{Budget, Emitted, Flags, G, LayerKind, Mark, Payload, Site, World};
use crate::compile::{CaptureTarget, EventId, HandlerKind};
use crate::eval::{EvalError, EvalResult, Locals};
use crate::interaction::keys::{key_matches, parse_chord, parse_key_name, shortcut_matches};
use crate::schema;
use crate::text::segment::EngineUnicode;
use crate::value::{ThingRef, Value};

/// EMIT_DEPTH (07 §16).
pub(crate) const EMIT_DEPTH: u32 = 32;

/// The event a dispatch delivers.
#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    /// An ontology event by path, with the event's values for its filter
    /// arguments by name (06 §3.2): `interaction.keyboard.key` with
    /// `[("name", "Enter"), ("phase", press)]`.
    Ontology { path: &'static str, filters: Vec<(Rc<str>, Value)> },
    /// A custom event by its declaration (06 §4.8).
    Custom(EventId),
}

impl Event {
    /// An ontology event without filter values.
    pub fn ontology(path: &str) -> Option<Event> {
        schema::handler(path)
            .filter(|e| e.is_event())
            .map(|e| Event::Ontology { path: e.path, filters: Vec::new() })
    }

    fn bubbles(&self) -> bool {
        match self {
            Event::Ontology { path, .. } => schema::entry(path).is_some_and(|e| e.bubbles),
            Event::Custom(_) => true,
        }
    }

    /// Input and custom events skip disabled things (06 §4.11 item 7).
    fn skips_disabled(&self) -> bool {
        match self {
            Event::Ontology { path, .. } => {
                !(path.starts_with("lifecycle.")
                    || path.starts_with("network.")
                    || *path == "structure.package.invoked"
                    || *path == "structure.package.requested")
            }
            Event::Custom(_) => true,
        }
    }
}

/// A key's filters match an event's values: every filter equals the value
/// of the same name; an optional filter left `none` matches anything.
fn filters_match(key: &[(Rc<str>, Value)], event: &[(Rc<str>, Value)]) -> bool {
    key.iter().all(|(name, value)| {
        value.is_none() || event.iter().find(|(n, _)| n == name).is_none_or(|(_, v)| v == value)
    })
}

fn selects(target: &CaptureTarget, event: &Event, keyboard: Option<(&Keyboard, Direction)>) -> bool {
    match (target, event) {
        (CaptureTarget::Event { path, filters }, Event::Ontology { path: p, filters: f }) => keyboard
            .map_or_else(
                || path == p && filters_match(filters, f),
                |(keys, direction)| keys.matches(path, filters, event, direction),
            ),
        (CaptureTarget::Custom { event: Some(id), .. }, Event::Custom(e)) => id == e,
        _ => false,
    }
}

/// Whether a handler line runs for an event in the bubble phase.
fn matches(kind: &HandlerKind, event: &Event, keyboard: Option<(&Keyboard, Direction)>) -> bool {
    match (kind, event) {
        (HandlerKind::Event { path, filters }, Event::Ontology { path: p, filters: f }) => keyboard
            .map_or_else(
                || path == p && filters_match(filters, f),
                |(keys, direction)| keys.matches(path, filters, event, direction),
            ),
        (HandlerKind::On { event: Some(id), .. }, Event::Custom(e)) => id == e,
        _ => false,
    }
}

/// Key and shortcut selectors share one dispatch and its propagation flags.
#[derive(Debug, Clone)]
pub(crate) struct Keyboard {
    input: KeyInput,
    os: Os,
    typing: bool,
}

impl Keyboard {
    pub fn new(cx: &mut Cx<'_>, g: &mut G, event: &Event, payload: &Payload, typing: bool) -> Option<Self> {
        let Event::Ontology { path: "interaction.keyboard.key", filters } = event else { return None };
        let Value::Record(fields) = &payload.fields else { return None };
        let Value::Text(key) = fields.get("key")? else { return None };
        let Value::Text(physical) = fields.get("physical")? else { return None };
        let Value::Record(modifiers) = fields.get("modifiers")? else { return None };
        let pressed = filters.iter().find(|(name, _)| &**name == "phase").map(|(_, v)| v);
        let os = match props::global(cx, g, "responsive.platform.os").ok().as_ref() {
            Some(Value::Symbol(name)) => match &**name {
                "macos" => Os::Macos,
                "windows" => Os::Windows,
                "linux" => Os::Linux,
                "ios" => Os::Ios,
                "android" => Os::Android,
                _ => Os::Other,
            },
            _ => Os::Other,
        };
        Some(Self {
            input: KeyInput {
                kind: if matches!(pressed, Some(Value::Symbol(name)) if &**name == "release") {
                    KeyPhase::Up
                } else {
                    KeyPhase::Down
                },
                key: key.to_string(),
                physical: physical.to_string(),
                text: None,
                repeat: fields.get("repeat") == Some(&Value::Boolean(true)),
                modifiers: Modifiers {
                    shift: modifiers.get("shift") == Some(&Value::Boolean(true)),
                    alt: modifiers.get("alt") == Some(&Value::Boolean(true)),
                    ctrl: modifiers.get("ctrl") == Some(&Value::Boolean(true)),
                    cmd: modifiers.get("cmd") == Some(&Value::Boolean(true)),
                },
                clipboard: None,
            },
            os,
            typing,
        })
    }

    fn matches(&self, path: &str, filters: &[(Rc<str>, Value)], event: &Event, direction: Direction) -> bool {
        let filter = |name: &str| filters.iter().find(|(n, _)| &**n == name).map(|(_, v)| v);
        match path {
            "interaction.keyboard.key" => {
                let name = match filter("name") {
                    Some(Value::Text(name)) => match parse_key_name(name, &EngineUnicode, &EngineUnicode) {
                        Ok(name) => Some(name),
                        Err(_) => return false,
                    },
                    Some(Value::None) | None => None,
                    _ => return false,
                };
                let phase = if matches!(filter("phase"), Some(Value::Symbol(name)) if &**name == "release") {
                    KeyPhase::Up
                } else {
                    KeyPhase::Down
                };
                key_matches(name.as_ref(), phase, &self.input, direction)
            }
            "interaction.keyboard.shortcut" => {
                let Some(Value::Text(chord)) = filter("chord") else { return false };
                parse_chord(chord, &EngineUnicode, &EngineUnicode)
                    .is_ok_and(|chord| shortcut_matches(&chord, &self.input, self.os, direction, self.typing))
            }
            _ => {
                matches!(event, Event::Ontology { path: p, filters: f } if path == *p && filters_match(filters, f))
            }
        }
    }
}

fn keyboard_direction(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) -> Direction {
    match props::effective(cx, g, thing, crate::leaf!("layout.direction")) {
        Ok(Value::Symbol(name)) if &*name == "rtl" => Direction::Rtl,
        _ => Direction::Ltr,
    }
}

impl Cx<'_> {
    /// Opens a savepoint over cell writes, queued emits and flags.
    pub fn savepoint(&mut self, g: &mut G) {
        g.savepoint();
        let media = super::media::checkpoint(self);
        self.w.marks.push(Mark {
            effects: self.w.task.as_ref().map_or(0, |t| t.effects.len()),
            emits: self.w.emits.len(),
            flags: self.w.flags,
            renames: self.w.renames.len(),
            history: self.w.history.checkpoint(),
            requests: self.w.requests.checkpoint(),
            timers: self.w.timers.checkpoint(),
            media,
        });
    }

    pub fn commit(&mut self, g: &mut G) {
        g.commit_savepoint();
        self.w.marks.pop();
    }

    /// Undoes everything the savepoint did (07 §4.3).
    pub fn rollback(&mut self, g: &mut G) {
        g.rollback_savepoint();
        if let Some(mark) = self.w.marks.pop() {
            if let Some(task) = self.w.task.as_mut() {
                task.effects.truncate(mark.effects);
            }
            self.w.emits.truncate(mark.emits);
            // `stop` and `prevent` roll back (07 §4.3); actions that ran still
            // consumed the input (06 §9.5).
            self.w.flags = Flags { acted: self.w.flags.acted, ..mark.flags };
            self.w.renames.truncate(mark.renames);
            super::history::rollback(self.w, mark.history);
            self.w.requests.rollback(g, mark.requests);
            self.w.timers.rollback(mark.timers);
            super::media::rollback(self, mark.media);
        }
    }
}

/// Runs one handler value as a savepoint (06 §4.4, 07 §4.1): a failure
/// rolls back the value's writes, emits and flags and is reported.
pub(crate) fn run_value(cx: &mut Cx<'_>, g: &mut G, site: Site, value: &Value, event: Option<&Payload>) {
    cx.savepoint(g);
    cx.w.budgets.push(Budget::Task);
    let run = Run { site, event };
    let mut locals = Locals::new();
    let result = cx.w.step(1).and_then(|_| run.run(cx, g, &mut locals, value, 0));
    cx.w.budgets.pop();
    match result {
        Ok(()) => cx.commit(g),
        Err(error) => {
            cx.rollback(g);
            let identity = cx.w.site_origin(site);
            cx.w.report(error.code, error.message, Some(identity));
        }
    }
}

/// The handler lines of a thing that run for an event, template layer
/// first, each in canonical key order (03 §5).
fn handlers(cx: &Cx<'_>, thing: ThingRef, pick: &dyn Fn(&HandlerKind) -> bool) -> Vec<(LayerKind, Value)> {
    let Some(t) = cx.w.thing(thing) else { return Vec::new() };
    let program = &cx.w.program;
    let mut out = Vec::new();
    for (layer, def) in [(LayerKind::Template, t.template), (LayerKind::Own, Some(t.def))] {
        let Some(d) = def.and_then(|d| program.def(d)) else { continue };
        for line in &d.layer.handlers {
            if pick(&line.kind) {
                out.push((layer, line.value.clone()));
            }
        }
    }
    out
}

/// Runs a lifecycle event's keys on one thing (06 §4.10), then the
/// listeners of the event on it (§4.7 item 6); lifecycle events do not
/// bubble.
pub(crate) fn lifecycle(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, path: &'static str) {
    #[cfg(test)]
    LIFECYCLE_VISITS.with(|visits| visits.set(visits.get() + 1));
    let current = |cx: &Cx<'_>| {
        cx.w.thing(thing)
            .is_some_and(|t| !t.leaving || matches!(path, "lifecycle.disappear" | "lifecycle.destroy"))
    };
    let values =
        handlers(cx, thing, &|kind| matches!(kind, HandlerKind::Event { path: p, .. } if *p == path));
    for (layer, value) in values {
        if !current(cx) {
            return;
        }
        run_value(cx, g, Site::Thing(thing, layer), &value, None);
    }
    if current(cx) {
        listeners(cx, g, thing, &Event::Ontology { path, filters: Vec::new() }, &Payload::none());
    }
}

/// Border-box updates precede every visibility transition in the same
/// initial layout transaction (07 §7.3). The visibility suffix drains emits.
pub(crate) fn layout_updated(cx: &mut Cx<'_>, g: &mut G) {
    let events = std::mem::take(&mut cx.w.layout_update_events);
    let ordered = cx.w.order_lifecycle(g, events);
    for thing in ordered {
        if cx.w.is_mounted(thing) {
            lifecycle(cx, g, thing, "lifecycle.update");
        }
    }
}

/// One pass's visibility transitions: every disappearance before every
/// appearance, each in tree pre-order (07 §7.3).
pub(crate) fn visibility_changed(cx: &mut Cx<'_>, g: &mut G) {
    let events = std::mem::take(&mut cx.w.visibility_events);
    let mut ordered: Vec<_> = {
        let mut keys = super::world::OrderKeys::new(cx.w);
        events.into_iter().map(|(thing, shown)| (shown, keys.key(thing), thing)).collect()
    };
    ordered.sort();
    for (shown, _, thing) in ordered {
        if cx.w.is_mounted(thing) {
            lifecycle(cx, g, thing, if shown { "lifecycle.appear" } else { "lifecycle.disappear" });
        }
    }
    drain(cx, g);
}

#[cfg(test)]
std::thread_local! {
    static LIFECYCLE_VISITS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The things lifecycle events visited since the last call.
#[cfg(test)]
pub(crate) fn take_lifecycle_visits() -> usize {
    LIFECYCLE_VISITS.with(|visits| visits.replace(0))
}

/// Settled layout is delivered once to the mounted tree, then its emits.
/// Without `events.listen` keys, only a thing whose own lines handle the
/// event runs anything: the others are passed over in the same order.
pub(crate) fn layout_completed(cx: &mut Cx<'_>, g: &mut G) {
    let things = cx.w.lifecycle_targets(g, "lifecycle.layout");
    let things = cx.w.order_lifecycle(g, things);
    for thing in things {
        lifecycle(cx, g, thing, "lifecycle.layout");
    }
    drain(cx, g);
}

/// `lifecycle.suspend(phase)` on every mounted thing in tree pre-order
/// (07 §12 item 2), each thing's listeners after its own keys, then the
/// emitted events.
pub(crate) fn suspend(cx: &mut Cx<'_>, g: &mut G, start: bool) {
    let event = Event::Ontology {
        path: "lifecycle.suspend",
        filters: vec![(Rc::from("phase"), Value::symbol(if start { "start" } else { "end" }))],
    };
    let payload = Payload::none();
    for thing in cx.w.pre_order() {
        for (layer, value) in handlers(cx, thing, &|kind| matches(kind, &event, None)) {
            if cx.w.is_mounted(thing) {
                run_value(cx, g, Site::Thing(thing, layer), &value, None);
            }
        }
        if cx.w.is_mounted(thing) {
            listeners(cx, g, thing, &event, &payload);
        }
    }
    drain(cx, g);
}

fn enabled(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) -> bool {
    !matches!(props::effective(cx, g, thing, crate::leaf!("existence.enabled")), Ok(Value::Boolean(false)))
}

/// What a dispatch did (06 §4.6, §9.5).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DispatchOutcome {
    /// `prevent` ran: the event's built-ins are cancelled.
    pub prevented: bool,
    /// `stop` ran.
    pub stopped: bool,
    /// A matching key ran at least one action (or `prevent`): the input
    /// was consumed by handlers.
    pub consumed: bool,
}

/// Native propagation phases. A scope boundary can put a child dispatch
/// between the host's existing capture and bubble walks.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum DispatchPhase {
    #[default]
    Both,
    Capture,
    Bubble,
}

/// How a dispatch runs besides its event.
#[derive(Debug, Clone, Default)]
pub(crate) struct Route {
    /// The emit depth of the event (06 §4.8 item 5).
    pub depth: u32,
    /// The event path, for an emitter that unmounted (06 §4.8 item 6).
    pub path: Option<Vec<ThingRef>>,
    /// The target's keys run even when it is disabled (06 §4.11 item 7).
    pub allow_disabled_target: bool,
    pub keyboard: Option<Keyboard>,
    pub phase: DispatchPhase,
}

/// Dispatches an event at `target` (06 §4.4): the capture phase from the
/// path's root to the target, then the bubble phase from the target up
/// (only the target for an event that does not bubble).
pub(crate) fn dispatch(
    cx: &mut Cx<'_>,
    g: &mut G,
    target: ThingRef,
    event: &Event,
    payload: &Payload,
    route: Route,
) -> DispatchOutcome {
    let Route { depth, path, allow_disabled_target, keyboard, phase } = route;
    let saved_flags = cx.w.flags;
    let saved_depth = cx.w.dispatch_depth;
    cx.w.flags = Flags::default();
    cx.w.dispatch_depth = depth;
    let bubbles = event.bubbles();
    let mut path: Vec<ThingRef> = path.unwrap_or_else(|| {
        let mut out = vec![target];
        let mut at = target;
        while bubbles && let Some(parent) = cx.w.thing(at).and_then(|t| t.parent) {
            out.push(parent);
            at = parent;
        }
        out
    });
    path.retain(|r| cx.w.is_mounted(*r));
    let skips_disabled = event.skips_disabled();
    let active = |cx: &mut Cx<'_>, g: &mut G, r: ThingRef| -> bool {
        !skips_disabled || (allow_disabled_target && r == target) || enabled(cx, g, r)
    };
    if bubbles && phase != DispatchPhase::Bubble {
        for r in path.iter().rev().copied() {
            if !active(cx, g, r) {
                continue;
            }
            let keys = keyboard.as_ref().map(|k| (k, keyboard_direction(cx, g, r)));
            let values =
                handlers(cx, r, &|kind| matches!(kind, HandlerKind::Capture(t) if selects(t, event, keys)));
            for (layer, value) in values {
                run_value(cx, g, Site::Thing(r, layer), &value, Some(payload));
            }
            if cx.w.flags.stop {
                break;
            }
        }
    }
    if !cx.w.flags.stop && phase != DispatchPhase::Capture {
        for r in path.iter().copied() {
            if !cx.w.is_mounted(r) || !active(cx, g, r) {
                continue;
            }
            let keys = keyboard.as_ref().map(|k| (k, keyboard_direction(cx, g, r)));
            let values = handlers(cx, r, &|kind| matches(kind, event, keys));
            for (layer, value) in values {
                run_value(cx, g, Site::Thing(r, layer), &value, Some(payload));
            }
            listeners_keyboard(cx, g, r, event, payload, keyboard.as_ref());
            if cx.w.flags.stop {
                break;
            }
        }
    }
    let flags = cx.w.flags;
    cx.w.flags = saved_flags;
    cx.w.dispatch_depth = saved_depth;
    DispatchOutcome { prevented: flags.prevent, stopped: flags.stop, consumed: flags.acted || flags.prevent }
}

/// `events.listen.T.E` keys whose `T` is `thing` (06 §4.7): in tree
/// pre-order of the listening things, template layer first. A thing being
/// unmounted listens until its own unmount detaches its keys (07 §8.4
/// item 3), so an ancestor in the removed subtree hears the
/// `lifecycle.destroy` of its descendants.
fn listeners(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, event: &Event, payload: &Payload) {
    listeners_keyboard(cx, g, thing, event, payload, None);
}

fn listeners_keyboard(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    event: &Event,
    payload: &Payload,
    keyboard: Option<&Keyboard>,
) {
    let program = cx.w.program.clone();
    if !program.listens {
        return;
    }
    let mut found: Vec<(ThingRef, LayerKind, Value)> = Vec::new();
    let owners = if matches!(event, Event::Ontology { path, .. }
        if matches!(*path, "lifecycle.update" | "lifecycle.layout"))
    {
        cx.w.lifecycle_listener_owners(g)
    } else {
        cx.w.pre_order()
    };
    for listener in owners {
        let Some(t) = cx.w.thing(listener).filter(|t| !t.listeners_detached) else { continue };
        let layers = [(LayerKind::Template, t.template), (LayerKind::Own, Some(t.def))];
        let mut direction = None;
        for (layer, def) in layers {
            let Some(d) = def.and_then(|d| program.def(d)) else { continue };
            for line in &d.layer.handlers {
                let HandlerKind::Listen { thing: name, target } = &line.kind else { continue };
                let site = Site::Thing(listener, layer);
                if super::names::listened(cx.w, site, name) != Some(thing) {
                    continue;
                }
                let keys = keyboard
                    .map(|k| (k, *direction.get_or_insert_with(|| keyboard_direction(cx, g, listener))));
                if !selects(target, event, keys) {
                    continue;
                }
                found.push((listener, layer, line.value.clone()));
            }
        }
    }
    for (listener, layer, value) in found {
        run_value(cx, g, Site::Thing(listener, layer), &value, Some(payload));
    }
}

/// `emit N [r]` (06 §4.8): resolves `N` from the line's site, converts the
/// payload to the declared record and queues the event.
pub(crate) fn emit(cx: &mut Cx<'_>, g: &mut G, site: Site, name: &str, payload: Value) -> EvalResult<()> {
    let program = cx.w.program.clone();
    let def = cx.w.site_def(site).ok_or_else(super::scope::detached)?;
    let event = program
        .resolve_event(def, name, false)
        .ok_or_else(|| EvalError::new("D1603", format!("The event `{name}` is not declared here.")))?;
    let declared = program.event(event).and_then(|e| e.payload.clone());
    let payload = match declared {
        Some(ty) => {
            let given = if payload.is_none() { Value::record(Default::default()) } else { payload };
            super::evaluate::convert(given, &ty, &program.types)?
        }
        None => Value::None,
    };
    let emitter = cx.w.site_thing(site).ok_or_else(super::scope::detached)?;
    let depth = cx.w.dispatch_depth + 1;
    if depth > EMIT_DEPTH {
        let identity = cx.w.site_origin(site);
        cx.w.report(
            "R7203",
            format!("`emit {name}` would nest deeper than {EMIT_DEPTH}; it was dropped."),
            Some(identity),
        );
        return Ok(());
    }
    let _ = g;
    let mut path = vec![emitter];
    let mut at = emitter;
    while let Some(parent) = cx.w.thing(at).and_then(|t| t.parent) {
        path.push(parent);
        at = parent;
    }
    cx.w.emits.push_back(Emitted {
        event: Event::Custom(event),
        payload: Payload::record(payload),
        target: emitter,
        depth,
        path,
        allow_disabled_target: false,
    });
    Ok(())
}

/// Queues an ontology event a built-in raises at `target` (06 §4.8 item
/// 2): one level deeper than the dispatch whose built-ins queue it, 1
/// outside a dispatch. Past EMIT_DEPTH it is dropped (R7203).
pub(crate) fn enqueue(
    w: &mut World,
    target: ThingRef,
    event: &Event,
    payload: &Payload,
    allow_disabled: bool,
) {
    let depth = w.builtin_depth + 1;
    if depth > EMIT_DEPTH {
        let identity = w.thing_origin(target);
        let name: Rc<str> = match event {
            Event::Ontology { path, .. } => Rc::from(*path),
            Event::Custom(id) => w.program.event(*id).map_or_else(|| Rc::from(""), |e| e.name.clone()),
        };
        w.report("R7203", format!("`{name}` would nest deeper than {EMIT_DEPTH}; it was dropped."), identity);
        return;
    }
    w.emits.push_back(Emitted {
        event: event.clone(),
        payload: payload.clone(),
        target,
        depth,
        path: Vec::new(),
        allow_disabled_target: allow_disabled,
    });
}

/// An ontology event a built-in queued, once the emit queue dispatched it
/// (06 §4.8 item 2): the engine runs its built-ins unless it was
/// prevented.
#[derive(Debug, Clone, PartialEq)]
pub struct QueuedEvent {
    pub target: ThingRef,
    pub event: Event,
    pub payload: Payload,
    pub outcome: DispatchOutcome,
}

/// Dispatches the emit queue first in first out (06 §4.8 items 3–4) until
/// it is empty, or until it dispatched an ontology event a built-in
/// queued, which it returns so its built-ins run before the rest of the
/// queue. Events queued meanwhile join the queue.
pub(crate) fn drain_next(cx: &mut Cx<'_>, g: &mut G) -> Option<QueuedEvent> {
    while let Some(emitted) = cx.w.emits.pop_front() {
        let Emitted { event, payload, target, depth, path, allow_disabled_target } = emitted;
        let path = match (&event, cx.w.is_mounted(target)) {
            (_, true) => None,
            // An unmounted emitter's event bubbles through the ancestors
            // that are still mounted (06 §4.8 item 6).
            (Event::Custom(_), false) => Some(path),
            // A built-in's target that unmounted gets nothing (§9.3 item 5).
            (Event::Ontology { .. }, false) => continue,
        };
        let route = Route { depth, path, allow_disabled_target, keyboard: None, phase: DispatchPhase::Both };
        let outcome = dispatch(cx, g, target, &event, &payload, route);
        if matches!(event, Event::Ontology { .. }) {
            cx.w.builtin_depth = depth;
            return Some(QueuedEvent { target, event, payload, outcome });
        }
    }
    None
}

/// Drains the emit queue at the runtime's own points: after lifecycle and
/// watcher values (06 §4.8 item 3). Built-ins are the engine's, so the
/// engine drains the events its built-ins queue itself, with
/// `Runtime::drain_emits`, before the task reaches a check point.
pub(crate) fn drain(cx: &mut Cx<'_>, g: &mut G) {
    while drain_next(cx, g).is_some() {}
}
