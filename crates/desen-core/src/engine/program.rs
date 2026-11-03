//! The running package as the engine drives it (spec 07 §3, §11, §12;
//! 06 §4): tasks, dispatch, built-in writes to bind leaves and the task's
//! shell effects.
//!
//! The runtime implements [`Program`]. An input task is `begin_task`, then
//! `dispatch` for each event the engine routes, with the engine's
//! built-ins in between (writing bind leaves with `write_bind`, readouts
//! with `Scene::set_readout`, and queueing the ontology events they raise
//! with `enqueue`), `drain_emits` after each input dispatch and its
//! built-ins until the emit queue is empty, running the built-ins of each
//! queued event it hands back, and `end_task`, which settles the task and
//! returns its effects (06 §4.4–§4.8, 07 §3.2).

use std::rc::Rc;

use desen_frame::{EnvironmentUpdate, Launch, Modality};

use super::scene::{Geometry, Scene, SceneThing, ThingId};
use crate::diag::Diagnostic;
use crate::interaction::keys::HistoryCommand;
use crate::runtime::{BindSource, HistoryInput};
use crate::schema::Leaf;
use crate::value::Value;

/// An ontology event with its values for the filter arguments of the
/// handler keys that select it (06 §3.2): `interaction.keyboard.key` with
/// `[("name", "Enter"), ("phase", press)]`.
#[derive(Debug, Clone, PartialEq)]
pub struct Event {
    pub path: &'static str,
    pub filters: Vec<(Rc<str>, Value)>,
}

impl Event {
    pub fn new(path: &'static str) -> Event {
        Event { path, filters: Vec::new() }
    }

    pub fn with(mut self, name: &str, value: Value) -> Event {
        self.filters.push((Rc::from(name), value));
        self
    }
}

/// A payload field read by calling it with a space (06 §4.2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PayloadCall {
    /// `position(space)`: a point in viewport space.
    Point { x: f64, y: f64 },
    /// `delta(space)`: from one viewport point to another, converted.
    Delta { from: (f64, f64), to: (f64, f64) },
}

/// A plain payload field, or a thing the program turns into its thing
/// reference (`target`, `over`).
#[derive(Debug, Clone, PartialEq)]
pub enum Field {
    Value(Value),
    Thing(Option<ThingId>),
}

/// The payload of a dispatched event.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Payload {
    /// The plain fields; `None` for an event without a payload.
    pub fields: Option<Vec<(Rc<str>, Field)>>,
    pub calls: Vec<(Rc<str>, PayloadCall)>,
}

impl Payload {
    pub fn none() -> Payload {
        Payload::default()
    }

    /// A payload with these plain fields and no calls.
    pub fn of(fields: Vec<(Rc<str>, Field)>) -> Payload {
        Payload { fields: Some(fields), calls: Vec::new() }
    }

    pub fn field(mut self, name: &str, value: Value) -> Payload {
        self.fields.get_or_insert_with(Vec::new).push((Rc::from(name), Field::Value(value)));
        self
    }

    pub fn thing(mut self, name: &str, thing: Option<ThingId>) -> Payload {
        self.fields.get_or_insert_with(Vec::new).push((Rc::from(name), Field::Thing(thing)));
        self
    }

    pub fn call(mut self, name: &str, call: PayloadCall) -> Payload {
        self.fields.get_or_insert_with(Vec::new);
        self.calls.push((Rc::from(name), call));
        self
    }

    /// A plain field's value, for tests and adapters.
    pub fn get(&self, name: &str) -> Option<&Field> {
        self.fields.as_ref()?.iter().find(|(n, _)| &**n == name).map(|(_, f)| f)
    }
}

/// What a dispatch did (06 §4.6, §9.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Outcome {
    /// `prevent` ran: the event's built-ins are cancelled.
    pub prevented: bool,
    /// `stop` ran.
    pub stopped: bool,
    /// A matching key ran an action, or `prevent` ran.
    pub consumed: bool,
}

/// An ontology event a built-in queued, once the emit queue dispatched it
/// (06 §4.8 item 2): the engine runs its built-ins unless it was
/// prevented.
#[derive(Debug, Clone, PartialEq)]
pub struct QueuedEvent {
    pub target: ThingId,
    pub event: Event,
    pub payload: Payload,
    pub outcome: Outcome,
}

