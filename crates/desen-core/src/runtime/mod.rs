//! The running package (spec 07): the thing tree, state, reactivity, tasks,
//! actions, events, watchers and persistence of one package version.
//!
//! Layout, paint, input routing and the shell's message loop are the engine
//! stage's; it drives this runtime through the API below.
//!
//! # Guide for the engine stage
//!
//! - **Create and launch.** `Runtime::new(&package)` lowers a checked
//!   package; `launch(host, LaunchOptions { seed, time, environment,
//!   storage })` runs the launch task (07 §11): environment readouts, the
//!   `uid()` seed, the storage snapshot, and one maintenance that mounts
//!   the entry screen.
//! - **Input tasks.** `begin_task(TaskKind::Input { activation }, t)`, then
//!   `dispatch(host, target, &event, &payload)` runs the capture and bubble
//!   phases and returns a `DispatchOutcome`; unless it was `prevented`, the
//!   engine runs the event's built-ins (writing bind leaves with
//!   `builtin_write` and readouts with `set_readout`, and queueing the
//!   ontology events they raise, `input.commit` and the clipboard
//!   commands, with `enqueue`); then `drain_emits` dispatches the queue
//!   (06 §4.4–§4.8) and `end_task` settles the task (maintenance, watcher
//!   rounds) and returns its effects. Follow-up tasks (a click after a
//!   release, 07 §3.3) are the same sequence with `TaskKind::FollowUp`.
//!   `dispatch_event` does the whole sequence for an event without
//!   built-ins.
//! - **The queue.** Custom events and queued ontology events share one
//!   queue, first in first out, and EMIT_DEPTH (06 §4.8). `drain_emits`
//!   stops after each queued ontology event it dispatched and returns it
//!   as a `QueuedEvent`: the engine runs that event's built-ins unless it
//!   was prevented (an `enqueue` in them is one level deeper) and calls
//!   `drain_emits` again until it returns `None`.
//! - **Reading the tree.** `things()` lists mounted things in tree
//!   pre-order with their parent, identity and definition; `leaf` and
//!   `effective` read any leaf of a thing (resolved or effective,
//!   schema/00 §10.2). Reads are reactive and cached; they may report
//!   runtime diagnostics. `leaves_unchanged_since` says whether a thing's
//!   leaves still read what they read at a `mark`, `assigned` which leaves
//!   its lines can set and `handles` whether it has a handler for an
//!   event.
//! - **Readouts.** Per-thing readouts that the engine maintains (hovered,
//!   pressed, focused, text-editing, scroll offset…) are written with
//!   `set_readout`; unset readouts read their schema default. Parameterized
//!   readouts (`geometry.space.bounds(s)`, `geometry.space.convert(p, a,
//!   b)`) and payload positions go to `Host::readout_call`; after a layout
//!   pass that changed geometry call `mark_layout_changed`, so every value
//!   that read geometry recomputes (07 §7.2 item 4).
//!   `mark_readout_changed` tracks a parameterized readout's live source
//!   independently of layout (for example pointer coordinates, 07 §5.1).
//! - **Pointer order.** For a press that takes focus from an input, the
//!   engine dispatches `input.commit` and drains its emits in the same task
//!   before the press (06 §9.3 item 4); every other commit is queued
//!   (items 2–3). `dispatch_to_disabled` and `enqueue_to_disabled` deliver
//!   the commit of an input whose session ended because it became
//!   disabled.
//! - **Environment tasks.** `environment_task` runs one whole (07 §12).
//!   An engine that ends it itself, after its own built-ins, opens it with
//!   `begin_task(TaskKind::Environment)`, runs `environment_writes`, then
//!   `drain_emits` and `end_task`.
//! - **Layout tasks.** `mark_layout_changed` and `has_pending_work` say
//!   whether a layout task should run (07 §7.3); it is `begin_task(Layout)`,
//!   the engine's sync step and effects, then `end_task`.
//! - **Output.** `take_diagnostics` drains runtime diagnostics (R codes
//!   with runtime identities, 10 §5); task results carry effects such as
//!   `storage-write` (09 §5.5); `store()` is the persistence store.
//!
//! Not in this runtime yet: the actions `scroll`, overlay `open`,
//! `close`, deferred `copy`, `reload` and the remaining system invokes
//! and deferred-action timers (`after`, `every`, `debounce`);
//! data sources; dependencies; overlay layers and non-instant navigation
//! transitions. `Runtime::new` refuses a package whose code uses one of
//! these constructs or a function the evaluator does not carry
//! (`CompileError::Unimplemented`), so none of them runs.

pub mod globals;
pub mod persist;

mod accessibility;
mod actions;
mod authorization;
mod canvas;
pub(crate) mod clocks;
mod dispatch;
mod evaluate;
mod focus_closure;
pub mod forwarded_system;
mod history;
pub(crate) mod library;
pub mod library_assets;
pub mod library_instance;
pub mod library_live;
pub(crate) mod library_program;
pub(crate) mod library_sources;
mod media;
pub use samples::{SampleInvocation, SourceNotification, SourceRequest};

/// The existing native embedding/canvas depth bound (07 §16).
pub const EMBED_DEPTH: usize = 4;
mod mount;
mod names;
pub mod native_values;
mod navigation;
mod optimistic;
mod pagination;
mod presentation;
mod props;
mod selection;
mod window_range;
pub(crate) use presentation::frame::{
    Context as FrameContext, Environment as FrameEnvironment, Rect as PaintedFrame,
};
mod read_reports;
mod reload;
pub(crate) mod requests;
mod samples;
mod scope;
mod source_snapshot;
pub use reload::ReloadState;
mod sources;
pub use samples::SampleOptions;
mod task;
mod transaction;
mod watch;
mod world;

#[cfg(test)]
pub(crate) mod oracle;
#[cfg(test)]
pub use oracle::{OracleAliases, OracleObservation, OracleValue};

#[cfg(test)]
thread_local! {
    static FIXED_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static DISCARDED_READS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static READ_SLOT_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static RESOLVED_CHECKS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static INFO_BUILDS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

use crate::leaf;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::rc::{Rc, Weak};

use desen_frame::message::{EnvironmentUpdate, EnvironmentValues};

use crate::base::rng::SplitMix64;
use crate::compile::{CompileError, DefId, Program};
use crate::diag::Diagnostic;
use crate::eval::{EvalError, EvalResult};
use crate::schema::Leaf;
use crate::syntax::document::Package;
use crate::value::{Record, ThingRef, Value};

pub use clocks::{ActionTimer, ClockTimer};
pub use dispatch::{DispatchOutcome, DispatchPhase, Event, QueuedEvent};
pub use history::HistoryInput;
pub use mount::THING_DEPTH;
pub use source_snapshot::{SourceIdentity, SourcePayload, SourceSnapshot, SourceSnapshotError};
pub use task::TaskResult;
pub use world::{Effect, FocusRequest, LayerKind, Payload, PayloadCall, TaskKind};

pub(crate) use props::Range;
use scope::Cx;
use world::{Flags, G, Site, World};

/// What the runtime needs from the engine stage while it evaluates.
pub trait Host {
    /// A positional payload point in viewport px, mapped by the physical
    /// frame. The default preserves hosts that expose only settled readouts.
    fn payload_point(
        &mut self,
        _thing: ThingRef,
        _point: (f64, f64),
        _space: &Value,
    ) -> Option<EvalResult<Value>> {
        None
    }

    /// A positional payload vector in viewport px, transformed with the
    /// linear part of the painted geometry (06 §4.2). Hosts without a
    /// vector mapping use the point readout fallback.
    fn payload_vector(
        &mut self,
        _thing: ThingRef,
        _vector: (f64, f64),
        _space: &Value,
    ) -> Option<EvalResult<Value>> {
        None
    }

    /// A parameterized readout of a thing (`geometry.space.bounds`,
    /// `geometry.space.convert`, …) from the last layout. `None` when the
    /// engine has nothing to report: the readout then gives its schema
    /// default, and `convert` its value unchanged (schema/00 §10.5).
    /// `parents` names the parents of mounted things, for one the engine
    /// has not laid out or listed yet (schema/00 §10.7).
    fn readout_call(
        &mut self,
        thing: ThingRef,
        path: &str,
        args: &[Value],
        parents: &Parents<'_>,
    ) -> Option<EvalResult<Value>>;
}

/// The parents of the mounted things, as the runtime holds them.
pub struct Parents<'a>(&'a World);

impl Parents<'_> {
    /// The parent of a mounted thing; `None` for a root or a thing that is
    /// not mounted.
    pub fn parent(&self, thing: ThingRef) -> Option<ThingRef> {
        self.0.thing(thing).and_then(|t| t.parent)
    }
}

/// A host without layout: every readout call gives its default.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoHost;

impl Host for NoHost {
    fn readout_call(
        &mut self,
        _thing: ThingRef,
        _path: &str,
        _args: &[Value],
        _parents: &Parents<'_>,
    ) -> Option<EvalResult<Value>> {
        None
    }
}

/// The `launch` message's values (07 §11, 09 §4.3).
#[derive(Debug, Clone)]
pub struct LaunchOptions {
    pub seed: u64,
    /// The message's `t`, epoch ms.
    pub time: f64,
    pub environment: EnvironmentValues,
    /// The storage snapshot: address → blob.
    pub storage: Vec<([u8; 32], Vec<u8>)>,
    pub deep_link: Option<String>,
}

impl LaunchOptions {
    /// A headless launch: the default environment and no storage.
    pub fn headless(seed: u64, time: f64) -> LaunchOptions {
        LaunchOptions {
            seed,
            time,
            environment: globals::default_environment(),
            storage: Vec::new(),
            deep_link: None,
        }
    }
}

/// A mounted thing, as the engine stage sees it.
#[derive(Debug, Clone, PartialEq)]
pub struct ThingInfo {
    pub thing: ThingRef,
    pub parent: Option<ThingRef>,
    /// The runtime identity (08 §6.2).
    pub identity: Rc<str>,
    /// The thing's name (`identity.name`).
    pub name: Rc<str>,
    /// The template name for an instance root.
    pub template: Option<Rc<str>>,
    /// The package-relative file its definition is written in.
    pub file: Rc<str>,
    /// The running package's mount order number (07 §8.3).
    pub mount_seq: u64,
}

/// A mounted thing as a scene lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ListedThing {
    pub thing: ThingRef,
    pub parent: Option<ThingRef>,
    pub def: DefId,
    /// The running package's mount order number (07 §8.3).
    pub mount_seq: u64,
    /// Whether it is a copy of a `structure.each`.
    pub copy: bool,
}

/// Where a bind leaf's value comes from (schema/00 §9.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BindSource {
    /// No line: the engine holds the value.
    Uncontrolled,
    /// A line whose value is an lvalue: built-in changes write it.
    TwoWay,
    /// Any other expression: built-in changes are dropped (held) or kept
    /// only by the engine (edge).
    OneWay,
}

/// The actual scroller and its settled world-space window. A viewport
/// fallback has no scroller reference and its real origin is (0, 0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaginationMeasurement {
    pub scroller: Option<ThingRef>,
    pub offset: crate::layout::Point,
    pub size: crate::layout::Size,
}

/// A source selected by a static declaration name in its lexical scope.
pub struct PaginationRequest<'a> {
    pub owner: ThingRef,
    pub name: &'a str,
    pub start: bool,
    pub measurement: PaginationMeasurement,
}

/// Already resolved consumer dependencies, bound to one runtime and mounting.
/// Nodes retain their graph generations, so removing them invalidates the read.
#[derive(Debug, Clone)]
pub struct ResolvedReads {
    owner: Rc<()>,
    thing: ThingRef,
    presence: Option<crate::reactive::NodeId>,
    nodes: Vec<crate::reactive::NodeId>,
}

impl ResolvedReads {
    pub(crate) fn retained_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        let Self { owner, thing: _, presence: _, nodes } = self;
        nodes.capacity() * std::mem::size_of::<crate::reactive::NodeId>()
            + count
                .shared(
                    Rc::as_ptr(owner) as usize,
                    Rc::strong_count(owner),
                    2 * std::mem::size_of::<usize>(),
                    seen,
                )
                .unwrap_or(0)
    }
}

/// The touched reports (`Scene::take_touched`) of one retainer of
/// resolved reads (`Scene::resolve_read_leaves`). The runtime holds only a weak
/// handle to it, so a dropped retainer leaves nothing behind.
#[derive(Debug, Default)]
pub struct Reports(Rc<RefCell<Places>>);

impl Reports {
    pub(crate) fn retained_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        use std::mem::size_of;
        let Self(report) = self;
        let Some(header) = count.shared(
            Rc::as_ptr(report) as usize,
            Rc::strong_count(report),
            2 * size_of::<usize>() + size_of::<RefCell<Places>>(),
            seen,
        ) else {
            return 0;
        };
        let Places { list, bits, .. } = &*report.borrow();
        header + list.capacity() * size_of::<u32>() + bits.capacity() * size_of::<u64>()
    }

    pub fn new() -> Reports {
        Reports::default()
    }

    /// The handle a scene keeps.
    pub fn downgrade(&self) -> Weak<RefCell<Places>> {
        Rc::downgrade(&self.0)
    }

    /// Whether `handle` is this retainer's.
    pub fn is(&self, handle: &Rc<RefCell<Places>>) -> bool {
        Rc::ptr_eq(&self.0, handle)
    }

    pub fn take(&self) -> Vec<u32> {
        self.0.borrow_mut().take()
    }
}

#[cfg(test)]
pub(crate) fn assert_read_buffer_byte_bounds() {
    use crate::base::bytes::Count;
    use crate::base::hash::WordSet;
    use desen_counting_allocator::held;
    for len in [0_usize, 1, 32, 256] {
        let mut graph = G::with_same(Value::same);
        let ids: Vec<_> = (0..len).map(|_| graph.cell(Value::None)).collect();
        let before = held();
        let report = Reports::new();
        for index in 0..len {
            report.0.borrow_mut().insert(index as u32);
        }
        let alias = Reports(report.0.clone());
        let resolved = ResolvedReads {
            owner: Rc::new(()),
            thing: ThingRef { index: 0, generation: 0 },
            presence: ids.first().copied(),
            nodes: ids.clone(),
        };
        let resolved_alias = resolved.clone();
        let allocated = usize::try_from(held() - before).unwrap();
        let bytes = |count| {
            let mut seen = WordSet::default();
            report.retained_heap_bytes(count, &mut seen)
                + alias.retained_heap_bytes(count, &mut seen)
                + resolved.retained_heap_bytes(count, &mut seen)
                + resolved_alias.retained_heap_bytes(count, &mut seen)
        };
        let least = bytes(Count::Least);
        let most = bytes(Count::Most);
        assert!(least <= allocated && allocated <= most, "{len}: {least} <= {allocated} <= {most}");
        drop((resolved, resolved_alias, report, alias));
        assert_eq!(held(), before, "the native read fixture leaked");
    }
}

/// Places of things (`ThingRef::index`), each once.
#[derive(Debug, Default)]
pub struct Places {
    list: Vec<u32>,
    bits: Vec<u64>,
    #[cfg(test)]
    oracle_cache_only: bool,
}

impl Places {
    #[cfg(test)]
    fn insert_cache_hint(&mut self, place: u32) {
        let only_cache = self.list.is_empty() || self.oracle_cache_only;
        self.insert(place);
        self.oracle_cache_only = only_cache;
    }

    pub fn insert(&mut self, place: u32) {
        #[cfg(test)]
        {
            self.oracle_cache_only = false;
        }
        let word = place as usize / 64;
        if self.bits.len() <= word {
            self.bits.resize(word + 1, 0);
        }
        let bit = 1 << (place % 64);
        if self.bits[word] & bit == 0 {
            self.bits[word] |= bit;
            self.list.push(place);
        }
    }

    pub fn take(&mut self) -> Vec<u32> {
        #[cfg(test)]
        {
            self.oracle_cache_only = false;
        }
        for &place in &self.list {
            if let Some(word) = self.bits.get_mut(place as usize / 64) {
                *word &= !(1 << (place % 64));
            }
        }
        std::mem::take(&mut self.list)
    }
}

/// A running package.
pub struct Runtime {
    g: G,
    w: World,
    /// Mounts present at the last settled layout broadcast.
    layout_notified_mount_seq: u64,
    layout_listeners: [bool; 3],
    update_enabled: bool,
}

impl Runtime {
    pub(crate) fn restore_exit(
        &mut self,
        host: &mut dyn Host,
        thing: ThingRef,
        from: Vec<(Leaf, Value)>,
        exit: &crate::motion::exit::Exit,
    ) {
        let mut cx = Self::cx(&mut self.w, host);
        presentation::transition::restore(&mut cx, &mut self.g, thing, from, exit);
    }
    pub(crate) fn motion_error(&mut self, code: &'static str, message: &str) {
        self.w.report(code, message.to_string(), None);
    }

    /// Lowers a package that passed `check` into a runtime ready to launch.
    pub fn new(package: &Package) -> Result<Runtime, CompileError> {
        let program = library_program::acquire(package, &[], None, None, || Program::new(package))?;
        let mut runtime = Runtime::with_program(program);
        // An engine fits the drawings it keeps to what its own results hold
        // alone, among the rest of its memory.
        runtime.g.track_sole();
        runtime.set_bindings(package, None);
        Ok(runtime)
    }

    pub(crate) fn with_dependencies(
        package: &Package,
        dependencies: &[(String, Package)],
        context: &crate::check::Context,
        source_hash: crate::base::sha256::Digest,
    ) -> Result<Runtime, CompileError> {
        let program = library_program::acquire(package, dependencies, Some(source_hash), None, || {
            Program::with_dependencies(package, dependencies, context)
        })?;
        let mut runtime = Runtime::with_program(program);
        runtime.g.track_sole();
        runtime.set_bindings(package, None);
        Ok(runtime)
    }

    pub(crate) fn with_source_entry(
        package: &Package,
        dependencies: &[(String, Package)],
        context: &crate::check::Context,
        hash: crate::base::sha256::Digest,
        entry: Option<&str>,
        arguments: Record,
    ) -> Result<Self, CompileError> {
        let program = library_program::acquire(package, dependencies, Some(hash), entry, || {
            Program::with_source_entry(package, dependencies, context, entry)
        })?;
        let mut runtime = Self::with_program(program);
        runtime.g.track_sole();
        runtime.w.requests.admit_source_files(&arguments);
        runtime.w.entry_arguments = Some(arguments);
        runtime.w.requests.system_allowed = Some(false);
        runtime.set_bindings(package, None);
        Ok(runtime)
    }

    pub(crate) fn with_document_entry(
        package: &Package,
        dependencies: &[(String, Package)],
        context: &crate::check::Context,
        hash: crate::base::sha256::Digest,
        entry: Option<&str>,
        arguments: Record,
        diagnostics: &[Diagnostic],
    ) -> Result<Self, CompileError> {
        let program = library_program::acquire(package, dependencies, Some(hash), entry, || {
            Program::for_document_source(package, dependencies, context, entry, diagnostics)
        })?;
        let mut runtime = Self::with_program(program);
        runtime.g.track_sole();
        runtime.w.requests.admit_source_files(&arguments);
        runtime.w.entry_arguments = Some(arguments);
        runtime.w.requests.system_allowed = Some(false);
        runtime.set_bindings(package, None);
        Ok(runtime)
    }

    pub(crate) fn configure_source_system(&mut self, allow: bool) {
        if let Some(policy) = self.w.requests.system_allowed.as_mut() {
            *policy = allow;
        }
    }

    pub(crate) fn forward_source_request(
        &mut self,
        owner: library_live::SourceOwner,
        mut request: desen_frame::Request,
    ) -> Result<Option<desen_frame::Request>, desen_frame::DataPart> {
        use desen_frame::Request;
        // Authored media is independent of structure.package.system. The
        // child already proved its FileRef against its actual weak ledger;
        // every enclosing world reapplies its effective remote-origin rule.
        match &request {
            Request::MediaOpen(open) => {
                if let desen_frame::MediaSource::Url(url) = &open.source
                    && !(crate::binding::image_url(url)
                        && self.w.requests.adapter.as_ref().is_some_and(|adapter| adapter.allows_image(url)))
                {
                    return Err(forwarded_system::denied("The media origin is not allowed by the parent."));
                }
                let media = self.w.requests.forwarded_media.get_or_insert_with(Box::default);
                if media.reply(open.id, false).is_some() {
                    return Err(forwarded_system::denied("The media resource identity is already active."));
                }
                // FrameIds is shared with the actual composed window. A
                // fresh transport id would detach pixels from their resource.
                media.insert(open.id, owner, open.id);
                return Ok(Some(request));
            }
            Request::MediaUpdate { id, .. } => {
                if self
                    .w
                    .requests
                    .forwarded_media
                    .as_ref()
                    .and_then(|media| media.parent(owner, *id))
                    .is_none()
                {
                    return Err(forwarded_system::denied("The source does not own this media resource."));
                }
                return Ok(Some(request));
            }
            Request::MediaClose { id } => {
                let closed =
                    self.w.requests.forwarded_media.as_mut().and_then(|media| media.cancel(owner, *id));
                if self.w.requests.forwarded_media.as_ref().is_some_and(|media| media.is_empty()) {
                    self.w.requests.forwarded_media = None;
                }
                return Ok(closed.map(|_| request));
            }
            _ => {}
        }
        if self.w.requests.system_allowed == Some(false) {
            return Err(forwarded_system::denied("The parent package denies embedded system requests."));
        }
        if let Request::FileSave { url: Some(url), .. } = &request
            && !self.w.requests.adapter.as_ref().is_some_and(|adapter| adapter.allows_download(url))
        {
            return Err(forwarded_system::denied("The download is not allowed by the parent media origins."));
        }
        if let Some(id) = forwarded_system::system_id(&mut request) {
            let child = *id;
            let parent = match self.w.requests.forwarded.parent(owner, child) {
                Some(parent) => parent,
                None => {
                    let parent = self.w.requests.allocate_id();
                    self.w.requests.forwarded.insert(parent, owner, child);
                    parent
                }
            };
            *id = parent;
            Ok(Some(request))
        } else if matches!(request, Request::ClipboardWrite { .. } | Request::OpenUrl { .. }) {
            Ok(Some(request))
        } else {
            // Contract HTTP, credentials, media and persistence are separate
            // native capabilities, never a system-allow escape hatch.
            Ok(None)
        }
    }
    pub(crate) fn source_reply_route(
        &mut self,
        parent: u64,
        terminal: bool,
    ) -> Option<forwarded_system::ForwardRoute> {
        // End/Error terminates a fact reply, not the decoder resource.
        // Keep its owner until MediaClose/retirement; subsequent close and
        // stale facts must still follow this resource's original generation.
        let route = self.w.requests.forwarded_media.as_mut().and_then(|media| media.reply(parent, false));
        if self.w.requests.forwarded_media.as_ref().is_some_and(|media| media.is_empty()) {
            self.w.requests.forwarded_media = None;
        }
        route.or_else(|| self.w.requests.forwarded.reply(parent, terminal))
    }
    pub(crate) fn cancel_source_request(
        &mut self,
        owner: library_live::SourceOwner,
        child: u64,
    ) -> Option<desen_frame::Request> {
        let media = self.w.requests.forwarded_media.as_mut().and_then(|media| media.cancel(owner, child));
        if self.w.requests.forwarded_media.as_ref().is_some_and(|media| media.is_empty()) {
            self.w.requests.forwarded_media = None;
        }
        media.map(|id| desen_frame::Request::MediaClose { id }).or_else(|| {
            self.w
                .requests
                .forwarded
                .cancel(owner, child)
                .map(|id| desen_frame::Request::RequestCancel { id })
        })
    }
    pub(crate) fn retire_source_requests(&mut self, owner: library_live::SourceOwner) -> Vec<(u64, u64)> {
        self.w.requests.forwarded.retire(owner)
    }