/// The kind of a task (07 §3.1) and whether it is a gesture chain (§3.6).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskKind {
    Input { activation: bool },
    FollowUp { activation: bool },
    Layout,
    Environment,
}

/// The shell effects of a task, in commit order (07 §4.2).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Effects {
    /// Shell requests in commit order (09 §5.2).
    pub requests: Vec<desen_frame::Request>,
    pub focus: Vec<crate::runtime::FocusRequest>,
}

/// The running package's side of the engine.
pub trait Program: Scene {
    fn uses_media(&self) -> bool {
        false
    }
    fn bind_media_frame_ids(&mut self, _ids: &crate::paint::FrameIds) {}
    /// Native readouts are not assignable schema leaves.
    fn input_validation(&mut self, _geometry: &Geometry<'_>, _thing: ThingId) -> Option<(bool, bool)> {
        None
    }

    fn semantic_journal_accountant(&self) -> Option<Rc<dyn Fn(usize, usize)>> {
        None
    }

    fn account_semantics(&mut self, _least: usize, _most: usize) {}

    fn uses_announcements(&self) -> bool {
        false
    }
    fn set_announcement_sink(&mut self, _sink: Rc<dyn Fn(Vec<desen_frame::Announcement>)>) {}

    /// Nearest actual ancestor-or-self each copy, including dormant copies.
    fn semantics_set(&self, _thing: ThingId) -> Option<(usize, usize)> {
        None
    }

    fn begin_motion_frame(&mut self) {}
    fn motion_frame(&mut self, _geometry: &Geometry<'_>, _time: f64) -> bool {
        false
    }
    fn motion_schedule(&self) -> (bool, Option<f64>) {
        (false, None)
    }

    /// Source values captured at actual committed scope closure, consumed once.
    fn take_closed_focus_scopes(&mut self) -> Vec<crate::interaction::focus::ClosedScope<ThingId>> {
        Vec::new()
    }

    fn source_sites(&mut self, _geometry: &Geometry<'_>) -> Vec<crate::runtime::library_live::SourceSite> {
        Vec::new()
    }
    fn reload_state(&self) -> Result<crate::runtime::ReloadState, Vec<crate::diag::Diagnostic>> {
        Err(vec![crate::diag::Diagnostic::new("R7403", "This program has no native reload state.")])
    }
    fn child_seed(&mut self) -> Option<u64> {
        None
    }
    fn source_system(&mut self, _allow: bool) {}
    fn forward_source_request(
        &mut self,
        _owner: crate::runtime::library_live::SourceOwner,
        _request: desen_frame::Request,
    ) -> Result<Option<desen_frame::Request>, desen_frame::DataPart> {
        Err(crate::runtime::forwarded_system::denied("This program has no system request ledger."))
    }
    fn source_reply_route(
        &mut self,
        _parent: u64,
        _terminal: bool,
    ) -> Option<crate::runtime::forwarded_system::ForwardRoute> {
        None
    }
    fn cancel_source_request(
        &mut self,
        _owner: crate::runtime::library_live::SourceOwner,
        _child: u64,
    ) -> Option<desen_frame::Request> {
        None
    }
    fn retire_source_requests(
        &mut self,
        _owner: crate::runtime::library_live::SourceOwner,
    ) -> Vec<(u64, u64)> {
        Vec::new()
    }
    fn retire_source_media(
        &mut self,
        _owner: crate::runtime::library_live::SourceOwner,
    ) -> Vec<desen_frame::Request> {
        Vec::new()
    }
    fn source_modes(&mut self, _modes: crate::value::Record) {}
    fn source_samples(&mut self, _options: crate::runtime::SampleOptions) {}
    fn sample_configuration_pending(&self) -> bool {
        false
    }
    fn sample_configuration(&mut self, _geometry: &Geometry<'_>, _time: f64) -> Effects {
        Effects::default()
    }
    fn take_source_notifications(&mut self) -> Vec<crate::runtime::SourceNotification> {
        Vec::new()
    }
    fn source_options(
        &mut self,
        _geometry: &Geometry<'_>,
        _parameters: crate::value::Record,
        _modes: crate::value::Record,
        _time: f64,
    ) -> Effects {
        Effects::default()
    }