    pub(crate) fn retire_source_media(
        &mut self,
        owner: library_live::SourceOwner,
    ) -> Vec<desen_frame::Request> {
        let retired =
            self.w.requests.forwarded_media.as_mut().map(|media| media.retire(owner)).unwrap_or_default();
        if self.w.requests.forwarded_media.as_ref().is_some_and(|media| media.is_empty()) {
            self.w.requests.forwarded_media = None;
        }
        retired.into_iter().map(|(_, id)| desen_frame::Request::MediaClose { id }).collect()
    }

    pub(crate) fn take_source_notifications(&mut self) -> Vec<SourceNotification> {
        self.w
            .requests
            .samples
            .as_mut()
            .map(|samples| std::mem::take(&mut samples.notices))
            .unwrap_or_default()
    }

    /// Queue actual external source options for one native configuration
    /// task. Request-time facts and existing request identities stay intact.
    pub(crate) fn sample_configuration_pending(&self) -> bool {
        self.w.requests.samples.as_ref().is_some_and(|samples| samples.pending_options.is_some())
    }

    pub(crate) fn sample_configuration(&mut self, host: &mut dyn Host, time: f64) -> TaskResult {
        let Some(options) =
            self.w.requests.samples.as_mut().and_then(|samples| samples.pending_options.take())
        else {
            return TaskResult::default();
        };
        self.begin_task(host, TaskKind::Environment, time);
        let mut cx = Self::cx(&mut self.w, host);
        let program = cx.w.program.clone();
        if let Some(samples) = cx.w.requests.samples.as_mut()
            && let Err(error) = samples.reconfigure(options, &program.types, time)
        {
            cx.w.report(error.code, error.message, None);
        }
        task::end(&mut cx, &mut self.g)
    }

    pub(crate) fn configure_source_samples(&mut self, options: SampleOptions) {
        self.w.requests.admit_source_files(&options.data);
        self.w.requests.admit_source_files(&options.statuses);
        if let Some(samples) = self.w.requests.samples.as_mut() {
            samples.pending_options = Some(options);
        } else {
            self.w.requests.samples = Some(samples::Samples::new(options));
        }
    }

    pub(crate) fn set_package_contents(&mut self, files: &[(String, crate::syntax::document::Content)]) {
        self.w.package_files = world::PackageFiles::Contents(files.to_vec());
    }

    /// Installs only this running package's binding adapter. Canvas
    /// runtimes never inherit the outer application's bindings.
    pub fn set_bindings(&mut self, package: &Package, bindings: Option<&[u8]>) {
        self.w.requests.adapter = Some(crate::binding::Adapter::new(package, bindings));
    }

    /// A runtime of a lowered program, not launched.
    fn with_program(program: Rc<Program>) -> Runtime {
        let layout_listeners = ["lifecycle.disappear", "lifecycle.appear", "lifecycle.update"].map(|path| {
            program.defs.iter().any(|def| {
                def.layer.handlers.iter().any(|line| {
                    matches!(&line.kind, crate::compile::HandlerKind::Listen {
                        target: crate::compile::CaptureTarget::Event { path: p, .. }, ..
                    } if *p == path)
                })
            })
        });
        let update_enabled = layout_listeners[2]
            || program.defs.iter().any(|def| {
                def.layer.handlers.iter().any(|line| {
                    matches!(&line.kind, crate::compile::HandlerKind::Event { path, .. }
                        if *path == "lifecycle.update")
                })
            });
        let mut g = G::with_same(Value::same);
        let structure = g.cell(Value::Number(0.0));
        let id_structure = g.cell(Value::Number(0.0));
        let layout_epoch = g.cell(Value::Number(0.0));
        let id_index = g.derived();
        let mut nodes = world::NodeKinds::default();
        nodes.insert(id_index, world::NodeKind::IdIndex);
        let fixed_leaves = vec![Vec::new(); program.defs.len()];
        let w = World {
            read_owner: Rc::new(()),
            reports: Vec::new(),
            program,
            things: Vec::new(),
            free_things: Vec::new(),
            presentations: Default::default(),
            slots: Vec::new(),
            free_slots: Vec::new(),
            copies: Vec::new(),
            free_copies: Vec::new(),
            watchers: Vec::new(),
            free_watchers: Vec::new(),
            nodes,
            accessibility: None,
            root: None,
            root_slot: None,
            destinations: Vec::new(),
            pending_navigation: VecDeque::new(),
            dirty_parents: world::DirtyParents::default(),
            visibility_events: Vec::new(),
            layout_update_events: Vec::new(),
            layout_updated_frame: BTreeSet::new(),
            layout_handlers: Vec::new(),
            update_handlers: Vec::new(),
            lifecycle_listeners: Vec::new(),
            lifecycle_cache: world::LifecycleCache::default(),
            package_owners: Vec::new(),
            root_modes: None,
            source_entry: None,
            source_pending_entry: false,
            reload: None,
            structure,
            id_structure,
            layout_epoch,
            readout_epochs: BTreeMap::new(),
            id_index,
            globals: BTreeMap::new(),
            package_files: world::PackageFiles::None,
            entry_arguments: None,
            store: BTreeMap::new(),
            stored_bytes: 0,
            persisted: Vec::new(),
            rng: SplitMix64::new(0),
            mount_seq: 0,
            task_seq: 0,
            task: None,
            last_time: 0.0,
            clocks: BTreeMap::new(),
            clock_seq: 0,
            timers: Default::default(),
            marks: Vec::new(),
            flags: Flags::default(),
            emits: VecDeque::new(),
            dispatch_depth: 0,
            builtin_depth: 0,
            renames: Vec::new(),
            moves: Vec::new(),
            rename_seq: 0,
            txn: None,
            live: world::Tally::default(),
            history: history::Histories::default(),
            requests: requests::Requests::default(),
            images: images::Catalog::default(),
            media: None,
            selections: Default::default(),
            diagnostics: Vec::new(),
            reported: BTreeSet::new(),
            budgets: Vec::new(),
            leaf_info: vec![None; crate::schema::entries().len()],
            fixed_leaves,
            launched: false,
            environment_values: None,
            canvas: None,
            exact: false,
            drawings: canvas::Drawings::default(),
            program_bytes: None,
            replaced: Vec::new(),
        };
        Runtime { g, w, layout_notified_mount_seq: 0, layout_listeners, update_enabled }
    }

    /// A preview/embedded execution with samples as its backend. The
    /// normal app constructor never enables this mode.
    pub fn for_samples(package: &Package, options: SampleOptions) -> Result<Self, CompileError> {
        let mut runtime = Self::new(package)?;
        runtime.w.requests.adapter = Some(crate::binding::Adapter::new(package, None));
        runtime.w.requests.samples = Some(samples::Samples::new(options));
        Ok(runtime)
    }

    pub(crate) fn begin_sample_frame(&mut self) {
        if let Some(samples) = self.w.requests.samples.as_mut() {
            samples.begin_frame();
        }
    }
    pub(crate) fn end_sample_frame(&mut self) {
        if let Some(samples) = self.w.requests.samples.as_mut() {
            samples.end_frame();
        }
    }
    pub(crate) fn sample_frame_due(&self) -> Option<f64> {
        self.w.requests.samples.as_ref().and_then(samples::Samples::frame_due)
    }

    pub fn sample_due(&self) -> Option<f64> {
        self.w.requests.samples.as_ref().and_then(samples::Samples::next_due)
    }

    pub fn sample_progressing(&self) -> bool {
        self.w.requests.samples.as_ref().is_some_and(samples::Samples::progressing)
    }

    /// Consumes each due logical delivery in its own Data task. Timed
    /// deliveries are removed before their subscriber transaction begins.
    pub fn sample_tasks(&mut self, host: &mut dyn Host, time: f64) -> TaskResult {
        let owns_frame = self.w.requests.samples.as_mut().is_some_and(samples::Samples::begin_frame);
        let mut result = TaskResult::default();
        loop {
            let Some(delivery) =
                self.w.requests.samples.as_mut().and_then(|samples| samples.take(time, true))
            else {
                break;
            };
            let mut cx = Self::cx(&mut self.w, host);
            samples::begin_delivery(&mut cx, &mut self.g, delivery);
            let task = task::end(&mut cx, &mut self.g);
            if result.seq == 0 {
                result.seq = task.seq;
            }
            result.effects.extend(task.effects);
            result.follow_ups = result.follow_ups.saturating_add(task.follow_ups);
        }
        if owns_frame && let Some(samples) = self.w.requests.samples.as_mut() {
            samples.end_frame();
        }
        result
    }

    /// Sample progress uses the actual frame time, without a synthetic
    /// interval or a timer that would change its sampling behavior.
    pub fn sample_progress(&mut self, host: &mut dyn Host, time: f64) -> TaskResult {
        let mut result = self.sample_tasks(host, time);
        let deliveries =
            self.w.requests.samples.as_mut().map(|samples| samples.progress(time)).unwrap_or_default();
        for delivery in deliveries {
            let mut cx = Self::cx(&mut self.w, host);
            samples::begin_delivery(&mut cx, &mut self.g, delivery);
            let task = task::end(&mut cx, &mut self.g);
            if result.seq == 0 {
                result.seq = task.seq;
            }
            result.effects.extend(task.effects);
            result.follow_ups = result.follow_ups.saturating_add(task.follow_ups);
        }
        result
    }
    pub(crate) fn vector_document(
        &mut self,
        source: &Value,
    ) -> crate::eval::EvalResult<Option<Rc<crate::paint::svg::Document>>> {
        self.w.images.vector_document(source)
    }
    pub(crate) fn allocation_memory(&self) -> crate::base::memory::Memory {
        self.w.images.allocation_memory()
    }

    /// Installs the package's actual image owner before launch.
    pub(crate) fn uses_media(&self) -> bool {
        self.w.canvas.is_none() && media::uses(&self.w.program)
    }

    pub(crate) fn bind_media_frame_ids(&mut self, ids: &crate::paint::FrameIds) {
        self.w.media.get_or_insert_with(Default::default).bind_ids(ids);
        self.w.requests.share_frame_ids(ids);
    }

    pub(crate) fn set_images(&mut self, images: images::Catalog) {
        self.w.images = images;
    }
    pub(crate) fn canvas_picture(
        &mut self,
        source: &Value,
        density: f64,
    ) -> Result<Option<crate::raster::Resolved>, crate::raster::DecodeError> {
        match source {
            Value::None | Value::Image(_) => self.w.images.snapshot(source, density),
            Value::Asset(asset) if asset.kind() == crate::value::AssetKind::Image && asset.is_bound() => {
                self.w.images.snapshot(source, density)
            }
            _ => Err(crate::raster::DecodeError::Malformed),
        }
    }

    pub(crate) fn resolve_image(
        &mut self,
        owner: u64,
        leaf: Leaf,
        source: &Value,
        density: f64,
    ) -> Result<Option<crate::raster::Resolved>, crate::raster::DecodeError> {
        self.w.images.resolve(owner, leaf, source, density)
    }
    pub(crate) fn image_revision(&self) -> u64 {
        self.w.images.image_revision().wrapping_add(self.w.media.as_ref().map_or(0, |media| media.revision()))
    }
    pub(crate) fn video(&self, thing: ThingRef) -> Option<(u64, u32, u32)> {
        self.w.media.as_ref()?.video(self.w.thing(thing)?.mount_seq)
    }
    pub(crate) fn has_video(&self, thing: ThingRef) -> bool {
        self.w
            .thing(thing)
            .is_some_and(|thing| self.w.media.as_ref().is_some_and(|media| media.has_video(thing.mount_seq)))
    }
    pub(crate) fn take_image_requests(&mut self) -> Vec<desen_frame::Request> {
        self.w.images.take_image_requests()
    }
    pub(crate) fn finish_image_paint(&mut self, painted: &[u64]) {
        self.w.images.finish_paint(painted);
    }

    /// Gives the running package the files of the archive it was loaded
    /// from, by path (09 §7.1), for `data.package.files` (schema/04). A
    /// runtime that was not loaded from an archive reads the readout's
    /// default, `{}`.
    pub fn set_package_files(&mut self, files: Vec<(String, Vec<u8>)>) {
        self.w.package_files = world::PackageFiles::Entries(files);
    }

    pub(crate) fn set_root_modes(&mut self, modes: Record) {
        let value = Value::record(modes);
        if let Some(cell) = self.w.root_modes {
            transaction::write_kept(&mut self.w, &mut self.g, cell, value);
        } else {
            self.w.root_modes = Some(self.g.cell(value));
        }
    }

    pub(crate) fn source_options(
        &mut self,
        host: &mut dyn Host,
        parameters: Record,
        modes: Record,
        time: f64,
    ) -> TaskResult {
        self.w.requests.admit_source_files(&parameters);
        self.begin_task(host, TaskKind::Environment, time);
        self.set_root_modes(modes);
        let mut cx = Self::cx(&mut self.w, host);
        if let Err(error) = navigation::source_arguments(&mut cx, &mut self.g, parameters) {
            let origin = cx.w.source_entry.and_then(|root| cx.w.thing_origin(root)).or_else(|| {
                cx.w.source_pending_entry
                    .then(|| cx.w.program.entry.map(|entry| cx.w.site_origin(Site::Definition(entry))))
                    .flatten()
            });
            cx.w.report(error.code, error.message, origin);
        }
        task::end(&mut cx, &mut self.g)
    }
    pub(crate) fn child_seed(&mut self) -> u64 {
        self.w.rng.next_u64()
    }

    pub(crate) fn package_sites(&mut self, host: &mut dyn Host) -> Vec<library_live::SourceSite> {
        let owners = self.w.package_owners();
        let mut sites = Vec::with_capacity(owners.len());
        for thing in owners {
            let mut values = Record::new();
            for (name, leaf) in [
                ("source", leaf!("structure.package.source")),
                ("entry", leaf!("structure.package.entry")),
                ("parameters", leaf!("structure.package.parameters")),
                ("environment", leaf!("structure.package.environment")),
                ("modes", leaf!("structure.package.modes")),
                ("data", leaf!("structure.package.data")),
                ("statuses", leaf!("structure.package.statuses")),
                ("system", leaf!("structure.package.system")),
            ] {
                values.insert(Rc::from(name), self.scene_leaf(host, thing, leaf));
            }
            if values.get("source").is_none_or(Value::is_none) {
                continue;
            }
            let mut cx = Self::cx(&mut self.w, host);
            let Some((layer, _)) =
                props::winning_line(&mut cx, &mut self.g, thing, leaf!("structure.package.source"))
            else {
                continue;
            };
            let Some(file) =
                cx.w.site_def(Site::Thing(thing, layer))
                    .and_then(|def| cx.w.program.def(def))
                    .and_then(|def| cx.w.program.file(def.file))
            else {
                continue;
            };
            let scope = file.package.as_deref().unwrap_or("").to_string();
            if let Some(owner) = cx.w.thing(thing) {
                sites.push(library_live::SourceSite {
                    thing: owner.mount_seq,
                    identity: owner.identity.clone(),
                    scope,
                    values,
                    viewport: None,
                });
            }
        }
        sites
    }

    fn cx<'a>(w: &'a mut World, host: &'a mut dyn Host) -> Cx<'a> {
        Cx { w, host }
    }

    /// The launch task (07 §11). A second launch does nothing.
    pub fn launch(&mut self, host: &mut dyn Host, options: LaunchOptions) -> TaskResult {
        if self.w.launched {
            return TaskResult::default();
        }
        self.w.launched = true;
        let mut cx = Self::cx(&mut self.w, host);
        let g = &mut self.g;
        task::begin(&mut cx, g, TaskKind::Launch, options.time);
        write_environment(&mut cx, g, &options.environment);
        cx.w.rng = SplitMix64::new(options.seed);
        for (address, blob) in options.storage {
            let old = cx.w.store.get(&address).map_or(0, |b| b.len() + persist::ADDRESS_BYTES);
            cx.w.stored_bytes = cx.w.stored_bytes.saturating_sub(old) + persist::ADDRESS_BYTES + blob.len();
            cx.w.store.insert(address, blob);
        }
        // The initial maintenance is not a follow-up transaction (07 §3.4).
        let source_entry = cx.w.entry_arguments.is_some();
        let arguments = cx.w.entry_arguments.take().unwrap_or_default();
        let mounted = navigation::launch(&mut cx, g, options.deep_link.as_deref(), arguments);
        if let Some(reload) = cx.w.reload.as_mut() {
            reload.current = None;
        }
        if source_entry {
            match reload::restored_source_entry(cx.w) {
                Some((entry, pending)) => {
                    cx.w.source_entry = entry;
                    cx.w.source_pending_entry = pending;
                }
                None => {
                    cx.w.source_entry = cx.w.destinations.first().map(|destination| destination.root);
                    cx.w.source_pending_entry = !mounted;
                }
            }
        }
        dispatch::drain(&mut cx, g);
        task::end(&mut cx, g)
    }

    pub fn deep_link(&mut self, host: &mut dyn Host, url: &str) -> bool {
        let mut cx = Self::cx(&mut self.w, host);
        navigation::deep_link(&mut cx, &mut self.g, url)
    }

    pub fn history_back(&mut self, host: &mut dyn Host, url: &str) -> bool {
        let mut cx = Self::cx(&mut self.w, host);
        navigation::history_back(&mut cx, &mut self.g, url)
    }

    pub fn navigate_back(&mut self, host: &mut dyn Host) -> bool {
        let mut cx = Self::cx(&mut self.w, host);
        navigation::back(&mut cx, &mut self.g)
    }

    /// Opens a task; ends any task still open first.
    pub fn begin_task(&mut self, host: &mut dyn Host, kind: TaskKind, time: f64) {
        if self.w.task.is_some() {
            self.end_task(host);
        }
        let mut cx = Self::cx(&mut self.w, host);
        task::begin(&mut cx, &mut self.g, kind, time);
    }

    /// Dispatches an event at a mounted thing in the open task (06 §4.4):
    /// the capture and bubble phases only. Built-ins and the emit queue come
    /// after, from the engine stage.
    pub fn dispatch(
        &mut self,
        host: &mut dyn Host,
        target: ThingRef,
        event: &Event,
        payload: &Payload,
    ) -> DispatchOutcome {
        self.dispatch_with(host, target, event, payload, false)
    }

    /// Run only the requested part of the same native dispatch. Each key
    /// keeps its ordinary savepoint, target, listener order and flags.
    pub(crate) fn dispatch_phase(
        &mut self,
        host: &mut dyn Host,
        target: ThingRef,
        event: &Event,
        payload: &Payload,
        phase: DispatchPhase,
        typing: Option<bool>,
    ) -> DispatchOutcome {
        if !self.w.is_mounted(target) {
            return DispatchOutcome::default();
        }
        let mut cx = Self::cx(&mut self.w, host);
        let keyboard =
            typing.and_then(|typing| dispatch::Keyboard::new(&mut cx, &mut self.g, event, payload, typing));
        let route = dispatch::Route { keyboard, phase, ..dispatch::Route::default() };
        let outcome = dispatch::dispatch(&mut cx, &mut self.g, target, event, payload, route);
        self.w.builtin_depth = 0;
        outcome
    }

    /// One keyboard dispatch selects both key and shortcut handlers (06 §6.3).
    pub fn dispatch_keyboard(
        &mut self,
        host: &mut dyn Host,
        target: ThingRef,
        event: &Event,
        payload: &Payload,
        typing: bool,
    ) -> DispatchOutcome {
        if !self.w.is_mounted(target) {
            return DispatchOutcome::default();
        }
        let mut cx = Self::cx(&mut self.w, host);
        let keyboard = dispatch::Keyboard::new(&mut cx, &mut self.g, event, payload, typing);
        let route = dispatch::Route { keyboard, ..dispatch::Route::default() };
        let outcome = dispatch::dispatch(&mut cx, &mut self.g, target, event, payload, route);
        self.w.builtin_depth = 0;
        outcome
    }

    /// `dispatch` for an `input.commit` whose session ended because the
    /// input became disabled: its keys still run (06 §4.11 item 7).
    pub fn dispatch_to_disabled(
        &mut self,
        host: &mut dyn Host,
        target: ThingRef,
        event: &Event,
        payload: &Payload,
    ) -> DispatchOutcome {
        self.dispatch_with(host, target, event, payload, true)
    }

    fn dispatch_with(
        &mut self,
        host: &mut dyn Host,
        target: ThingRef,
        event: &Event,
        payload: &Payload,
        allow_disabled: bool,
    ) -> DispatchOutcome {
        if !self.w.is_mounted(target) {
            return DispatchOutcome::default();
        }
        let mut cx = Self::cx(&mut self.w, host);
        let route = dispatch::Route { allow_disabled_target: allow_disabled, ..dispatch::Route::default() };
        let outcome = dispatch::dispatch(&mut cx, &mut self.g, target, event, payload, route);
        // Its built-ins come next; what they queue is at depth 1.
        self.w.builtin_depth = 0;
        outcome
    }

    /// Queues an ontology event that a built-in raises at a mounted thing:
    /// `input.commit` (06 §9.3 items 2–3) or a clipboard command (§6.6 step
    /// 10). It joins the emit queue behind the events already in it, one
    /// level deeper than the dispatch whose built-ins queue it, or at 1
    /// outside a dispatch; past EMIT_DEPTH it is dropped (R7203, §4.8
    /// item 2).
    pub fn enqueue(&mut self, target: ThingRef, event: &Event, payload: &Payload) {
        self.enqueue_with(target, event, payload, false);
    }

    /// `enqueue` for the `input.commit` of an input whose session ended
    /// because it became disabled: its keys still run (06 §4.11 item 7).
    pub fn enqueue_to_disabled(&mut self, target: ThingRef, event: &Event, payload: &Payload) {
        self.enqueue_with(target, event, payload, true);
    }

    fn enqueue_with(&mut self, target: ThingRef, event: &Event, payload: &Payload, allow_disabled: bool) {
        if self.w.is_mounted(target) {
            dispatch::enqueue(&mut self.w, target, event, payload, allow_disabled);
        }
    }