    /// Eligible deferred data maintenance still needs a task/frame.
    fn data_pending(&self) -> bool {
        false
    }
    fn begin_data_frame(&mut self) {}
    fn end_data_frame(&mut self) {}
    fn data_frame_due(&self) -> Option<f64> {
        None
    }
    fn data_due(&self) -> Option<f64> {
        None
    }
    fn data_animating(&self) -> bool {
        false
    }
    fn data_tasks(&mut self, _geometry: &Geometry<'_>, _time: f64) -> Effects {
        Effects::default()
    }
    fn data_frame(&mut self, _geometry: &Geometry<'_>, _time: f64) -> Effects {
        Effects::default()
    }

    #[cfg(test)]
    fn oracle_evict_caches(&mut self) {}

    #[cfg(test)]
    fn oracle_materialize_declarations(&mut self) {}

    /// Existing semantic source cells, without evaluating or retaining values.
    #[cfg(test)]
    fn oracle_observation_with_aliases<'a>(
        &'a self,
        _aliases: &crate::runtime::oracle::OracleAliases<'a>,
    ) -> Option<crate::runtime::OracleObservation> {
        self.oracle_observation()
    }

    #[cfg(test)]
    fn oracle_observation_with_input<'a>(
        &'a self,
        aliases: &crate::runtime::oracle::OracleAliases<'a>,
        values: &[&'a Value],
        focus: &[&'a crate::runtime::FocusRequest],
    ) -> (
        Option<crate::runtime::OracleObservation>,
        Vec<crate::runtime::OracleValue>,
        Vec<crate::runtime::OracleValue>,
    ) {
        assert!(
            values.is_empty() && focus.is_empty(),
            "native held input requires an actual Runtime observation authority"
        );
        (self.oracle_observation_with_aliases(aliases), Vec::new(), Vec::new())
    }
    #[cfg(test)]
    fn oracle_identity(&self, _thing: ThingId) -> Option<String> {
        None
    }

    #[cfg(test)]
    fn oracle_observation(&self) -> Option<crate::runtime::OracleObservation> {
        None
    }

    /// Reactive clock timers present before this frame's tasks.
    fn clock_timers(&mut self) -> Vec<crate::runtime::ClockTimer> {
        Vec::new()
    }

    fn clock_task(
        &mut self,
        _geometry: &Geometry<'_>,
        _timers: &[crate::runtime::ClockTimer],
        _time: f64,
    ) -> Effects {
        Effects::default()
    }

    fn action_timers(&mut self, _time: f64) -> Vec<crate::runtime::ActionTimer> {
        Vec::new()
    }

    fn action_timer_task(
        &mut self,
        _geometry: &Geometry<'_>,
        _timer: crate::runtime::ActionTimer,
    ) -> Effects {
        Effects::default()
    }

    fn clock_due(&mut self) -> Option<f64> {
        None
    }

    /// Files carried by this input, owned by the running world's grant ledger.
    fn input_files(&mut self, files: &[desen_frame::File]) -> crate::eval::EvalResult<Value> {
        if files.is_empty() {
            Ok(Value::list(Vec::new()))
        } else {
            Err(crate::eval::EvalError::new("R7303", "This program has no shell file ledger."))
        }
    }

    /// Actual M2 transferable data joins the same monotonic request ledger.
    fn drag_offer(
        &mut self,
        _payload: &Value,
        _input: u64,
        _pointer: u64,
        _effect: desen_frame::DragEffect,
    ) -> crate::eval::EvalResult<Option<desen_frame::DragOffer>> {
        Ok(None)
    }
    /// Refreshes only a pending native offer's image on the same captured value.
    fn refresh_drag_offer(
        &mut self,
        _id: u64,
        _payload: &Value,
        _input: u64,
        _pointer: u64,
        _effect: desen_frame::DragEffect,
    ) -> crate::eval::EvalResult<Option<desen_frame::DragOffer>> {
        Ok(None)
    }
    fn close_drag_offer(&mut self, _id: u64) {}

    /// Package-owned data matching the shell's current clipboard text.
    fn clipboard_payload(&self, _pasted: Option<&str>) -> Value {
        Value::None
    }

    fn focus_failed(&mut self, _request: &crate::runtime::FocusRequest) {}

    fn resolve_focus(
        &mut self,
        _geometry: &Geometry<'_>,
        _request: &crate::runtime::FocusRequest,
    ) -> Option<ThingId> {
        None
    }
    /// The launch task (07 §11): environment, seed, storage snapshot and
    /// the entry screen's mount.
    fn launch(&mut self, geometry: &Geometry<'_>, launch: &Launch, t: f64) -> Effects;

    /// A non-HTTP reply, with handle updates and terminal subscriptions.
    fn data(
        &mut self,
        _geometry: &Geometry<'_>,
        _reply: &desen_frame::message::DataReply,
        _t: f64,
    ) -> Effects {
        Effects::default()
    }

    /// An HTTP reply part, with typed action handle updates.
    fn response(&mut self, _geometry: &Geometry<'_>, _reply: &desen_frame::Response, _t: f64) -> Effects {
        Effects::default()
    }

    /// The initial transaction of an environment task (07 §12 item 2) in
    /// the open `Environment` task: writes the fields an `environment`
    /// message changed and runs `lifecycle.suspend` when suspension
    /// changed. The engine ends the task with `end_task`.
    fn environment(&mut self, geometry: &Geometry<'_>, update: &EnvironmentUpdate);

    /// Opens a task.
    fn begin_task(&mut self, geometry: &Geometry<'_>, kind: TaskKind, t: f64);

    /// Dispatches an event at a thing in the open task: capture and
    /// bubble phases (06 §4.4). Built-ins and the emit queue come after.
    fn dispatch(
        &mut self,
        geometry: &Geometry<'_>,
        target: ThingId,
        event: &Event,
        payload: &Payload,
    ) -> Outcome;

    /// A native scope boundary separates propagation without replacing
    /// the host's key matching or savepoint implementation.
    fn dispatch_phase(
        &mut self,
        geometry: &Geometry<'_>,
        target: ThingId,
        event: &Event,
        payload: &Payload,
        phase: crate::runtime::DispatchPhase,
        typing: Option<bool>,
    ) -> Outcome {
        match phase {
            crate::runtime::DispatchPhase::Capture => Outcome::default(),
            _ => {
                if let Some(typing) = typing {
                    self.dispatch_keyboard(geometry, target, event, payload, typing)
                } else {
                    self.dispatch(geometry, target, event, payload)
                }
            }
        }
    }

    /// Key and shortcut handlers share one dispatch (06 §6.3 item 5).
    fn dispatch_keyboard(
        &mut self,
        geometry: &Geometry<'_>,
        target: ThingId,
        event: &Event,
        payload: &Payload,
        _typing: bool,
    ) -> Outcome {
        self.dispatch(geometry, target, event, payload)
    }

    /// The real input boundary used by general state history (04 §4.3).
    fn history_input(&mut self, _input: HistoryInput<ThingId>) {}

    /// Marks only the layout sync prefix as writes caused by prior input.
    fn history_sync(&mut self, _active: bool) {}

    /// The initial layout has converged; subsequent writes are authored.
    fn history_layout_complete(&mut self) {}

    /// Release one reload after native initial geometry settles or R7205.
    fn reload_layout_complete(&mut self) {}

    /// Runs `lifecycle.layout` after layout feedback has converged.
    fn layout_completed(&mut self, _geometry: &Geometry<'_>) {}

    /// Runs the last pass's disappear/appear events in the layout task.
    fn layout_visibility(&mut self, _geometry: &Geometry<'_>) {}

    /// A new live mount has not received its first layout completion.
    fn layout_completion_pending(&self) -> bool {
        false
    }

    /// Restores the nearest eligible history stack in the key chain.
    fn history_key(&mut self, _geometry: &Geometry<'_>, _target: ThingId, _command: HistoryCommand) -> bool {
        false
    }

    /// Whether a bind resolves to a local state tracked by history (I7).
    fn history_bound(&mut self, _geometry: &Geometry<'_>, _thing: ThingId, _leaf: Leaf) -> bool {
        false
    }

    /// Queues an ontology event a built-in raises at a thing: `input.commit`
    /// (06 §9.3 items 2–3) or a clipboard command (§6.6 step 10). It joins
    /// the emit queue behind the events already in it, one level deeper
    /// than the dispatch whose built-ins queue it, or at 1 outside a
    /// dispatch (§4.8 item 2). `ended`: the commit of a session that ended
    /// because the input became disabled or invisible, whose keys still
    /// run (§4.11 item 7, §9.3 item 5).
    fn enqueue(
        &mut self,
        geometry: &Geometry<'_>,
        target: ThingId,
        event: &Event,
        payload: &Payload,
        ended: bool,
    );

    /// Dispatches the emit queue, first in first out (06 §4.8), until it is
    /// empty (`None`) or it dispatched an ontology event a built-in queued,
    /// which it returns: the engine runs that event's built-ins unless it
    /// was prevented, then calls `drain_emits` again.
    fn drain_emits(&mut self, geometry: &Geometry<'_>) -> Option<QueuedEvent>;

    /// Settles the open task (maintenance, watchers) and returns its
    /// effects (07 §3.2).
    fn end_task(&mut self, geometry: &Geometry<'_>) -> Effects;

    fn deep_link(&mut self, _geometry: &Geometry<'_>, _url: &str) -> bool {
        false
    }
    fn navigate_back(&mut self, _geometry: &Geometry<'_>) -> bool {
        false
    }

    /// The current destination's Back event target, including a destination
    /// mounted by an earlier task before this frame's layout phase.
    fn navigation_target(&self, focused: Option<ThingId>) -> Option<ThingId> {
        focused
    }

    fn history_back(&mut self, _geometry: &Geometry<'_>, _url: &str) -> bool {
        false
    }

    fn mounted(&self, _thing: ThingId) -> Option<bool> {
        None
    }

    /// Sets `responsive.input.modality` before an input's dispatch (06
    /// §7.7), without running handlers.
    fn set_modality(&mut self, geometry: &Geometry<'_>, modality: Modality, t: f64) -> Effects;

    /// A built-in's write to a bind leaf (schema/00 §9.2): to the line's
    /// lvalue when two-way, to the engine-held value when unset, nowhere
    /// when one-way. Returns whether a value changed.
    fn write_bind(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf, value: Value) -> bool;

    /// The native M3 anchor of this mounted selection scope.
    fn selection_anchor(&self, _scope: ThingId) -> Option<ThingId> {
        None
    }
    fn set_selection_anchor(&mut self, _scope: ThingId, _anchor: Option<ThingId>) {}

    /// Runtime diagnostics since the last call, in order.
    fn take_diagnostics(&mut self) -> Vec<Diagnostic>;

    /// The runtime identity of a thing (08 §6.2), which also names its
    /// semantics node (09 §5.9); a program without identities answers
    /// `None`.
    fn identity(&self, _thing: ThingId) -> Option<Rc<str>> {
        None
    }

    /// Whether a thing has a handler for the ontology event `path`, with
    /// any filter arguments; a program without handlers answers `false`.
    fn handles(&self, _thing: ThingId, _path: &str) -> bool {
        false
    }

    /// The value `$name` has as seen from a thing's own lines (05 §6.1); a
    /// program without state answers `None`.
    fn state(&mut self, _geometry: &Geometry<'_>, _thing: ThingId, _name: &str) -> Option<Value> {
        None
    }

    /// Explicit inspector access; a program without a runtime owns no source.
    fn source_fields(
        &mut self,
        _geometry: &Geometry<'_>,
        _source: &crate::value::SourceRef,
    ) -> crate::eval::env::EvalResult<Value> {
        Err(crate::eval::env::EvalError::new("R7006", "This program owns no source capability."))
    }
}

/// A scene without behavior: no handlers run, no state changes, nothing is
/// stored. It lets the engine draw a scene alone, as headless drawing
/// tests do.
pub struct Inert<S>(pub S);

impl<S: Scene> Scene for Inert<S> {
    fn thing_id(&self, thing: crate::value::ThingRef) -> Option<ThingId> {
        self.0.thing_id(thing)
    }

    fn things(&mut self, out: &mut Vec<SceneThing>) {
        self.0.things(out);
    }

    fn leaf(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> Value {
        self.0.leaf(geometry, thing, leaf)
    }

    fn selected(&mut self, geometry: &Geometry<'_>, thing: ThingId) -> bool {
        self.0.selected(geometry, thing)
    }

    fn physical_in_motion(&self, thing: ThingId) -> bool {
        self.0.physical_in_motion(thing)
    }

    fn transform_in_motion(&self, thing: ThingId) -> bool {
        self.0.transform_in_motion(thing)
    }

    fn set_readout(&mut self, geometry: &Geometry<'_>, thing: ThingId, path: &str, value: Value) -> bool {
        self.0.set_readout(geometry, thing, path, value)
    }

    fn layout_changed(&mut self, geometry: &Geometry<'_>) -> bool {
        self.0.layout_changed(geometry)
    }

    fn version(&self) -> Option<u64> {
        self.0.version()
    }

    fn read_tracker(&self) -> Option<Rc<()>> {
        self.0.read_tracker()
    }

    fn unchanged(&self, thing: ThingId) -> bool {
        self.0.unchanged(thing)
    }

    fn mark(&self) -> Option<u64> {
        self.0.mark()
    }

    fn structure_unchanged_since(&self, mark: u64) -> bool {
        self.0.structure_unchanged_since(mark)
    }

    fn unchanged_since(&self, thing: ThingId, mark: u64) -> bool {
        self.0.unchanged_since(thing, mark)
    }

    fn unchanged_leaves_since(&self, thing: ThingId, leaves: &[Leaf], mark: u64) -> bool {
        self.0.unchanged_leaves_since(thing, leaves, mark)
    }

    fn resolve_read_leaves(
        &mut self,
        thing: ThingId,
        leaves: &[Leaf],
    ) -> Option<crate::runtime::ResolvedReads> {
        self.0.resolve_read_leaves(thing, leaves)
    }

    fn take_touched(&mut self, reports: &super::scene::Reports, out: &mut Vec<ThingId>) -> Option<Rc<()>> {
        self.0.take_touched(reports, out)
    }

    fn resolved_reads_unchanged_since(
        &self,
        thing: ThingId,
        reads: &crate::runtime::ResolvedReads,
        mark: u64,
    ) -> bool {
        self.0.resolved_reads_unchanged_since(thing, reads, mark)
    }

    fn assigned(&self, thing: ThingId, prefix: &str) -> Option<Vec<Leaf>> {
        self.0.assigned(thing, prefix)
    }

    fn retain_read_leaves(&self, thing: ThingId, leaves: &mut Vec<Leaf>) {
        self.0.retain_read_leaves(thing, leaves);
    }

    fn bind_source(&mut self, geometry: &Geometry<'_>, thing: ThingId, leaf: Leaf) -> BindSource {
        self.0.bind_source(geometry, thing, leaf)
    }
}

impl<S: Scene> Program for Inert<S> {
    fn launch(&mut self, _geometry: &Geometry<'_>, _launch: &Launch, _t: f64) -> Effects {
        Effects::default()
    }

    fn environment(&mut self, _geometry: &Geometry<'_>, _update: &EnvironmentUpdate) {}

    fn begin_task(&mut self, _geometry: &Geometry<'_>, _kind: TaskKind, _t: f64) {}

    fn dispatch(
        &mut self,
        _geometry: &Geometry<'_>,
        _target: ThingId,
        _event: &Event,
        _payload: &Payload,
    ) -> Outcome {
        Outcome::default()
    }

    fn enqueue(
        &mut self,
        _geometry: &Geometry<'_>,
        _target: ThingId,
        _event: &Event,
        _payload: &Payload,
        _ended: bool,
    ) {
    }

    fn drain_emits(&mut self, _geometry: &Geometry<'_>) -> Option<QueuedEvent> {
        None
    }

    fn end_task(&mut self, _geometry: &Geometry<'_>) -> Effects {
        Effects::default()
    }

    fn set_modality(&mut self, _geometry: &Geometry<'_>, _modality: Modality, _t: f64) -> Effects {
        Effects::default()
    }

    fn write_bind(&mut self, _geometry: &Geometry<'_>, _thing: ThingId, _leaf: Leaf, _value: Value) -> bool {
        false
    }

    fn take_diagnostics(&mut self) -> Vec<Diagnostic> {
        Vec::new()
    }
}