    /// Dispatches the emit queue, first in first out (06 §4.8), until it is
    /// empty (`None`) or it dispatched an ontology event that a built-in
    /// queued, which it returns: the engine runs that event's built-ins
    /// unless it was prevented, then calls `drain_emits` again.
    pub fn drain_emits(&mut self, host: &mut dyn Host) -> Option<QueuedEvent> {
        // The built-ins of the event returned last are done.
        self.w.builtin_depth = 0;
        let mut cx = Self::cx(&mut self.w, host);
        dispatch::drain_next(&mut cx, &mut self.g)
    }

    /// Input facts used by local history, before the input's writes.
    pub fn history_input(&mut self, input: HistoryInput) {
        history::input(&mut self.w, &mut self.g, input);
    }

    /// Marks only the layout task's initial two-way synchronization prefix.
    pub fn history_sync(&mut self, active: bool) {
        history::sync(&mut self.w, &mut self.g, active);
    }

    /// Ends the initial layout baseline before completion handlers run.
    pub fn history_layout_complete(&mut self) {
        history::layout_complete(&mut self.w);
    }

    /// The layout phase has converged. Drawn document worlds remain inert.
    pub fn layout_completed(&mut self, host: &mut dyn Host) {
        if self.w.canvas.is_some() {
            return;
        }
        self.layout_notified_mount_seq = self.w.mount_seq;
        let mut cx = Self::cx(&mut self.w, host);
        dispatch::layout_completed(&mut cx, &mut self.g);
    }

    /// A pass's actual on-screen state, including clipping and coverage.
    pub fn set_on_screen(&mut self, thing: ThingRef, shown: bool) -> bool {
        if self.w.canvas.is_some() {
            return false;
        }
        let Some(t) = self.w.thing_mut(thing) else { return false };
        if t.on_screen == shown {
            return false;
        }
        t.on_screen = shown;
        let path = if shown { "lifecycle.appear" } else { "lifecycle.disappear" };
        if self.layout_listeners[usize::from(shown)] || self.handles(thing, path) {
            self.w.visibility_events.push((thing, shown));
            true
        } else {
            false
        }
    }

    /// Exact native target owners, including current resolved listener
    /// targets. No value/readout/UID is evaluated or materialized here.
    pub(crate) fn layout_update_targets(&mut self) -> Vec<ThingRef> {
        if !self.update_enabled || self.w.canvas.is_some() {
            return Vec::new();
        }
        self.w.lifecycle_targets(&self.g, "lifecycle.update")
    }

    /// Records one real border-box change per frame (06 §4.10). Unread
    /// handlers/listeners allocate no event or per-thing geometry baseline.
    pub(crate) fn layout_updated(&mut self, thing: ThingRef) -> bool {
        if !self.update_enabled || self.w.canvas.is_some() || !self.w.is_mounted(thing) {
            return false;
        }
        if !self.w.lifecycle_update_member(&self.g, thing) {
            return false;
        }
        if !self.w.layout_updated_frame.insert(thing) {
            return false;
        }
        self.w.layout_update_events.push(thing);
        true
    }

    /// Dispatches updates, then disappear/appear, in the open layout task.
    pub fn layout_visibility(&mut self, host: &mut dyn Host) {
        if self.w.layout_update_events.is_empty() && self.w.visibility_events.is_empty() {
            return;
        }
        let mut cx = Self::cx(&mut self.w, host);
        dispatch::layout_updated(&mut cx, &mut self.g);
        dispatch::visibility_changed(&mut cx, &mut self.g);
    }

    /// A live mount created after the last completion still needs its event.
    pub fn layout_completion_pending(&self) -> bool {
        if self.w.canvas.is_some() || self.w.mount_seq <= self.layout_notified_mount_seq {
            return false;
        }
        self.w
            .things
            .iter()
            .filter_map(|entry| entry.rec.as_ref())
            .any(|thing| !thing.leaving && thing.mount_seq > self.layout_notified_mount_seq)
    }

    /// The closest history owner with an available step (schema/04 B1).
    pub fn history_nearest(&self, target: ThingRef, redo: bool) -> Option<ThingRef> {
        history::nearest(&self.w, target, redo)
    }

    /// A built-in history command in the open input task.
    pub fn history_undo(&mut self, _host: &mut dyn Host, owner: ThingRef, redo: bool) -> bool {
        let Some(owner) = history::available_owner(&self.w, owner, redo) else { return false };
        history::undo(&mut self.w, &mut self.g, owner, redo)
    }

    /// Whether a bind leaf writes into a local state listed in history (I7).
    pub fn history_bound(&mut self, host: &mut dyn Host, thing: ThingRef, leaf: Leaf) -> bool {
        let mut cx = Self::cx(&mut self.w, host);
        let Some((layer, line)) = props::winning_line(&mut cx, &mut self.g, thing, leaf) else {
            return false;
        };
        actions::history_target(&mut cx, &mut self.g, Site::Thing(thing, layer), &line)
            .is_some_and(|cell| cx.w.history.contains(cell))
    }

    /// The open task's sequence number, kind and time.
    pub fn current_task(&self) -> Option<(u64, TaskKind, f64)> {
        self.w.task.as_ref().map(|t| (t.seq, t.kind, t.time))
    }

    /// Convert only files actually carried by the current input.
    pub(crate) fn input_files(&mut self, files: &[desen_frame::File]) -> EvalResult<Value> {
        requests::input_files(&mut self.w, files)
    }

    /// Private payload for a paste input carrying the shell's current text.
    pub fn clipboard_payload(&self, pasted: Option<&str>) -> Value {
        requests::clipboard_payload(&self.w, pasted)
    }

    /// Ends the open task: settles it and returns its effects.
    pub fn end_task(&mut self, host: &mut dyn Host) -> TaskResult {
        let mut cx = Self::cx(&mut self.w, host);
        task::end(&mut cx, &mut self.g)
    }

    /// A non-HTTP shell reply (09 §4.7), delivered in its own task.
    pub fn data_task(
        &mut self,
        host: &mut dyn Host,
        time: f64,
        reply: &desen_frame::message::DataReply,
    ) -> TaskResult {
        self.begin_task(host, TaskKind::Data, time);
        let mut cx = Self::cx(&mut self.w, host);
        requests::data(&mut cx, &mut self.g, reply);
        task::end(&mut cx, &mut self.g)
    }

    /// A unary HTTP response part (09 §4.6), delivered in its own task.
    pub fn response_task(
        &mut self,
        host: &mut dyn Host,
        time: f64,
        response: &desen_frame::Response,
    ) -> TaskResult {
        self.begin_task(host, TaskKind::Data, time);
        let mut cx = Self::cx(&mut self.w, host);
        requests::response(&mut cx, &mut self.g, response);
        task::end(&mut cx, &mut self.g)
    }

    /// A genuine M2 gesture uses the actual world's existing native ledger.
    pub(crate) fn drag_offer(
        &mut self,
        payload: &Value,
        input: u64,
        pointer: u64,
        effect: desen_frame::DragEffect,
    ) -> crate::eval::EvalResult<Option<desen_frame::DragOffer>> {
        self.w.requests.drag_offer(payload, input, pointer, effect)
    }
    pub(crate) fn refresh_drag_offer(
        &mut self,
        id: u64,
        payload: &Value,
        input: u64,
        pointer: u64,
        effect: desen_frame::DragEffect,
    ) -> crate::eval::EvalResult<Option<desen_frame::DragOffer>> {
        self.w.requests.refresh_drag_offer(id, payload, input, pointer, effect)
    }
    pub(crate) fn close_drag_offer(&mut self, id: u64) {
        self.w.requests.close_drag_offer(id);
    }

    /// The last allocated host request id. An owning engine carries it
    /// across replacement so old replies cannot match the new runtime.
    pub fn request_cursor(&self) -> u64 {
        self.w.requests.cursor()
    }
    pub fn continue_request_ids_after(&mut self, cursor: u64) {
        self.w.requests.continue_after(cursor);
    }

    /// Eligible data maintenance carried beyond a task budget.
    pub(crate) fn data_pending(&self) -> bool {
        sources::loads_ready(&self.w)
    }

    /// A page selected explicitly by a static source name. Read-only source
    /// parameters follow their actual instance arguments to the source cell.
    pub fn page_task(
        &mut self,
        host: &mut dyn Host,
        time: f64,
        request: PaginationRequest<'_>,
    ) -> TaskResult {
        self.begin_task(host, TaskKind::Data, time);
        let mut cx = Self::cx(&mut self.w, host);
        let value = Value::expr(crate::syntax::node::Node::Var { name: Rc::from(request.name) });
        let site = Site::Thing(request.owner, LayerKind::Own);
        if let Some(cell) = pagination::reference(&mut cx, &mut self.g, site, &value)
            && let Err(error) = sources::page(&mut cx, &mut self.g, cell, request.start, request.measurement)
        {
            cx.w.report(error.code, error.message, None);
        }
        task::end(&mut cx, &mut self.g)
    }

    /// Queues the authored pagination leaf in the current layout task. No
    /// nested task is opened; maintenance and rollback share the task.
    pub(crate) fn paginate(
        &mut self,
        host: &mut dyn Host,
        thing: ThingRef,
        start: bool,
        measurement: PaginationMeasurement,
    ) {
        let mut cx = Self::cx(&mut self.w, host);
        pagination::queue(&mut cx, &mut self.g, thing, start, measurement);
    }

    /// A whole task for one event without built-ins: dispatch, the emit
    /// queue, settle.
    pub fn dispatch_event(
        &mut self,
        host: &mut dyn Host,
        kind: TaskKind,
        time: f64,
        target: ThingRef,
        event: &Event,
        payload: &Payload,
    ) -> (DispatchOutcome, TaskResult) {
        self.begin_task(host, kind, time);
        let outcome = self.dispatch(host, target, event, payload);
        while self.drain_emits(host).is_some() {}
        (outcome, self.end_task(host))
    }

    /// An environment task (07 §12): writes the changed values.
    pub fn environment_task(
        &mut self,
        host: &mut dyn Host,
        time: f64,
        update: &EnvironmentUpdate,
    ) -> TaskResult {
        self.begin_task(host, TaskKind::Environment, time);
        self.environment_writes(host, update);
        self.end_task(host)
    }

    /// The initial transaction of an environment task (07 §12 item 2) in
    /// the open task: writes the changed values, then runs
    /// `lifecycle.suspend` when suspension changed. An engine that ends the
    /// task itself opens it with `begin_task(TaskKind::Environment)`.
    pub fn environment_writes(&mut self, host: &mut dyn Host, update: &EnvironmentUpdate) {
        let mut cx = Self::cx(&mut self.w, host);
        let g = &mut self.g;
        let mut env = current_environment(&mut cx, g);
        let was_suspended = env.suspended;
        apply_update(&mut env, update);
        write_environment(&mut cx, g, &env);
        if env.suspended != was_suspended {
            dispatch::suspend(&mut cx, g, env.suspended);
        }
    }

    /// The screen root.
    pub fn root(&self) -> Option<ThingRef> {
        self.w.root
    }

    /// Whether this real root is in the current paint stack.
    pub(crate) fn painted_root(&self, root: ThingRef) -> bool {
        navigation::painted_root(&self.w, root)
    }
    pub(crate) fn overlay_root(&self, root: ThingRef) -> bool {
        navigation::is_overlay(&self.w, root)
    }

    /// Mounted things in tree pre-order (07 §1).
    pub fn things(&self) -> Vec<ThingInfo> {
        self.w.pre_order().into_iter().filter_map(|r| self.info(r)).collect()
    }

    /// The things of [`Runtime::things`] with only what a scene lists of
    /// them: no name is copied.
    pub fn listing(&self) -> Vec<ListedThing> {
        self.w
            .pre_order()
            .into_iter()
            .filter_map(|thing| {
                let t = self.w.thing(thing)?;
                self.w.program.def(t.def)?;
                Some(ListedThing {
                    thing,
                    parent: t.parent,
                    def: t.def,
                    mount_seq: t.mount_seq,
                    // A copy's runtime identity ends in its key (08 §6.2 item 1).
                    copy: t.identity.ends_with(']'),
                })
            })
            .collect()
    }

    /// The runtime identity of a thing (08 §6.2).
    pub fn identity(&self, thing: ThingRef) -> Option<Rc<str>> {
        self.w.thing(thing).map(|t| t.identity.clone())
    }

    pub fn info(&self, thing: ThingRef) -> Option<ThingInfo> {
        #[cfg(test)]
        INFO_BUILDS.with(|builds| builds.set(builds.get() + 1));
        let t = self.w.thing(thing)?;
        let def = self.w.program.def(t.def)?;
        Some(ThingInfo {
            thing,
            parent: t.parent,
            identity: t.identity.clone(),
            name: def.name.clone(),
            template: t.template.and_then(|d| self.w.program.def(d)).map(|d| d.name.clone()),
            file: self.w.program.file_path(t.def),
            mount_seq: t.mount_seq,
        })
    }

    pub fn is_mounted(&self, thing: ThingRef) -> bool {
        self.w.is_mounted(thing)
    }

    pub fn parent(&self, thing: ThingRef) -> Option<ThingRef> {
        self.w.thing(thing)?.parent
    }

    /// A3 derives set metadata from the actual native each source, not its
    /// visible or materialized projection.
    pub(crate) fn semantics_set(&self, thing: ThingRef) -> Option<(usize, usize)> {
        let mut at = Some(thing);
        while let Some(current) = at {
            let record = self.w.thing(current)?;
            let copy = self.w.copy(record.copy)?;
            let slot = self.w.slot(copy.slot)?;
            if self.w.program.def(slot.def).is_some_and(|definition| definition.repeat.is_some()) {
                let index = slot.copies.iter().position(|c| *c == record.copy)?;
                return Some((index + 1, slot.copies.len()));
            }
            at = record.parent;
        }
        None
    }

    pub(crate) fn input_validation(&mut self, host: &mut dyn Host, thing: ThingRef) -> Option<(bool, bool)> {
        if !self.w.is_mounted(thing) {
            return None;
        }
        let mut cx = Self::cx(&mut self.w, host);
        let valid = props::readout(&mut cx, &mut self.g, thing, "input.validation.valid").ok()?;
        let touched = props::readout(&mut cx, &mut self.g, thing, "input.validation.touched").ok()?;
        match (valid, touched) {
            (Value::Boolean(valid), Value::Boolean(touched)) => Some((valid, touched)),
            _ => None,
        }
    }

    pub fn children(&self, thing: ThingRef) -> Vec<ThingRef> {
        self.w.child_things(thing)
    }

    /// The mounted thing with a runtime identity.
    pub fn find(&self, identity: &str) -> Option<ThingRef> {
        self.w.pre_order().into_iter().find(|r| self.w.thing(*r).is_some_and(|t| &*t.identity == identity))
    }

    /// Per-leaf overlay default: source presence comes from the actual
    /// winning property resolver, including modes/templates/spreads.
    pub(crate) fn overlay_trap_default(&mut self, host: &mut dyn Host, thing: ThingRef) -> Option<bool> {
        if !navigation::is_overlay(&self.w, thing) {
            return None;
        }
        let mut cx = Self::cx(&mut self.w, host);
        Some(
            props::winning_line(
                &mut cx,
                &mut self.g,
                thing,
                crate::leaf!("interaction.focus.focus-scope.trap"),
            )
            .is_none(),
        )
    }

    /// A leaf's resolved value (03 §11); `none` for an unmounted thing.
    pub fn leaf(&mut self, host: &mut dyn Host, thing: ThingRef, leaf: Leaf) -> Value {
        let mut cx = Self::cx(&mut self.w, host);
        props::leaf(&mut cx, &mut self.g, thing, leaf).unwrap_or(Value::None)
    }

    /// A typed native readout; this does not turn it into an assignable Leaf.
    pub(crate) fn scene_selected(&mut self, host: &mut dyn Host, thing: ThingRef) -> bool {
        let mut cx = Self::cx(&mut self.w, host);
        matches!(
            props::readout(&mut cx, &mut self.g, thing, "manipulation.selected"),
            Ok(Value::Boolean(true))
        )
    }

    pub(crate) fn scene_text_selection_range(
        &mut self,
        host: &mut dyn Host,
        thing: ThingRef,
    ) -> Option<crate::text::selection::PaintRange> {
        let mut cx = Self::cx(&mut self.w, host);
        let _ = props::readout(&mut cx, &mut self.g, thing, window_range::PATH).ok()?;
        window_range::paint(&mut cx, &mut self.g, thing)
    }

    pub(crate) fn set_text_selection_range(
        &mut self,
        host: &mut dyn Host,
        thing: ThingRef,
        range: Option<crate::text::selection::Range>,
    ) -> bool {
        let mut cx = Self::cx(&mut self.w, host);
        window_range::set(&mut cx, &mut self.g, thing, range)
    }

    /// A scene snapshot tracks mounting through its tree listing, rather
    /// than a reactive dependency on immutable defaults and literal sources.
    /// Dynamic, failing and bind leaves keep ordinary reactive resolution.
    pub(crate) fn scene_leaf(&mut self, host: &mut dyn Host, thing: ThingRef, leaf: Leaf) -> Value {
        self.scene_leaf_read(host, thing, leaf).0
    }

    /// Classifies the dependency at the same time as its value resolves.
    pub(crate) fn scene_leaf_read(
        &mut self,
        host: &mut dyn Host,
        thing: ThingRef,
        leaf: Leaf,
    ) -> (Value, bool) {
        let fixed = self
            .w
            .thing(thing)
            .and_then(|t| self.w.program.def(t.def))
            .is_some_and(|def| def.leaves.slot(leaf).is_none());
        let resource = self.w.thing(thing).is_some_and(|t| {
            !self.w.images.read_nodes(t.mount_seq, leaf).is_empty() || media::paint_node(t, leaf).is_some()
        });
        if fixed {
            let mut cx = Self::cx(&mut self.w, host);
            (props::leaf_info(&mut cx, leaf).default.clone(), leaf.is_bind() || resource)
        } else {
            let mut cx = Self::cx(&mut self.w, host);
            match props::fixed_leaf(&mut cx, thing, leaf) {
                Some(value) => (value, resource),
                None => (props::leaf(&mut cx, &mut self.g, thing, leaf).unwrap_or(Value::None), true),
            }
        }
    }

    /// Presentation is a separate consumer of the same source graph. It
    /// never changes what `leaf` or a source expression reads.
    pub(crate) fn scene_presented_leaf_read(
        &mut self,
        host: &mut dyn Host,
        thing: ThingRef,
        leaf: Leaf,
    ) -> (Value, bool) {
        if !presentation::enabled(&self.w, thing, leaf) {
            return self.scene_leaf_read(host, thing, leaf);
        }
        let mut cx = Self::cx(&mut self.w, host);
        (presentation::read(&mut cx, &mut self.g, thing, leaf).unwrap_or(Value::None), true)
    }
    pub(crate) fn resolve_presented_reads(
        &mut self,
        thing: ThingRef,
        leaves: &[Leaf],
    ) -> Option<ResolvedReads> {
        let owner = self.read_tracker();
        presentation::resolve(&self.w, &mut self.g, owner, thing, leaves)
    }

    pub(crate) fn motion_prepare_appearances(&mut self, host: &mut dyn Host, things: &[ThingRef]) {
        let mut cx = Self::cx(&mut self.w, host);
        presentation::transition::prepare_appearances(&mut cx, &mut self.g, things);
    }
    pub(crate) fn motion_appeared(&mut self, thing: ThingRef) {
        presentation::transition::appeared(&mut self.w, thing);
    }
    pub(crate) fn motion_layout_settled(&mut self, host: &mut dyn Host) -> bool {
        let mut cx = Self::cx(&mut self.w, host);
        presentation::transition::layout_settled(&mut cx, &mut self.g)
    }
    pub(crate) fn motion_begin_frame(&mut self) {
        self.w.layout_updated_frame.clear();
        presentation::frame::begin(&mut self.w.presentations.frames);
    }
    pub(crate) fn motion_painted_frame(
        &mut self,
        host: &mut dyn Host,
        thing: ThingRef,
        rect: presentation::frame::Rect,
        context: presentation::frame::Context,
    ) -> presentation::frame::Rect {
        let mut cx = Self::cx(&mut self.w, host);
        match presentation::frame::painted(&mut cx, &mut self.g, thing, rect, context) {
            Ok(rect) => rect,
            Err(error) => {
                let origin = cx.w.thing_origin(thing);
                cx.w.report(error.code, error.message, origin);
                rect
            }
        }
    }
    pub(crate) fn motion_frame(&mut self, host: &mut dyn Host, time: f64) -> bool {
        let mut cx = Self::cx(&mut self.w, host);
        let changed = presentation::frame(&mut cx, &mut self.g, time);
        navigation::frame(&mut cx, &mut self.g, time) | changed
    }
    pub(crate) fn physical_in_motion(&self, thing: ThingRef) -> bool {
        presentation::physical_in_motion(&self.w, thing)
    }
    pub(crate) fn transform_in_motion(&self, thing: ThingRef) -> bool {
        presentation::transform_in_motion(&self.w, thing)
    }
    pub(crate) fn motion_schedule(&self) -> (bool, Option<f64>) {
        let (motion, due) = presentation::schedule(&self.w);
        let (navigation, next) = navigation::schedule(&self.w);
        (
            motion || navigation,
            match (due, next) {
                (Some(a), Some(b)) => Some(a.min(b)),
                (a, b) => a.or(b),
            },
        )
    }
    pub(crate) fn destination_covered(&self, thing: ThingRef) -> bool {
        navigation::destination_covered(&self.w, thing)
    }
    pub(crate) fn navigation_covered(&self, thing: ThingRef) -> bool {
        navigation::covered(&self.w, thing)
    }
    pub(crate) fn navigation_projection(
        &mut self,
        thing: ThingRef,
        frame: crate::layout::Rect,
        rtl: bool,
        now: f64,
    ) -> (crate::layout::Rect, f64) {
        navigation::project(&mut self.w, thing, frame, rtl, now)
    }

    /// A leaf's effective value (schema/00 §10.2); `none` for an unmounted
    /// thing.
    pub fn effective(&mut self, host: &mut dyn Host, thing: ThingRef, leaf: Leaf) -> Value {
        let mut cx = Self::cx(&mut self.w, host);
        props::effective(&mut cx, &mut self.g, thing, leaf).unwrap_or(Value::None)
    }

    /// Reports a failed deferred request in its layout task (10 §5).
    pub fn focus_failed(&mut self, request: &FocusRequest) {
        self.w.report("R7104", "`focus` has no focusable target.".to_string(), Some(request.origin.clone()));
    }

    /// Resolves a frozen focus operand after reconciliation (06 §2.5).
    pub fn resolve_focus(&mut self, host: &mut dyn Host, request: &FocusRequest) -> Option<ThingRef> {
        use world::FocusOperand;
        match &request.target {
            FocusOperand::Thing(thing) => self.w.is_mounted(*thing).then_some(*thing),
            FocusOperand::Named(target) => {
                names::resolve_frozen(&self.w, target).filter(|thing| self.w.is_mounted(*thing))
            }
            FocusOperand::Identity { id, ancestors } => {
                let mut cx = Self::cx(&mut self.w, host);
                let index = cx.read(&mut self.g, cx.w.id_index).ok()?;
                let reference = ancestors.iter().copied().find(|thing| cx.w.is_mounted(*thing));
                let (target, tie) = names::thing_by_id(cx.w, &index, id, reference);
                if tie {
                    cx.w.report("R7001", "The focus identity lookup found two things at the same distance; the first in tree order was used.".to_string(), Some(request.origin.clone()));
                }
                target
            }
            FocusOperand::Clear | FocusOperand::Missing => None,
        }
    }

    /// A leaf's resolved value when it is a number (a px length included).
    pub fn leaf_number(&mut self, host: &mut dyn Host, thing: ThingRef, leaf: Leaf) -> Option<f64> {
        match self.leaf(host, thing, leaf) {
            Value::Number(x) => Some(x),
            _ => None,
        }
    }

    /// A leaf's resolved value when it is a boolean.
    pub fn leaf_bool(&mut self, host: &mut dyn Host, thing: ThingRef, leaf: Leaf) -> Option<bool> {
        match self.leaf(host, thing, leaf) {
            Value::Boolean(b) => Some(b),
            _ => None,
        }
    }

    /// A leaf's resolved value when it is a text.
    pub fn leaf_text(&mut self, host: &mut dyn Host, thing: ThingRef, leaf: Leaf) -> Option<Rc<str>> {
        match self.leaf(host, thing, leaf) {
            Value::Text(t) => Some(t),
            _ => None,
        }
    }

    /// A leaf's resolved value when it is a symbol (a mode group's choice).
    pub fn leaf_symbol(&mut self, host: &mut dyn Host, thing: ThingRef, leaf: Leaf) -> Option<Rc<str>> {
        match self.leaf(host, thing, leaf) {
            Value::Symbol(s) => Some(s),
            _ => None,
        }
    }

    /// The value `$name` has as seen from a thing's own lines (its aliases and
    /// declarations, then its lexical ancestors', 05 §6.1), else from its
    /// template layer.
    pub fn state(&mut self, host: &mut dyn Host, thing: ThingRef, name: &str) -> Option<Value> {
        let mut cx = Self::cx(&mut self.w, host);
        for layer in [LayerKind::Own, LayerKind::Template] {
            let mut scope = scope::Scope {
                cx: &mut cx,
                g: &mut self.g,
                site: Site::Thing(thing, layer),
                event: None,
                tokens: Default::default(),
            };
            if scope.find_var(name).is_some() {
                return scope.lookup(name).ok();
            }
        }
        None
    }

    /// An explicit current snapshot for inspectors. Language source
    /// Values themselves remain live capabilities and cannot serialize.
    pub fn source_fields(
        &mut self,
        host: &mut dyn Host,
        source: &crate::value::SourceRef,
    ) -> EvalResult<Value> {
        let mut cx = Self::cx(&mut self.w, host);
        sources::fields(&mut cx, &mut self.g, source)
    }

    /// Writes an engine-maintained readout of a thing (07 §5.1). Returns
    /// whether the value changed.
    pub fn set_readout(&mut self, host: &mut dyn Host, thing: ThingRef, path: &str, value: Value) -> bool {
        let Some(path) = crate::schema::readout(path).map(|e| e.path) else { return false };
        let mut cx = Self::cx(&mut self.w, host);
        match props::readout_cell(&mut cx, &mut self.g, thing, path) {
            Some(cell) => transaction::write_kept(cx.w, &mut self.g, cell, value),
            None => false,
        }
    }

    /// Tells the runtime laid-out geometry changed: everything that read a
    /// layout readout recomputes on its next read (07 §7.2 item 4). Returns
    /// whether a layout task should run because a `logic.when` test or a
    /// maintenance input read the geometry (07 §7.3).
    pub fn mark_layout_changed(&mut self, host: &mut dyn Host) -> bool {
        let epoch = self.w.layout_epoch;
        let next = match self.g.read(epoch, &mut NoCompute) {
            Ok(Value::Number(n)) => n + 1.0,
            _ => 1.0,
        };
        transaction::write_kept(&mut self.w, &mut self.g, epoch, Value::Number(next));
        self.has_pending_work(host)
    }

    /// A parameterized readout's source changed. Only its existing readers
    /// become stale; an unread path creates no cell or work.
    pub fn mark_readout_changed(&mut self, path: &str) -> bool {
        let Some(&epoch) = self.w.readout_epochs.get(path) else { return false };
        let next = match self.g.read(epoch, &mut NoCompute) {
            Ok(Value::Number(n)) => n + 1.0,
            _ => 1.0,
        };
        transaction::write_kept(&mut self.w, &mut self.g, epoch, Value::Number(next))
    }

    /// Whether the next check point has work: a maintenance input changed
    /// or a `logic.when` test went stale since the last task (for example
    /// after `set_readout`).
    pub fn has_pending_work(&mut self, host: &mut dyn Host) -> bool {
        let mut cx = Self::cx(&mut self.w, host);
        task::pending_work(&mut cx, &mut self.g)
    }

    pub(crate) fn selection_anchor(&self, scope: ThingRef) -> Option<ThingRef> {
        self.w.selections.anchor(scope).filter(|anchor| self.w.is_mounted(*anchor))
    }

    pub(crate) fn set_selection_anchor(&mut self, scope: ThingRef, anchor: Option<ThingRef>) {
        if self.w.is_mounted(scope) {
            let anchor = anchor.filter(|anchor| self.w.is_mounted(*anchor));
            self.w.selections.set_anchor(scope, anchor);
        }
    }

    /// Where a bind leaf of a thing takes its value from.
    pub fn bind_source(&mut self, host: &mut dyn Host, thing: ThingRef, leaf: Leaf) -> BindSource {
        let mut cx = Self::cx(&mut self.w, host);
        props::source_kind(&mut cx, &mut self.g, thing, leaf)
    }

    /// A built-in's write to a bind leaf (schema/00 §9.2): to the line's
    /// lvalue when two-way, to the engine's cell when uncontrolled, even
    /// when a handler released the leaf earlier in the transaction (07 §4.1
    /// item 4). When one-way, the engine holds an `edge` leaf's new value
    /// until its source gives another, and drops a `held` leaf's. Built-in
    /// writes belong to no savepoint (06 §4.5).
    pub fn builtin_write(
        &mut self,
        host: &mut dyn Host,
        thing: ThingRef,
        leaf: Leaf,
        value: Value,
    ) -> EvalResult<bool> {
        let mut cx = Self::cx(&mut self.w, host);
        let g = &mut self.g;
        props::builtin_write(&mut cx, g, thing, leaf, value)
    }

    /// Whether every leaf of `thing` read so far would read the same again:
    /// none of their values is stale (07 §5.3). A thing none of whose
    /// leaves was read yet is not current.
    pub fn leaves_current(&self, thing: ThingRef) -> bool {
        self.w.thing(thing).is_some_and(|t| {
            t.leaves.read()
                && t.leaves.values().all(|&id| self.g.contains(id) && !self.g.is_stale(id))
                && t.readouts
                    .get("manipulation.selected")
                    .is_none_or(|&id| self.g.contains(id) && !self.g.is_stale(id))
        })
    }

    /// Changes when state, structure or any engine-written value may have
    /// changed: while it stays the same, every leaf reads as before.
    pub fn changes(&self) -> u64 {
        self.g.changes()
    }

    /// A mark for `leaves_unchanged_since`: the reactive graph's clock.
    pub fn mark(&self) -> u64 {
        self.g.clock()
    }

    /// Whether the mounted tree, including sibling order, kept its structure.
    pub fn structure_unchanged_since(&self, mark: u64) -> bool {
        self.g.unchanged_since(self.w.structure, mark)
    }

    /// Whether every leaf of `thing` read so far has kept the value it had
    /// at `mark`, whoever read it since: none is stale and none changed
    /// after the mark. A thing none of whose leaves was read yet has not,
    /// and neither has one whose first read since it mounted, or since its
    /// nodes were last removed, came after the mark.
    pub fn leaves_unchanged_since(&self, thing: ThingRef, mark: u64) -> bool {
        self.w.thing(thing).is_some_and(|t| {
            t.leaves.read()
                && t.leaves.values().all(|&id| self.g.unchanged_since(id, mark))
                && self.w.images.owner_reads(t.mount_seq).all(|id| self.g.unchanged_since(id, mark))
                && media::paint_node(t, crate::leaf!("content.video.source"))
                    .is_none_or(|id| self.g.unchanged_since(id, mark))
                && t.readouts.get("manipulation.selected").is_none_or(|&id| self.g.unchanged_since(id, mark))
        })
    }

    #[cfg(test)]
    pub(crate) fn take_fixed_checks() -> usize {
        FIXED_CHECKS.with(|count| count.replace(0))
    }

    /// Whether one consumer's resolved leaves kept their results at `mark`.
    pub fn read_leaves_unchanged_since(&self, thing: ThingRef, leaves: &[Leaf], mark: u64) -> bool {
        let Some(t) = self.w.thing(thing) else { return false };
        let Some(def) = self.w.program.def(t.def) else { return false };
        let Some(copy) = self.w.copy(t.copy) else { return false };
        let presence = t.leaves.presence().or(copy.mounted);
        if presence.is_some_and(|id| !self.g.unchanged_since(id, mark)) {
            return false;
        }
        leaves.iter().all(|&leaf| {
            #[cfg(test)]
            READ_SLOT_CHECKS.with(|checks| checks.set(checks.get() + 1));
            if self.w.images.read_nodes(t.mount_seq, leaf).iter().any(|&id| !self.g.unchanged_since(id, mark))
                || media::paint_node(t, leaf).is_some_and(|id| !self.g.unchanged_since(id, mark))
            {
                return false;
            }
            if leaf == crate::leaf!("content.text.selection.enabled")
                && [window_range::PATH, window_range::SIGNAL]
                    .iter()
                    .any(|path| t.readouts.get(path).is_some_and(|id| !self.g.unchanged_since(*id, mark)))
            {
                return false;
            }
            if leaf == crate::leaf!("manipulation.selectable")
                && t.readouts
                    .get("manipulation.selected")
                    .is_some_and(|id| !self.g.unchanged_since(*id, mark))
            {
                return false;
            }
            match def.leaves.slot(leaf) {
                Some(slot) => {
                    let fixed = self
                        .w
                        .fixed_leaves
                        .get(t.def.0 as usize)
                        .and_then(|leaves| leaves.get(slot))
                        .and_then(Option::as_ref)
                        .is_some_and(Option::is_some);
                    #[cfg(test)]
                    if fixed {
                        FIXED_CHECKS.with(|count| count.set(count.get() + 1));
                    }
                    fixed || t.leaves.get(slot).is_some_and(|id| self.g.unchanged_since(id, mark))
                }
                None => true,
            }
        })
    }

    /// Resolves dependency handles once, after the consumer has read its values.
    /// No values are evaluated; an unread dynamic leaf cannot be retained.
    ///
    /// The handles' nodes report `thing` through `take_touched` whenever
    /// they may read differently than now, so a consumer need not check an
    /// unreported thing's handles again.
    pub fn resolve_read_leaves(&mut self, thing: ThingRef, leaves: &[Leaf]) -> Option<ResolvedReads> {
        let t = self.w.thing(thing)?;
        let def = self.w.program.def(t.def)?;
        let copy = self.w.copy(t.copy)?;
        let fixed = self.w.fixed_leaves.get(t.def.0 as usize);
        let mut nodes = Vec::with_capacity(leaves.len());
        for &leaf in leaves {
            #[cfg(test)]
            READ_SLOT_CHECKS.with(|checks| checks.set(checks.get() + 1));
            nodes.extend_from_slice(self.w.images.read_nodes(t.mount_seq, leaf));
            nodes.extend(media::paint_node(t, leaf));
            if leaf == crate::leaf!("content.text.selection.enabled") {
                nodes.extend(
                    [window_range::PATH, window_range::SIGNAL]
                        .iter()
                        .filter_map(|path| t.readouts.get(path))
                        .copied(),
                );
            }
            if leaf == crate::leaf!("manipulation.selectable")
                && let Some(&node) = t.readouts.get("manipulation.selected")
            {
                nodes.push(node);
            }
            let Some(slot) = def.leaves.slot(leaf) else { continue };
            if fixed.and_then(|leaves| leaves.get(slot)).and_then(Option::as_ref).is_some_and(Option::is_some)
            {
                continue;
            }
            nodes.push(t.leaves.get(slot)?);
        }
        nodes.sort_unstable();
        nodes.dedup();
        let presence = t.leaves.presence().or(copy.mounted);
        for &id in nodes.iter().chain(&presence) {
            self.g.set_owner(id, thing.index);
        }
        Some(ResolvedReads { owner: self.w.read_owner.clone(), thing, presence, nodes })
    }

    /// Which reads `take_touched` reports for: this runtime's own. While
    /// a holder keeps it, no other runtime's tracker is the same.
    pub fn read_tracker(&self) -> Rc<()> {
        self.w.read_owner.clone()
    }

    /// The place (`ThingRef::index`) of every thing some of whose
    /// resolved handles (`resolve_read_leaves`) may read differently since
    /// this retainer's last call, each once; `thing_at` names its thing
    /// now. Every living retainer hears every report, wherever the runtime
    /// moves; a retainer's first call starts its reports.
    pub fn take_touched(&mut self, reports: &Reports) -> Vec<u32> {
        read_reports::take_touched(&mut self.w, &mut self.g, reports)
    }

    /// The `lifecycle.layout` candidates the world keeps.
    #[cfg(test)]
    pub(crate) fn layout_candidates(&self) -> usize {
        self.w.layout_handlers.len()
    }

    /// The things lifecycle events visited since the last call.
    #[cfg(test)]
    pub(crate) fn take_lifecycle_visits() -> usize {
        dispatch::take_lifecycle_visits()
    }

    /// Neutral observation of the existing native sibling-prefix counter.
    #[cfg(test)]
    pub(crate) fn take_lifecycle_order_scans() -> usize {
        world::take_order_scans()
    }

    /// The retainers whose reports `take_touched` keeps.
    #[cfg(test)]
    pub(crate) fn report_count(&self) -> usize {
        self.w.reports.len()
    }

    /// The mounted thing at a place, if any.
    pub fn thing_at(&self, index: u32) -> Option<ThingRef> {
        let entry = self.w.things.get(index as usize).filter(|e| e.rec.is_some())?;
        Some(ThingRef { index, generation: entry.generation })
    }

    /// Validates retained handles without resolving their schema slots again.
    /// Presence is read afresh because an intervening read can create its cell.
    pub fn resolved_reads_unchanged_since(&self, reads: &ResolvedReads, thing: ThingRef, mark: u64) -> bool {
        #[cfg(test)]
        RESOLVED_CHECKS.with(|checks| checks.set(checks.get() + 1));
        if !Rc::ptr_eq(&self.w.read_owner, &reads.owner) || reads.thing != thing {
            return false;
        }
        let Some(t) = self.w.thing(thing) else { return false };
        let Some(copy) = self.w.copy(t.copy) else { return false };
        let presence = t.leaves.presence().or(copy.mounted);
        presence == reads.presence
            && presence.is_none_or(|id| self.g.unchanged_since(id, mark))
            && reads.nodes.iter().all(|&id| self.g.unchanged_since(id, mark))
    }

    #[cfg(test)]
    pub(crate) fn take_info_builds() -> usize {
        INFO_BUILDS.with(|builds| builds.replace(0))
    }

    #[cfg(test)]
    pub(crate) fn take_resolved_checks() -> usize {
        RESOLVED_CHECKS.with(|checks| checks.replace(0))
    }

    #[cfg(test)]
    pub(crate) fn take_read_slot_checks() -> usize {
        READ_SLOT_CHECKS.with(|checks| checks.replace(0))
    }

    /// Keeps consumer dependencies except immutable defaults and successful
    /// fixed scene resolutions. Binds and unproven resolutions stay reactive.
    pub(crate) fn retain_read_leaves(&self, thing: ThingRef, leaves: &mut Vec<Leaf>) {
        self.retain_read_inputs(thing, leaves, false);
    }
    pub(crate) fn retain_presented_reads(&self, thing: ThingRef, leaves: &mut Vec<Leaf>) {
        self.retain_read_inputs(thing, leaves, true);
    }
    fn retain_read_inputs(&self, thing: ThingRef, leaves: &mut Vec<Leaf>, presented: bool) {
        let Some(t) = self.w.thing(thing) else { return };
        let Some(def) = self.w.program.def(t.def) else { return };
        let fixed = self.w.fixed_leaves.get(t.def.0 as usize);
        leaves.retain(|leaf| {
            let tracked = (*leaf == crate::leaf!("content.text.selection.enabled")
                && t.readouts.contains_key("content.text.selection.range"))
                || (*leaf == crate::leaf!("manipulation.selectable")
                    && t.readouts.contains_key("manipulation.selected"))
                || (presented && presentation::has_node(&self.w, thing, *leaf))
                || leaf.is_bind()
                || !self.w.images.read_nodes(t.mount_seq, *leaf).is_empty()
                || media::paint_node(t, *leaf).is_some()
                || def.leaves.slot(*leaf).is_some_and(|slot| {
                    !fixed
                        .and_then(|leaves| leaves.get(slot))
                        .and_then(Option::as_ref)
                        .is_some_and(Option::is_some)
                });
            #[cfg(test)]
            if !tracked {
                DISCARDED_READS.with(|count| count.set(count.get() + 1));
            }
            tracked
        });
    }

    #[cfg(test)]
    pub(crate) fn take_discarded_reads() -> usize {
        DISCARDED_READS.with(|count| count.replace(0))
    }

    /// Runtime diagnostics since the last call, in the order they occurred.
    pub fn take_diagnostics(&mut self) -> Vec<Diagnostic> {
        std::mem::take(&mut self.w.diagnostics)
    }

    /// The persistence store: address → blob (04 §3.3).
    pub fn store(&self) -> &BTreeMap<[u8; 32], Vec<u8>> {
        &self.w.store
    }

    /// The storage snapshot to launch again from.
    pub fn storage_snapshot(&self) -> Vec<([u8; 32], Vec<u8>)> {
        self.w.store.iter().map(|(k, v)| (*k, v.clone())).collect()
    }

    /// The program the runtime runs.
    pub fn program(&self) -> &Program {
        &self.w.program
    }

    /// The definition a thing instantiates.
    pub fn def(&self, thing: ThingRef) -> Option<DefId> {
        self.w.thing(thing).map(|t| t.def)
    }

    /// The leaves whose path starts with `prefix` that a property line of
    /// a thing can assign, in its template or its own layer; each other such
    /// leaf that is not a bind leaf reads its schema default. `None` when a
    /// spread can assign any of them, or the thing is not mounted.
    pub fn assigned(&self, thing: ThingRef, prefix: &str) -> Option<Vec<Leaf>> {
        let t = self.w.thing(thing)?;
        let program = &self.w.program;
        let mut out = Vec::new();
        for d in [t.template, Some(t.def)].into_iter().flatten().filter_map(|d| program.def(d)) {
            if d.layer.spread.is_some() {
                return None;
            }
            for line in &d.layer.props {
                let composite = line.composite.iter().map(|target| target.leaf);
                for leaf in line.whole.iter().copied().chain(composite) {
                    if leaf.path().starts_with(prefix) && !out.contains(&leaf) {
                        out.push(leaf);
                    }
                }
            }
        }
        Some(out)
    }

    /// Whether a thing has a handler line for the ontology event `path`,
    /// with any filter arguments, in its template or its own layer.
    pub fn handles(&self, thing: ThingRef, path: &str) -> bool {
        let Some(t) = self.w.thing(thing) else { return false };
        let program = &self.w.program;
        [t.template, Some(t.def)].into_iter().flatten().filter_map(|d| program.def(d)).any(|d| {
            d.layer.handlers.iter().any(
                |line| matches!(&line.kind, crate::compile::HandlerKind::Event { path: p, .. } if *p == path),
            )
        })
    }
}

/// `expand(document, root, scope)` (05 §15.9, 08 §9.1): the root's
/// list of `desen::CanvasNode` copies and the bytes of canonical text compiled for it,
/// 0 when a cache had the document compiled. No engine calls it, so missing
/// `scope.environment` fields take DEFAULT_ENVIRONMENT (07 §17).
pub fn expand(document: &Value, root: &str, scope: &Value) -> EvalResult<(Value, u64)> {
    canvas::expand(document, root, scope, None, None).map(|(node, bytes, _)| (node, bytes))
}

/// `examples(document, root)` (05 §15.9, 08 §9.5 item 1): the names of the
/// root's examples and the bytes of canonical text compiled for them, 0
/// when a cache had the document compiled.
pub fn examples(document: &Value, root: &str) -> EvalResult<(Value, u64)> {
    canvas::examples(document, root)
}

/// A computation stand-in for reading cells outside any evaluation.
struct NoCompute;

impl crate::reactive::Compute<Value, EvalError, Rc<str>> for NoCompute {
    fn compute(
        &mut self,
        _graph: &mut G,
        _node: crate::reactive::NodeId,
    ) -> Result<Value, crate::reactive::ReadError<EvalError>> {
        Err(crate::reactive::ReadError::Removed)
    }
}

/// Writes the environment readouts, each in its own cell: a value that
/// reads one field does not recompute when another changes.
fn write_environment(cx: &mut Cx<'_>, g: &mut G, env: &EnvironmentValues) {
    for (path, value) in globals::environment_readouts(env) {
        match cx.w.globals.get(path).copied() {
            Some(cell) => {
                transaction::write_kept(cx.w, g, cell, value);
            }
            None => {
                let cell = g.cell(value);
                cx.w.globals.insert(path, cell);
            }
        }
    }
    cx.w.environment_values = Some(env.clone());
}

fn current_environment(cx: &mut Cx<'_>, _g: &mut G) -> EnvironmentValues {
    cx.w.environment_values.clone().unwrap_or_else(globals::default_environment)
}

fn apply_update(env: &mut EnvironmentValues, update: &EnvironmentUpdate) {
    macro_rules! set {
        ($($field:ident),*) => {
            $(if let Some(value) = &update.$field { env.$field = value.clone(); })*
        };
    }
    set!(
        viewport,
        density,
        pointer,
        touch,
        hover,
        keyboard,
        modality,
        os,
        shell,
        color_scheme,
        locale,
        direction,
        time_zone,
        reduced_motion,
        reduced_transparency,
        contrast,
        text_scale,
        window_focused,
        fullscreen,
        multi_click,
        key_repeat,
        caret_blink,
        scroll_line,
        suspended,
        clipboard_formats,
        permissions
    );
}

#[cfg(test)]
mod tests;

pub mod images;
