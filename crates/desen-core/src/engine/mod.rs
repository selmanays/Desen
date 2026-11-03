//! The engine instance a shell drives with the message stream (spec 09 §4–§6,
//! 07 §2).
//!
//! [`Engine::send`] takes every shell message. `load` is answered at once
//! with its `load-result`; `launch`, inputs, environment changes, responses
//! and data wait in the [`stream::Stream`] until a `tick`, which runs one
//! frame (07 §2.2): a task per queued message in stream order, the layout
//! phase, paint, and the tick's outputs (09 §5.1).
//!
//! The running package is reached through [`program::Program`]: input
//! routing ([`input`]) runs tasks and dispatches events through it, and
//! the frame pipeline ([`pipeline`], [`draw`]) reads the top layer's things
//! and their leaves through its [`scene::Scene`] side and writes the layout
//! readouts back. [`semantics`] keeps the semantics tree the shell has and
//! makes each frame's diff of it.

mod canvas;
pub mod cursor;
pub mod draw;
pub(crate) mod embedded_semantics;
pub mod facts;
mod frozen;
mod ghost;
pub mod hit;
pub mod input;
pub(crate) mod input_boundary;
mod links;
pub mod load;
pub mod package;
pub mod pipeline;
pub mod program;
mod resizing;
pub mod running;
pub mod scene;
pub mod semantics;
pub mod stream;
pub mod style;
pub mod text;
mod text_handles;
pub mod tree;
mod vector;
pub(crate) mod window_focus;
mod window_tab;

use desen_frame::{
    Cursor, EnvironmentUpdate, EnvironmentValues, InputKind, InputResult, LoadFailure, LoadResult, Message,
    MessageBody, Request, RuntimeDiagnostic, Schedule, Severity, TickOutput,
};

use crate::compile::CompileError;
use crate::diag::{self, Diagnostic};
use crate::interaction::pointer::ClaimKind;
use crate::layout::{self, Point};
use crate::runtime::THING_DEPTH;

use self::draw::{Editing, device_size};
use self::hit::hit_test;
use self::input::{Cx, InputState, TaskOut};
use self::load::{LoadError, LoadedDocument, load_document};
use self::pipeline::{LayoutTask, PhaseReport, Pipeline, View};
use self::program::{Inert, Program};
use self::scene::{Geometry, Scene, SceneThing, ThingId};
use self::semantics::Semantics;
use self::stream::{Queued, Stream};

/// DEFAULT_ENVIRONMENT (07 §17): what an engine lays out with until
/// `launch` brings the shell's values.
pub use crate::runtime::globals::default_environment;

/// DIAGNOSTICS_PER_FRAME (07 §16): runtime diagnostics one frame reports.
pub const DIAGNOSTICS_PER_FRAME: usize = 100;

/// The core's answer to one message (the shell's `Core` boundary).
#[derive(Debug, Clone, PartialEq)]
pub enum Reply {
    /// Messages other than `load` and `tick` are answered by a later tick.
    None,
    Load(LoadResult),
    Tick(Box<TickOutput>),
}

/// Where the engine is in its life (07 §2.1 item 4, §11).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    /// Waiting for a `load` that succeeds.
    Empty,
    /// Loaded; waiting for `launch`.
    Loaded,
    /// A `launch` is queued for the next tick.
    Launching,
    Launched,
}

/// The program of an engine that has loaded nothing: no things.
struct Nothing;

impl Scene for Nothing {
    fn things(&mut self, out: &mut Vec<SceneThing>) {
        out.clear();
    }

    fn leaf(
        &mut self,
        _geometry: &Geometry<'_>,
        _thing: ThingId,
        _leaf: crate::schema::Leaf,
    ) -> crate::value::Value {
        crate::value::Value::None
    }

    fn set_readout(
        &mut self,
        _geometry: &Geometry<'_>,
        _thing: ThingId,
        _path: &str,
        _value: crate::value::Value,
    ) -> bool {
        false
    }

    fn layout_changed(&mut self, _geometry: &Geometry<'_>) -> bool {
        false
    }
}

type ClockSnapshot = (Vec<crate::runtime::ClockTimer>, Vec<crate::runtime::ActionTimer>, Option<(u64, f64)>);

/// One engine instance: a running package behind the message stream.
pub struct Engine {
    phase: Phase,
    embedded_depth: usize,
    embedded_sources: crate::runtime::library_sources::EmbeddedSources,
    frame_context: Option<Box<crate::paint::FrameContext>>,
    embedded: crate::runtime::library_live::Instances,
    source_update: Option<(crate::value::Record, crate::value::Record)>,
    source_clocks: Option<ClockSnapshot>,
    source_contacts: std::collections::BTreeMap<u64, crate::runtime::library_live::SourceOwner>,
    source_drop: Option<crate::runtime::library_live::SourceOwner>,
    stream: Stream,
    /// The document of the last successful `load`.
    document: Option<LoadedDocument>,
    program: Box<dyn Program>,
    environment: EnvironmentValues,
    /// The shell's own cursors (09 §4.3 item 5).
    cursors: Vec<Cursor>,
    pipeline: Pipeline,
    input: InputState,
    semantics: Semantics,
    embedded_semantics: Option<Box<embedded_semantics::Composition>>,
    /// Independent source reports for tasks after the frame was painted.
    after_paint_reports: crate::runtime::Reports,
    /// Something a frame shows may have changed since the last paint.
    dirty: bool,
    /// The cursor last requested (09 §5.8 item 1).
    cursor: Option<Cursor>,
    /// The scene version and editing state the last paint showed.
    drawn: Option<(Option<u64>, Option<Editing>)>,
    /// Engine-held visuals changed (a scrollbar's hover): paint even when
    /// the scene did not change.
    repaint: bool,
    /// Inputs dropped before `launch`, reported unconsumed by the next tick.
    dropped: Vec<u64>,
    diagnostics: Vec<Diagnostic>,
}

impl Default for Engine {
    fn default() -> Self {
        Engine::new()
    }
}

impl Engine {
    #[cfg(test)]
    pub(crate) fn oracle_materialize_declarations(&mut self) {
        self.program.oracle_materialize_declarations();
        self.embedded.oracle_materialize_declarations();
    }

    #[cfg(test)]
    pub(crate) fn oracle_evict_caches(&mut self) {
        self.program.oracle_evict_caches();
        self.pipeline.oracle_evict_caches();
        self.semantics.oracle_evict_caches();
        self.embedded.oracle_evict_caches();
    }

    pub fn new() -> Self {
        let environment = default_environment();
        Engine {
            phase: Phase::Empty,
            embedded_depth: 0,
            embedded_sources: Default::default(),
            frame_context: None,
            embedded: Default::default(),
            source_update: None,
            source_clocks: None,
            source_contacts: Default::default(),
            source_drop: None,
            stream: Stream::new(),
            document: None,
            program: Box::new(Inert(Nothing)),
            input: InputState::new(&environment),
            environment,
            cursors: Vec::new(),
            pipeline: Pipeline::new(),
            semantics: Semantics::new(),
            embedded_semantics: None,
            after_paint_reports: crate::runtime::Reports::new(),
            dirty: false,
            cursor: None,
            drawn: None,
            repaint: false,
            dropped: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    pub(crate) fn set_frame_context(&mut self, context: crate::paint::FrameContext) {
        self.repaint |= self.pipeline.builder.set_context(Some(context));
        match &mut self.frame_context {
            Some(given) => **given = context,
            None => self.frame_context = Some(Box::new(context)),
        }
    }

    pub(crate) fn capture_frame(
        &mut self,
        frame: desen_frame::Frame,
    ) -> Result<crate::paint::FrameSnapshot, crate::paint::CaptureError> {
        self.pipeline.builder.capture(frame)
    }

    pub(crate) fn recontextualize_frame(
        &mut self,
        context: crate::paint::FrameContext,
    ) -> Result<Option<crate::paint::FrameSnapshot>, crate::paint::CaptureError> {
        if self.frame_context.as_deref() == Some(&context) {
            return Ok(None);
        }
        let repaint = self.repaint;
        self.set_frame_context(context);
        for (thing, error) in self.embedded.recontextualize(context) {
            self.frame_composition_error(thing, error);
        }
        let frame = self.pipeline.recontextualize_frames(&view_of(&self.environment), self.embedded.frames());
        // The context-only rebuild consumed no pending source transaction or repaint task.
        self.repaint = repaint;
        frame.map(|frame| self.capture_frame(frame)).transpose()
    }

    fn frame_composition_error(&mut self, thing: ThingId, error: crate::paint::CaptureError) {
        let mut diagnostic = Diagnostic::new("R7011", format!("Frame composition failed: {error:?}"));
        diagnostic.identity = self.program.identity(thing).map(|identity| identity.to_string());
        self.diagnostics.push(diagnostic);
    }

    fn source_frame_contexts(&mut self, prepared: &draw::PreparedPaint) {
        let contexts: Vec<_> = self
            .embedded
            .frame_things()
            .filter_map(|thing| {
                self.pipeline.source_frame_context(prepared, thing).map(|context| (thing, context))
            })
            .collect();
        for (thing, context) in contexts {
            self.embedded.set_frame_context(thing, context);
        }
    }

    pub(crate) fn share_frame_ids(&mut self, ids: &crate::paint::FrameIds) -> bool {
        if !self.pipeline.builder.share_ids(ids) {
            return false;
        }
        if self.program.uses_media() {
            self.program.bind_media_frame_ids(ids);
        }
        true
    }

    pub(crate) fn set_window_context(
        &mut self,
        parent: &window_focus::Context,
        owner: crate::runtime::library_live::SourceOwner,
        enabled: bool,
    ) {
        if self.input.window.bind_child(parent, owner, enabled) {
            self.bind_announcements();
        }
    }

    pub(crate) fn project_window_path(
        &mut self,
        path: &[crate::runtime::library_live::SourceOwner],
        cause: window_focus::Cause,
        out: &mut TickOutput,
    ) {
        if self.input.window_projection_needed(&self.pipeline) {
            let mut task = TaskOut::default();
            {
                let mut cx = Cx {
                    program: &mut *self.program,
                    pipeline: &self.pipeline,
                    env: &self.environment,
                    t: cause.time,
                    out: &mut task,
                    boundary: None,
                };
                self.input.project_window_task(&mut cx, cause);
            }
            self.dirty = true;
            out.schedule.vsync = true;
            self.finish_task(task, cause.time, out);
        }
        if let Some((owner, rest)) = path.split_first() {
            self.embedded.project_window_path(*owner, rest, cause, out);
        }
    }

    pub(crate) fn commit_window_path(
        &mut self,
        path: &[crate::runtime::library_live::SourceOwner],
        time: f64,
        out: &mut TickOutput,
    ) {
        if let Some((owner, rest)) = path.split_first() {
            self.embedded.commit_window_path(*owner, rest, time, out);
        } else {
            let mut task = TaskOut::default();
            {
                let mut cx = Cx {
                    program: &mut *self.program,
                    pipeline: &self.pipeline,
                    env: &self.environment,
                    t: time,
                    out: &mut task,
                    boundary: None,
                };
                self.input.commit_window_task(&mut cx, program::TaskKind::Input { activation: true });
            }
            self.dirty = true;
            self.finish_task(task, time, out);
        }
    }

    pub(crate) fn project_assistive_path(
        &mut self,
        path: &[crate::runtime::library_live::SourceOwner],
        time: f64,
        out: &mut TickOutput,
    ) {
        let mut task = TaskOut::default();
        {
            let mut cx = Cx {
                program: &mut *self.program,
                pipeline: &self.pipeline,
                env: &self.environment,
                t: time,
                out: &mut task,
                boundary: None,
            };
            self.input.project_assistive_task(&mut cx);
        }
        self.finish_task(task, time, out);
        if let Some((owner, rest)) = path.split_first() {
            self.embedded.project_assistive_path(*owner, rest, time, out);
        }
    }

    fn project_window_changes(&mut self, out: &mut TickOutput) {
        for (old, new, time) in self.input.window.take_assistive_changes() {
            if let Some(old) = old {
                self.project_assistive_path(&old.scope, time, out);
            }
            if let Some(new) = new {
                self.project_assistive_path(&new.scope, time, out);
            }
        }
        for change in self.input.window.take_changes() {
            if let Some(old) = &change.old {
                self.project_window_path(&old.scope, change.cause, out);
            }
            if let Some(new) = &change.new {
                self.project_window_path(&new.scope, change.cause, out);
            }
        }
    }

    pub(crate) fn set_package_fonts(
        &mut self,
        fonts: &crate::text::package::PackageFonts,
        memory: crate::base::memory::Memory,
    ) -> Result<(), crate::text::FontError> {
        self.pipeline.install_package_fonts(fonts, memory)
    }

    /// Actual retained font allocations in this engine (not RSS or text cache).
    pub fn font_memory_bounds(&self) -> (usize, usize) {
        self.pipeline.measurer.as_ref().map_or((0, 0), crate::text::TextMeasurer::font_memory_bounds)
    }

    pub(crate) fn set_embedded_sources(&mut self, sources: crate::runtime::library_sources::EmbeddedSources) {
        self.embedded_sources = sources;
    }
    pub(crate) fn set_source_system(&mut self, allow: bool) {
        self.program.source_system(allow);
    }

    pub(crate) fn source_reload_state(&self) -> Result<crate::runtime::ReloadState, Vec<Diagnostic>> {
        self.program.reload_state()
    }
    pub(crate) fn set_source_modes(&mut self, modes: crate::value::Record) {
        self.program.source_modes(modes);
    }
    pub(crate) fn set_source_samples(&mut self, options: crate::runtime::SampleOptions) {
        self.program.source_samples(options);
    }
    pub(crate) fn take_source_notifications(&mut self) -> Vec<crate::runtime::SourceNotification> {
        self.program.take_source_notifications()
    }
    pub(crate) fn set_source_options(
        &mut self,
        parameters: crate::value::Record,
        modes: crate::value::Record,
    ) {
        self.source_update = Some((parameters, modes));
    }
    pub(crate) fn tick_source(&mut self, t: f64) -> (TickOutput, Vec<Diagnostic>) {
        let t = self.stream.clamp_time(t);
        self.tick_core(t)
    }
    /// Native child frames for the compositor, keyed by the real host mount serial.
    pub fn embedded_frames(&self) -> impl Iterator<Item = (ThingId, &crate::paint::FrameSnapshot)> {
        self.embedded.frames()
    }
    pub fn embedded_depth(&self) -> usize {
        self.embedded_depth
    }
    pub(crate) fn set_embedded_depth(&mut self, depth: usize) {
        self.embedded_depth = depth;
    }

    /// An engine that runs `program` instead of a loaded package: it takes
    /// `launch` without a `load`.
    pub fn with_program(program: Box<dyn Program>) -> Self {
        let mut engine = Engine { phase: Phase::Loaded, program, ..Engine::new() };
        engine.bind_media_frame_ids();
        engine.bind_announcements();
        engine
    }

    fn bind_media_frame_ids(&mut self) {
        if self.program.uses_media() {
            self.program.bind_media_frame_ids(&self.pipeline.builder.ids());
        }
    }

    /// An engine that draws `scene` without behavior (see
    /// [`program::Inert`]). Headless drawing tests run this way.
    fn bind_announcements(&mut self) {
        if self.input.window.needs_semantic_ledger()
            && let Some(ledger) = self.program.semantic_journal_accountant()
        {
            self.input.window.semantic_ledger(ledger);
        }

        if self.program.uses_announcements() {
            let window = self.input.window.clone();
            self.program.set_announcement_sink(std::rc::Rc::new(move |notices| window.announce(notices)));
        }
    }

    pub fn with_scene<S: Scene + 'static>(scene: S) -> Self {
        Engine::with_program(Box::new(Inert(scene)))
    }

    /// The document of the last successful `load`.
    pub fn document(&self) -> Option<&LoadedDocument> {
        self.document.as_ref()
    }

    /// The environment as the last `launch` and `environment` messages set it.
    pub fn environment(&self) -> &EnvironmentValues {
        &self.environment
    }

    /// The frame pipeline: the settled layout and the last paint.
    pub fn pipeline(&self) -> &Pipeline {
        &self.pipeline
    }

    /// The focused thing (06 §7).
    pub fn focused(&self) -> Option<ThingId> {
        self.input.window.focused().map(crate::interaction::focus::FocusTarget::thing)
    }

    /// The runtime identity of a listed thing (08 §6.2).
    pub fn identity(&self, thing: ThingId) -> Option<std::rc::Rc<str>> {
        self.program.identity(thing)
    }

    /// The listed thing with a runtime identity.
    pub fn find(&self, identity: &str) -> Option<ThingId> {
        self.pipeline.things().find(|&t| self.program.identity(t).is_some_and(|i| &*i == identity))
    }

    /// A thing's settled border box in viewport px (G13).
    pub fn bounds(&self, thing: ThingId) -> Option<layout::Rect> {
        if self.program.mounted(thing) == Some(false) {
            return None;
        }
        self.pipeline.geometry().bounds(thing, scene::Space::Viewport).ok()
    }

    /// The value `$name` has as seen from the listed thing with a runtime
    /// identity (05 §6.1): a program's state, read outside the protocol, as
    /// a test reads what a run left. A derived value not read since its
    /// inputs changed is computed for the read.
    pub fn state(&mut self, identity: &str, name: &str) -> Option<crate::value::Value> {
        let thing = self.find(identity)?;
        self.program.state(&self.pipeline.geometry(), thing, name)
    }

    /// Reads the current fields of a live source through its owning program.
    /// The opaque capability is validated by the runtime, never reconstructed.
    pub fn source_fields(
        &mut self,
        source: &crate::value::SourceRef,
    ) -> crate::eval::env::EvalResult<crate::value::Value> {
        self.program.source_fields(&self.pipeline.geometry(), source)
    }

    /// Takes one message (09 §4).
    pub fn send(&mut self, message: Message) -> Reply {
        match message.body {
            MessageBody::Load(load) => {
                self.stream.clamp_time(message.t);
                match self.phase {
                    // A successful load is final (09 §4.2 item 1).
                    Phase::Loaded | Phase::Launching | Phase::Launched => Reply::None,
                    Phase::Empty => Reply::Load(self.load(&load)),
                }
            }
            MessageBody::Tick => {
                let t = self.stream.clamp_time(message.t);
                Reply::Tick(Box::new(self.tick(t)))
            }
            MessageBody::Launch(_) => {
                if self.phase == Phase::Loaded {
                    self.phase = Phase::Launching;
                    self.stream.push(message);
                }
                Reply::None
            }
            _ => {
                match self.phase {
                    Phase::Launching | Phase::Launched => self.stream.push(message),
                    // Messages before `launch` are ignored (07 §2.1 item 4).
                    Phase::Empty | Phase::Loaded => {
                        self.stream.clamp_time(message.t);
                        if let MessageBody::Input(input) = &message.body {
                            self.dropped.push(input.id);
                        }
                    }
                }
                Reply::None
            }
        }
    }

    /// The load steps (09 §7.3): archive, header, manifest, parse, check
    /// (a check error rejects the package) and compile. A failed step
    /// reports R7401 and its own diagnostics (`LoadError`).
    fn load(&mut self, load: &desen_frame::Load) -> LoadResult {
        let failed = |error: LoadError| LoadResult {
            hash: error.hash,
            ok: false,
            reason: Some(error.reason),
            diagnostics: error.diagnostics.iter().map(load_diagnostic).collect(),
        };
        let mut document = match load_document(load) {
            Ok(document) => document,
            Err(error) => return failed(error),
        };
        let mut found = document.diagnostics.clone();
        let Some(folder) = document.folder.take() else {
            return failed(LoadError::new(
                document.hash,
                LoadFailure::Engine,
                "its parsed source folder is unavailable",
                found,
            ));
        };
        let (dependencies, source_diagnostics) = match package::resolve_sources(&folder) {
            Ok(sources) => sources,
            Err(diagnostics) => {
                found.extend(diagnostics);
                return failed(LoadError::new(
                    document.hash,
                    LoadFailure::Check,
                    "its vendored sources do not check",
                    found,
                ));
            }
        };
        found.extend(source_diagnostics);
        crate::diag::sort_and_dedup(&mut found);
        if found.iter().any(Diagnostic::is_error) {
            return failed(LoadError::new(document.hash, LoadFailure::Check, "it has check errors", found));
        }
        document.fonts = match crate::text::package::PackageFonts::from_folder(&folder) {
            Ok(fonts) => fonts,
            Err(errors) => {
                found.extend(errors);
                crate::diag::sort_and_dedup(&mut found);
                return failed(LoadError::new(
                    document.hash,
                    LoadFailure::Check,
                    "its package fonts are invalid",
                    found,
                ));
            }
        };
        let context = crate::check::Context::from_folder(&folder);
        let mut running = match running::Running::with_dependencies(
            &document.package,
            &dependencies,
            &context,
            document.hash,
        ) {
            Ok(running) => running,
            // D6106 of the check rules this out.
            Err(CompileError::NoEntry) => {
                let what = "its `entry` names no screen";
                return failed(LoadError::new(document.hash, LoadFailure::Check, what, found));
            }
            Err(CompileError::Unimplemented(uses)) => {
                let what = "it uses constructs this engine build does not implement";
                found.extend(uses);
                return failed(LoadError::new(document.hash, LoadFailure::Engine, what, found));
            }
        };
        running.set_images(std::mem::take(&mut document.images));
        if let Err(error) = self.set_package_fonts(&document.fonts, running.runtime().allocation_memory()) {
            return failed(LoadError::new(
                document.hash,
                LoadFailure::Engine,
                "its verified font registry could not be prepared",
                vec![Diagnostic::new("D6305", format!("The font registry could not be prepared: {error}."))],
            ));
        }
        // The registry retains immutable family sources; no duplicate catalog
        // remains in the loaded-document owner after successful adoption.
        document.fonts = Default::default();
        let result = LoadResult {
            hash: document.hash,
            ok: true,
            reason: None,
            diagnostics: found.iter().map(load_diagnostic).collect(),
        };
        running.runtime_mut().set_bindings(&document.package, load.bindings.as_deref());
        let contents =
            crate::runtime::library_sources::source_contents(&folder, std::mem::take(&mut document.files));
        running.runtime_mut().set_package_contents(&contents);
        self.embedded_sources = crate::runtime::library_sources::embedded_sources(&folder);
        self.program = Box::new(running);
        self.bind_media_frame_ids();
        self.bind_announcements();
        self.document = Some(document);
        self.phase = Phase::Loaded;
        result
    }

    /// One frame (07 §2.2) at time `t`.
    fn tick(&mut self, t: f64) -> TickOutput {
        let (mut out, diagnostics) = self.tick_core(t);
        out.diagnostics = diagnostics.iter().map(runtime_diagnostic).collect();
        out
    }

    fn tick_core(&mut self, t: f64) -> (TickOutput, Vec<Diagnostic>) {
        let mut out = TickOutput::default();
        self.program.begin_data_frame();
        self.embedded.begin_frame(t);
        self.embedded_notifications(t, &mut out);
        let (mut clocks, mut action_timers, mut long_press) =
            self.source_clocks.take().unwrap_or_else(|| {
                (self.program.clock_timers(), self.program.action_timers(t), self.input.long_press_timer())
            });
        for queued in self.stream.take() {
            self.clock_tasks(
                &mut clocks,
                &mut action_timers,
                &mut long_press,
                queued.message.t,
                false,
                &mut out,
            );
            self.scroll_activity_task(queued.message.t, &mut out);
            self.task(queued, &mut out);
        }
        out.inputs.extend(self.dropped.drain(..).map(|id| InputResult {
            id,
            consumed: false,
            text_input: false,
            native_drag_ready: false,
        }));
        if self.phase == Phase::Launched {
            if self.program.sample_configuration_pending() || self.source_update.is_some() {
                // Existing deadlines before this configuration keep their
                // old request-time meaning; same-time work follows it.
                self.clock_tasks(&mut clocks, &mut action_timers, &mut long_press, t, false, &mut out);
                if self.program.sample_configuration_pending() {
                    let effects = self.program.sample_configuration(&self.pipeline.geometry(), t);
                    let task = TaskOut {
                        requests: effects.requests,
                        focus: effects.focus,
                        diagnostics: self.program.take_diagnostics(),
                        ..TaskOut::default()
                    };
                    self.finish_task(task, t, &mut out);
                    self.dirty = true;
                }
                if let Some((parameters, modes)) = self.source_update.take() {
                    let effects =
                        self.program.source_options(&self.pipeline.geometry(), parameters, modes, t);
                    let task = TaskOut {
                        requests: effects.requests,
                        focus: effects.focus,
                        diagnostics: self.program.take_diagnostics(),
                        ..TaskOut::default()
                    };
                    self.finish_task(task, t, &mut out);
                    self.dirty = true;
                }
            }
            self.clock_tasks(&mut clocks, &mut action_timers, &mut long_press, t, true, &mut out);
            self.frame(t, &mut out);
        }
        self.input.settle_text_inputs(&self.pipeline, &*self.program, &mut out.inputs);
        if let Some(due) =
            [self.program.clock_due(), self.program.data_due()].into_iter().flatten().min_by(f64::total_cmp)
        {
            out.schedule.due = Some(out.schedule.due.map_or(due, |other| other.min(due)));
        }
        coalesce_storage(&mut out.requests);
        let diagnostics = self.take_core_diagnostics();
        self.program.end_data_frame();
        self.embedded.end_frame();
        (out, diagnostics)
    }

    fn embedded_notifications(&mut self, time: f64, out: &mut TickOutput) {
        for pending in self.embedded.take_pending() {
            // A mount serial is never reused; a removed source has no task.
            if self.program.identity(pending.thing).is_none() {
                continue;
            }
            let geometry = self.pipeline.geometry();
            let activation = matches!(&pending.value, crate::runtime::library_live::Notification::Requested(request) if request.activation);
            self.program.begin_task(&geometry, program::TaskKind::FollowUp { activation }, time);
            let changed = match pending.value {
                crate::runtime::library_live::Notification::Diagnostics(value) => {
                    self.program.set_readout(&geometry, pending.thing, "structure.package.diagnostics", value)
                }
                crate::runtime::library_live::Notification::Invoked(invocation) => {
                    let payload = program::Payload::none()
                        .field("member", crate::value::Value::Text(invocation.member))
                        .field("arguments", crate::value::Value::record(invocation.arguments))
                        .thing("target", Some(pending.thing));
                    self.program.dispatch(
                        &geometry,
                        pending.thing,
                        &program::Event::new("structure.package.invoked"),
                        &payload,
                    );
                    true
                }
                crate::runtime::library_live::Notification::Requested(request) => {
                    let payload = program::Payload::none()
                        .field("request", request.request)
                        .field("arguments", crate::value::Value::record(request.arguments))
                        .thing("target", Some(pending.thing));
                    self.program.dispatch(
                        &geometry,
                        pending.thing,
                        &program::Event::new("structure.package.requested"),
                        &payload,
                    );
                    true
                }
            };
            let effects = self.program.end_task(&geometry);
            let task = TaskOut {
                requests: effects.requests,
                focus: effects.focus,
                diagnostics: self.program.take_diagnostics(),
                ..TaskOut::default()
            };
            self.finish_task(task, time, out);
            self.dirty |= changed;
        }
    }

    fn embedded_frame(&mut self, time: f64, out: &mut TickOutput, prepared: Option<&draw::PreparedPaint>) {
        let sites = self.program.source_sites(&self.pipeline.geometry());
        let eligible = sites
            .iter()
            .filter(|site| {
                input::source_can_receive(&self.pipeline, site.thing)
                    && self.program.navigation_target(Some(site.thing)) == Some(site.thing)
            })
            .map(|site| site.thing);
        self.embedded.set_window_context(self.input.window.clone(), eligible);
        if !sites.is_empty() {
            let ids = self.pipeline.builder.ids();
            // Even a parent with no own video must allocate native requests
            // from the same actual window domain before children can open.
            self.program.bind_media_frame_ids(&ids);
            self.embedded.set_frame_ids(ids);
        }
        if let Some(owner) = self.input.window.descendant()
            && !self.source_can_receive(owner)
        {
            self.input.window.retire(
                owner,
                window_focus::Cause {
                    time,
                    kind: Some(program::TaskKind::Layout),
                    modality: self.input.focus_modality(),
                },
            );
        }
        if let Some(prepared) = prepared {
            for site in &sites {
                if let Some(context) = self.pipeline.source_frame_context(prepared, site.thing) {
                    self.embedded.set_frame_context(site.thing, context);
                }
            }
        }
        let context = self
            .frame_context
            .as_deref()
            .copied()
            .unwrap_or_else(|| crate::paint::FrameContext::root(self.environment.density));
        let program = &mut self.program;
        let schedule = self.embedded.advance(
            sites,
            &self.embedded_sources,
            (&self.environment, context),
            time,
            self.embedded_depth + 1,
            || program.child_seed(),
        );
        self.repaint |=
            self.embedded.take_changed_frames().into_iter().any(|thing| self.pipeline.was_painted(thing));
        let (local, embedded, program) = (&self.input, &self.embedded, &self.program);
        self.source_contacts.retain(|pointer, owner| {
            embedded.has_owner(*owner)
                && program.identity(owner.thing).is_some()
                && (local.owns_pointer(*pointer) || embedded.pointer_active(*owner, *pointer))
        });
        if let Some(owner) = self.input.window.descendant()
            && !self.source_can_receive(owner)
        {
            self.input.window.retire(
                owner,
                window_focus::Cause {
                    time,
                    kind: Some(program::TaskKind::Layout),
                    modality: self.input.focus_modality(),
                },
            );
        }
        self.project_window_changes(out);
        self.flush_source_requests(time, out);
        out.schedule.vsync |= schedule.vsync;
        if let Some(due) = schedule.due {
            out.schedule.due = Some(out.schedule.due.map_or(due, |other| other.min(due)));
        }
        self.diagnostics.extend(self.program.take_diagnostics());
    }

    /// Child transactions have committed before their transport identities
    /// are allocated in the parent's existing native request ledger.
    fn flush_source_requests(&mut self, time: f64, out: &mut TickOutput) {
        for owner in self.embedded.take_retired() {
            self.input.window.retire(
                owner,
                window_focus::Cause {
                    time,
                    kind: Some(program::TaskKind::Layout),
                    modality: self.input.focus_modality(),
                },
            );
            out.requests.extend(
                self.program
                    .retire_source_requests(owner)
                    .into_iter()
                    .map(|(_, id)| Request::RequestCancel { id }),
            );
            out.requests.extend(self.program.retire_source_media(owner));
        }
        for owner in self.embedded.take_revoked() {
            for (request, id) in self.program.retire_source_requests(owner) {
                out.requests.push(Request::RequestCancel { id });
                let route = crate::runtime::forwarded_system::ForwardRoute { owner, request };
                out.schedule.vsync |= self.embedded.send_data(
                    route,
                    crate::runtime::forwarded_system::denied("The source system policy was revoked."),
                    time,
                );
            }
        }
        for (owner, mut request) in self.embedded.take_requests() {
            if self.program.identity(owner.thing).is_none() {
                continue;
            }
            if let Request::RequestCancel { id } = &request {
                if let Some(request) = self.program.cancel_source_request(owner, *id) {
                    out.requests.push(request);
                }
                continue;
            }
            let child = crate::runtime::forwarded_system::reply_id(&mut request).map(|id| *id);
            match self.program.forward_source_request(owner, request) {
                Ok(Some(request)) => out.requests.push(request),
                Ok(None) => {}
                Err(part) => {
                    if let Some(request) = child {
                        let route = crate::runtime::forwarded_system::ForwardRoute { owner, request };
                        out.schedule.vsync |= self.embedded.send_data(route, part, time);
                    }
                }
            }
        }
    }

    /// Coalesces unobserved clock buckets between messages, preserving
    /// each message's view of time and the same-time message-first rule.
    fn clock_tasks(
        &mut self,
        clocks: &mut [crate::runtime::ClockTimer],
        action_timers: &mut Vec<crate::runtime::ActionTimer>,
        long_press: &mut Option<(u64, f64)>,
        t: f64,
        inclusive: bool,
        out: &mut TickOutput,
    ) {
        action_timers.sort_by(|a, b| a.due.total_cmp(&b.due).then_with(|| a.order.cmp(&b.order)));
        let count = action_timers.partition_point(|timer| timer.due < t || inclusive && timer.due <= t);
        let ready: Vec<_> = action_timers.drain(..count).collect();
        for timer in ready {
            // Same-time messages precede timers. Stop coalesced clocks at
            // every authored deadline without admitting timers born mid-frame.
            self.clock_tasks(clocks, &mut Vec::new(), long_press, timer.due, false, out);
            self.data_tasks_before(clocks, timer.due, true, out);
            let earlier_clock =
                clocks.iter().any(|clock| clock.due <= timer.due && clock.order < timer.order);
            if earlier_clock {
                self.clock_epochs(clocks, timer.due, true, out);
            }
            self.scroll_activity_task(timer.due, out);
            let effects = self.program.action_timer_task(&self.pipeline.geometry(), timer);
            let task = TaskOut {
                requests: effects.requests,
                focus: effects.focus,
                diagnostics: self.program.take_diagnostics(),
                ..TaskOut::default()
            };
            self.finish_task(task, timer.due, out);
            self.dirty = true;
        }
        // Only a timer captured at frame start can run in this frame. A
        // cancelled contact cannot lend its deadline to a later contact.
        if long_press.is_some_and(|timer| self.input.long_press_timer() != Some(timer)) {
            *long_press = None;
        }
        if let Some((token, due)) = *long_press
            && (due < t || inclusive && due <= t)
        {
            *long_press = None;
            // The gesture observes stepped clocks at its own deadline,
            // so clock coalescing must stop there before it continues.
            self.data_tasks_before(clocks, due, true, out);
            self.clock_epochs(clocks, due, true, out);
            self.scroll_activity_task(due, out);
            if self.input.long_press_timer() == Some((token, due)) {
                self.long_press_task(due, out);
            }
        }
        self.data_tasks_before(clocks, t, inclusive, out);
        self.clock_epochs(clocks, t, inclusive, out);
    }

    fn data_tasks_before(
        &mut self,
        clocks: &mut [crate::runtime::ClockTimer],
        t: f64,
        inclusive: bool,
        out: &mut TickOutput,
    ) {
        while let Some(due) = self.program.data_frame_due().filter(|due| *due < t || inclusive && *due <= t) {
            // A timed Data delivery has message-first precedence at the
            // same timestamp; observed clock epochs before it still settle.
            self.clock_epochs(clocks, due, false, out);
            self.scroll_activity_task(due, out);
            let effects = self.program.data_tasks(&self.pipeline.geometry(), due);
            let task = TaskOut {
                requests: effects.requests,
                focus: effects.focus,
                diagnostics: self.program.take_diagnostics(),
                ..TaskOut::default()
            };
            self.finish_task(task, due, out);
            self.dirty = true;
        }
    }

    fn clock_epochs(
        &mut self,
        clocks: &mut [crate::runtime::ClockTimer],
        t: f64,
        inclusive: bool,
        out: &mut TickOutput,
    ) {
        let mut due = Vec::new();
        for clock in clocks.iter() {
            let mut time = crate::eval::env::stepped_time(t, clock.step);
            if !inclusive && time >= t {
                time = crate::eval::env::stepped_time(t.next_down(), clock.step);
            }
            if time < clock.due {
                continue;
            }
            due.push((*clock, time));
        }
        due.sort_by(|(a, ta), (b, tb)| ta.total_cmp(tb).then_with(|| a.order.cmp(&b.order)));
        due.dedup_by(|(_, a), (_, b)| a == b);
        for (_, time) in due {
            self.scroll_activity_task(time, out);
            let mut ready = Vec::new();
            for clock in clocks.iter_mut() {
                let value = crate::eval::env::stepped_time(time, clock.step);
                if value >= clock.due {
                    ready.push(*clock);
                    clock.due = crate::runtime::clocks::next_boundary(time, clock.step);
                }
            }
            let effects = self.program.clock_task(&self.pipeline.geometry(), &ready, time);
            let task = TaskOut {
                requests: effects.requests,
                focus: effects.focus,
                diagnostics: self.program.take_diagnostics(),
                ..TaskOut::default()
            };
            self.finish_task(task, time, out);
            self.dirty = true;
        }
    }

    fn long_press_task(&mut self, due: f64, out: &mut TickOutput) {
        let mut task = TaskOut::default();
        let held = {
            let mut cx = Cx {
                boundary: None,
                program: &mut *self.program,
                pipeline: &self.pipeline,
                env: &self.environment,
                t: due,
                out: &mut task,
            };
            self.input.advance_long_press(&mut cx)
        };
        self.finish_task(task, due, out);
        self.dirty |= held;
    }

    fn scroll_activity_task(&mut self, t: f64, out: &mut TickOutput) {
        if self.phase != Phase::Launched {
            return;
        }
        let mut task = TaskOut::default();
        let changed = {
            let mut cx = Cx {
                boundary: None,
                program: &mut *self.program,
                pipeline: &self.pipeline,
                env: &self.environment,
                t,
                out: &mut task,
            };
            self.input.refresh_scroll_activity(&mut cx)
        };
        if changed {
            self.finish_task(task, t, out);
            self.dirty = true;
        }
    }

    /// Steps 5–8 of a frame: layout, paint and the outputs.
    fn frame(&mut self, t: f64, out: &mut TickOutput) {
        if self.input.window_text_lease_lost() {
            let mut task = TaskOut::default();
            let retired = {
                let mut cx = Cx {
                    boundary: None,
                    program: &mut *self.program,
                    pipeline: &self.pipeline,
                    env: &self.environment,
                    t,
                    out: &mut task,
                };
                self.input.retire_window_text_before_paint(&mut cx)
            };
            self.finish_task(task, t, out);
            self.dirty |= retired;
        }
        self.program.begin_motion_frame();
        let motion_changed = self.program.motion_frame(&self.pipeline.geometry(), t);
        self.dirty |= motion_changed;
        self.dirty |= self.pipeline.begin_ghost_frame(self.program.as_scene(), t);
        if self.program.data_animating() {
            let before = self.program.version();
            let effects = self.program.data_frame(&self.pipeline.geometry(), t);
            let changed =
                before.is_none() || before != self.program.version() || !effects.requests.is_empty();
            let task = TaskOut {
                requests: effects.requests,
                focus: effects.focus,
                diagnostics: self.program.take_diagnostics(),
                ..TaskOut::default()
            };
            self.finish_task(task, t, out);
            self.dirty |= changed;
        }
        out.schedule.vsync |= self.program.data_animating();
        self.scroll_activity_task(t, out);
        self.repaint |= self.pipeline.advance_scroll_bounces(t);
        let (bounce, due) = self.pipeline.scroll_bounce_schedule(t);
        out.schedule.vsync |= bounce;
        if let Some(due) = due {
            out.schedule.due = Some(out.schedule.due.map_or(due, |d| d.min(due)));
        }

        out.schedule.vsync |= self.input.scroll_motion_vsync();
        // The core gesture timer of text drag-selection (07 §3.5).
        let mut task = TaskOut::default();
        let scrolled = {
            let mut cx = Cx {
                boundary: None,
                program: &mut *self.program,
                pipeline: &self.pipeline,
                env: &self.environment,
                t,
                out: &mut task,
            };
            self.input.autoscroll(&mut cx)
        };
        self.finish_task(task, t, out);
        if scrolled {
            self.dirty = true;
            out.schedule.vsync = true;
        }
        let view = view_of(&self.environment);
        let blink = self.environment.caret_blink;
        let editing = self.input.editing(&self.pipeline, t, blink);
        // Active text selection/composition belongs to the focus owner;
        // a live pointer/selection/manipulation claim belongs to capture.
        self.pipeline.retain_layout(&[self.input.focus.focused_thing(), self.input.capture_target()]);
        // A focus move shows its thing (06 §7.8): the first layout of the
        // phase lays it out and computes the reveal from its own positions.
        if let Some(thing) = self.input.take_reveal() {
            self.pipeline.reveal_focus(thing, t);
        }
        if let Some(thing) = self.input.manipulating_thing() {
            self.pipeline.suppress_anchoring(thing);
        }
        // A completion handler's new mounts receive their first completion
        // in another frame, after their own geometry has settled.
        self.dirty |= self.program.layout_completion_pending() || self.program.data_pending();
        let report = if self.dirty || self.pipeline.needs_layout() {
            self.layout_phase(&view, editing.as_ref(), t, out)
        } else {
            PhaseReport::default()
        };
        if report.overflowed {
            self.diagnostics.push(Diagnostic::new(
                "R7205",
                "Layout input was still changing after 3 layout passes; the rest waits for the next frame.",
            ));
        }
        out.schedule.vsync |= self.pipeline.needs_layout();
        out.schedule.vsync |= self.program.layout_completion_pending() || self.program.data_pending();
        let animating = scrollbars_due(&self.pipeline, t, &mut out.schedule);
        let caret_due = self.input.caret_due(t, blink);
        let editing = self.input.editing(&self.pipeline, t, blink);
        let version = self.program.version();
        let same = version.is_some() && self.drawn == Some((version, editing.clone()));
        let ghost_paint = self.pipeline.ghost_schedule().0;
        let host_paint = report.passes > 0
            || motion_changed
            || animating
            || ghost_paint
            || self.repaint
            || (self.dirty || caret_due.is_some()) && !same;
        let mut prepared =
            host_paint.then(|| self.pipeline.prepare_draw(&mut *self.program, t, editing.as_ref()));
        let prepared_version = self.program.version();
        let prepared_editing = editing;
        self.embedded_frame(t, out, prepared.as_ref());
        self.input.forget_unmounted(&self.pipeline, &*self.program);
        if let Some(due) = caret_due {
            out.schedule.due = Some(out.schedule.due.map_or(due, |d| d.min(due)));
        }
        if let Some(due) = self.input.scroll_activity_due(t) {
            out.schedule.due = Some(out.schedule.due.map_or(due, |d| d.min(due)));
        }
        if let Some(due) = self.input.long_press_due() {
            out.schedule.due = Some(out.schedule.due.map_or(due, |d| d.min(due)));
        }
        // Paint when something shown may have changed: layout ran, the
        // scene or the editing state changed since the last paint, or a
        // scrollbar fades.
        let editing = self.input.editing(&self.pipeline, t, blink);
        let version = self.program.version();
        let same = version.is_some() && self.drawn == Some((version, editing.clone()));
        // Preparation can consume the one visible step of a discrete exit.
        // Keep that frame scheduled even when its next wake is now the deadline.
        let paint = ghost_paint
            || motion_changed
            || report.passes > 0
            || animating
            || self.pipeline.ghost_schedule().0
            || self.repaint
            || (self.dirty || caret_due.is_some()) && !same;
        if paint {
            self.repaint = false;
            // Child window projection can change host source fields. Its ordinary
            // task/phase still runs once; only stale paint preparation is replaced.
            let sources = self.embedded.frame_things().next().is_some();
            if prepared.is_none()
                || prepared_editing != editing
                || sources && (prepared_version.is_none() || prepared_version != self.program.version())
            {
                prepared = Some(self.pipeline.prepare_draw(&mut *self.program, t, editing.as_ref()));
            }
            if let Some(prepared) = prepared {
                self.source_frame_contexts(&prepared);
                let context = self
                    .frame_context
                    .as_deref()
                    .copied()
                    .unwrap_or_else(|| crate::paint::FrameContext::root(self.environment.density));
                for (thing, error) in self.embedded.recontextualize(context) {
                    self.frame_composition_error(thing, error);
                }
                out.frame =
                    self.pipeline.finish_draw(&mut *self.program, &view, prepared, self.embedded.frames());
            }
            for (thing, error) in self.pipeline.builder.take_frame_errors() {
                self.frame_composition_error(thing, error);
            }
        }
        if let Some(request) = self.input.take_drag_export(&mut self.pipeline, &view) {
            out.requests.push(request);
        }
        out.requests.extend(self.program.as_scene().take_image_requests());
        let (ghost_vsync, ghost_due) = self.pipeline.ghost_schedule();
        out.schedule.vsync |= ghost_vsync;
        if let Some(due) = ghost_due {
            out.schedule.due = Some(out.schedule.due.map_or(due, |other| other.min(due)));
        }
        let (motion_vsync, motion_due) = self.program.motion_schedule();
        out.schedule.vsync |= motion_vsync;
        if let Some(due) = motion_due {
            out.schedule.due = Some(out.schedule.due.map_or(due, |other| other.min(due)));
        }
        // The semantics diff of the same layout (09 §5.9). It reads leaves,
        // so the paint is remembered with the scene version after it.
        if self.embedded_semantics.is_none() && !self.embedded.is_empty() {
            self.embedded_semantics = Some(Box::new(embedded_semantics::Composition::new(&self.semantics)));
        }
        let local_semantics = self.semantics.update_link_focus(
            &mut *self.program,
            &self.pipeline,
            view.density,
            self.input.window.focused().map(|target| target.thing()),
            self.input.focused_run(&self.pipeline),
            report.passes > 0,
        );
        out.semantics = match &mut self.embedded_semantics {
            Some(composition) => {
                let pending = self.embedded.take_semantics();
                composition.update(
                    local_semantics,
                    embedded_semantics::Host {
                        semantics: &self.semantics,
                        pipeline: &self.pipeline,
                        program: &*self.program,
                        density: view.density,
                        focused_owner: self.input.window.descendant(),
                    },
                    self.embedded.semantic_views(),
                    pending,
                )
            }
            None => local_semantics,
        };
        if self.embedded.is_empty() {
            self.embedded_semantics = None;
        }
        let notices: Vec<_> = self
            .input
            .window
            .take_announcements()
            .into_iter()
            .filter(|(scope, _)| self.source_semantics_alive(scope))
            .map(|(_, notice)| notice)
            .collect();
        if !notices.is_empty() {
            let focus = match &self.embedded_semantics {
                Some(composition) => composition.native_focus().cloned(),
                None => self.semantics.native_focus().cloned(),
            };
            out.semantics
                .get_or_insert_with(|| desen_frame::SemanticsDiff { focus, ..Default::default() })
                .announcements
                .extend(notices);
        }
        if paint {
            self.drawn = Some((self.program.version(), editing));
        }
        self.dirty = !self.input.focus_requests.is_empty();
        out.schedule.vsync |= self.dirty;
        // Hover follows content that moved under a pointer at rest
        // (07 §7.3), on the geometry just painted.
        let mark = self.program.mark();
        let mut touched = Vec::new();
        let tracker = self.program.take_touched(&self.after_paint_reports, &mut touched);
        touched.clear();
        let mut task = TaskOut::default();
        let ran = {
            let mut cx = Cx {
                boundary: None,
                program: &mut *self.program,
                pipeline: &self.pipeline,
                env: &self.environment,
                t,
                out: &mut task,
            };
            self.input.after_paint(&mut cx)
        };
        self.finish_task(task, t, out);
        if ran {
            let after = self.program.take_touched(&self.after_paint_reports, &mut touched);
            // Unread hover/capture readouts have no presented reader. Keep
            // their task, but request another frame only for observed work.
            self.dirty |= !scene::same_tracker(tracker.as_ref(), after.as_ref())
                || !touched.is_empty()
                || mark.is_none_or(|mark| !self.program.structure_unchanged_since(mark))
                || self.pipeline.needs_layout()
                || self.repaint
                || !self.input.focus_requests.is_empty()
                || self.program.layout_completion_pending()
                || self.program.data_pending();
            out.schedule.vsync |= self.dirty;
        }
        self.input.session_requests(&self.pipeline, &*self.program);
        self.window_session_requests(&mut out.requests);
        self.input.close_menu(&self.pipeline, &mut out.requests);
        self.pipeline.report_font_failures(self.program.as_scene());
        // Reads during layout and paint report their failures too (07 §15).
        self.diagnostics.extend(self.program.take_diagnostics());
        if let Some(request) = self.cursor_request() {
            out.requests.push(request);
        }
    }

    /// The layout phase (07 §7) with its layout tasks: one runs the sync
    /// step and settles the watchers and maintenance that read the geometry
    /// of a pass (07 §7.3, §7.4).
    fn layout_phase(
        &mut self,
        view: &View,
        editing: Option<&Editing>,
        t: f64,
        out: &mut TickOutput,
    ) -> PhaseReport {
        let mut task = TaskOut::default();
        let report = {
            let mut focus_applied = false;
            let mut layout_task = |program: &mut (dyn Program + 'static),
                                   pipeline: &mut Pipeline,
                                   kind: LayoutTask| {
                let geometry = pipeline.geometry();
                if kind == LayoutTask::Completed {
                    program.history_layout_complete();
                }
                task.kind = Some(program::TaskKind::Layout);
                program.begin_task(&geometry, program::TaskKind::Layout, t);
                if kind == LayoutTask::Feedback {
                    program.history_sync(true);
                    for (thing, leaf, value) in pipeline.sync_writes() {
                        program.write_bind(&geometry, *thing, *leaf, value.clone());
                    }
                    program.history_sync(false);
                }
                {
                    let mut cx =
                        Cx { boundary: None, program, pipeline, env: &self.environment, t, out: &mut task };
                    self.input.sync_scroll_activity(&mut cx);
                    if !focus_applied {
                        self.input.layout_focus(&mut cx);
                        focus_applied = true;
                    }
                }
                if kind == LayoutTask::Completed {
                    program.layout_visibility(&geometry);
                    program.layout_completed(&geometry);
                } else {
                    program.layout_visibility(&geometry);
                }
                let effects = program.end_task(&geometry);
                // A layout task can arm motion in this same actual frame.
                // The pipeline sees any changed inputs in its remaining passes.
                program.motion_frame(&geometry, t);

                task.requests.extend(effects.requests);
                task.focus.extend(effects.focus);
                task.diagnostics.extend(program.take_diagnostics());
                if let Some(thing) = self.input.take_reveal() {
                    pipeline.reveal_focus(thing, t);
                }
                pipeline.retain_layout(&[self.input.focus.focused_thing(), self.input.capture_target()]);
            };
            self.pipeline.layout_phase_with_completion(&mut *self.program, view, editing, &mut layout_task)
        };
        // A completion handler can mount a new history owner. Its initial
        // geometry belongs to the baseline once the remaining passes settle.
        if !self.pipeline.needs_layout() {
            self.program.history_layout_complete();
        }
        // The runtime mounts nothing deeper than THING_DEPTH; the pipeline
        // leaves out what another scene lists deeper (07 §8.7).
        for thing in self.pipeline.take_refused() {
            let message =
                format!("The thing would be deeper than {THING_DEPTH} in its thing tree; it is not shown.");
            let diagnostic = Diagnostic::new("R7214", message);
            self.diagnostics.push(match self.program.identity(thing) {
                Some(identity) => diagnostic.with_identity(identity.to_string()),
                None => diagnostic,
            });
        }
        self.finish_task(task, t, out);
        // Keep native restoration through geometry-driven initial mounts.
        // The existing phase limit bounds a failed stabilization attempt.
        if report.overflowed || !self.pipeline.needs_layout() {
            self.program.reload_layout_complete();
        }
        report
    }

    /// The window and source scopes run the same native input task. A
    /// child input does not tick layout/paint ahead of its host frame.
    fn input_task(
        &mut self,
        input: desen_frame::Input,
        input_ids: &[u64],
        t: f64,
        boundary: Option<&mut dyn input_boundary::InputBoundary>,
        out: &mut TickOutput,
    ) {
        self.dirty = true;
        self.input.prepare_input(&input.kind);
        self.sync_pointer_readouts();
        let plan = if self.input.window.is_root() && !self.embedded.is_empty() {
            match &input.kind {
                InputKind::Key(key) => crate::interaction::keys::tab_direction(key, self.environment.os)
                    .map(|direction| (direction, window_tab::target(self, direction))),
                _ => None,
            }
        } else {
            None
        };
        let _tab_input = self.input.window.begin_tab(plan);
        // A previous task can change the destination before layout.
        // Physical hit testing waits for its real geometry; keyboard
        // and address inputs can already target the current mount.
        let destination = self.program.navigation_target(None);
        let laid_out = self.pipeline.input_root.or_else(|| self.pipeline.things().next());
        if destination.is_some_and(|root| Some(root) != laid_out)
            && !matches!(
                input.kind,
                InputKind::Key(_)
                    | InputKind::Back
                    | InputKind::HistoryBack { .. }
                    | InputKind::DeepLink { .. }
            )
        {
            out.inputs.extend(input_ids.iter().map(|&id| InputResult {
                id,
                consumed: false,
                text_input: false,
                native_drag_ready: false,
            }));
            return;
        }
        if let InputKind::AssistCursor(Some(id)) = &input.kind
            && let Some((owner, node)) = self.embedded_semantics.as_ref().and_then(|c| c.route(id))
            && self.source_semantics_alive(&[owner])
        {
            let mut native = input.clone();
            native.kind = InputKind::AssistCursor(Some(node));
            self.source_input_task(owner, &native, input_ids, t, boundary, out);
            return;
        }
        if let InputKind::Assist(assist) = &input.kind
            && let Some((owner, node)) =
                self.embedded_semantics.as_ref().and_then(|composition| composition.route(&assist.node))
            && self.source_can_receive(owner)
        {
            let mut native = input.clone();
            if let InputKind::Assist(assist) = &mut native.kind {
                assist.node = node;
            }
            self.source_input_task(owner, &native, input_ids, t, boundary, out);
            return;
        }
        let pointer_owner = if matches!(input.kind, InputKind::Drop(_)) {
            self.drop_source_owner(&input, t, out)
        } else {
            self.source_pointer_owner(&input.kind)
        };
        let routed_owner = pointer_owner.or_else(|| self.source_focused_owner(&input.kind));
        if let InputKind::Pointer(pointer) = &input.kind
            && pointer.kind == desen_frame::PointerPhase::Down
            && pointer.pointer_type != desen_frame::PointerType::Touch
            && pointer.button.unwrap_or(desen_frame::PointerButton::Primary)
                == desen_frame::PointerButton::Primary
            && let Some(path) = self.input.window.foreign_scope()
            && path.first().copied() != pointer_owner
        {
            self.commit_window_path(&path, t, out);
            self.flush_source_requests(t, out);
        }
        if let Some(owner) = routed_owner {
            let accepted = self.source_input_task(owner, &input, input_ids, t, boundary, out);
            if let InputKind::Drop(drop) = &input.kind {
                self.source_drop = if accepted
                    && !matches!(drop.phase, desen_frame::DropPhase::Leave | desen_frame::DropPhase::Drop)
                {
                    Some(owner)
                } else {
                    None
                };
                if accepted {
                    let mut task = TaskOut::default();
                    let changed = {
                        let mut cx = Cx {
                            boundary: None,
                            program: &mut *self.program,
                            pipeline: &self.pipeline,
                            env: &self.environment,
                            t,
                            out: &mut task,
                        };
                        self.input.exit_drop_scope(&mut cx)
                    };
                    if changed {
                        self.finish_task(task, t, out);
                    }
                }
            }
            return;
        }
        let mut task = TaskOut::default();
        {
            let mut cx = Cx {
                boundary,
                program: &mut *self.program,
                pipeline: &self.pipeline,
                env: &self.environment,
                t,
                out: &mut task,
            };
            match &input.kind {
                InputKind::Pointer(pointer) => self.input.pointer_input(&mut cx, pointer, input.id),
                InputKind::Wheel(wheel) => self.input.wheel_input(&mut cx, wheel),
                InputKind::Key(key) => self.input.key_input(&mut cx, key),
                InputKind::Text(event) => self.input.text_input(&mut cx, event),
                InputKind::Clipboard(clipboard) => self.input.clipboard_input(&mut cx, clipboard),
                InputKind::SelectAll { token } => self.input.select_all_input(&mut cx, *token),
                InputKind::Gesture(gesture) => self.input.gesture_input(&mut cx, gesture),
                InputKind::Swipe(swipe) => self.input.swipe_input(&mut cx, swipe),
                InputKind::AssistCursor(id) => match id {
                    None => self.input.assistive_input(&mut cx, None),
                    Some(id) => {
                        if let Some(target) = self.semantics.target(id) {
                            self.input.assistive_input(&mut cx, Some(target));
                        }
                    }
                },
                InputKind::Assist(assist) => {
                    if let Some(target) = self.semantics.link_target(&assist.node) {
                        self.input.assist_link(&mut cx, assist, Some(target));
                    } else {
                        self.input.assist_node(&mut cx, assist, self.semantics.target(&assist.node));
                    }
                }
                InputKind::Back => self.input.navigation_back(&mut cx),
                InputKind::HistoryBack { url } => self.input.history_back(&mut cx, url),
                InputKind::DeepLink { url } => self.input.deep_link(&mut cx, url),
                InputKind::Drop(drop) => self.input.drop_input(&mut cx, drop),
            }
        }
        let consumed = task.consumed;
        let native_drag_ready = task.native_drag_ready;
        if let Some((target, revision)) = task.text_input {
            self.input.record_text_input(input.id, target, revision);
        }
        for request in &mut task.requests {
            if let Request::Navigation { input: owner, .. } = request {
                *owner = Some(input.id);
            }
        }
        self.finish_task(task, t, out);
        out.inputs.extend(input_ids.iter().map(|&id| InputResult {
            id,
            consumed,
            text_input: false,
            native_drag_ready,
        }));
    }

    pub(crate) fn begin_source_frame(&mut self, time: f64) {
        if self.source_clocks.is_none() {
            self.source_clocks = Some((
                self.program.clock_timers(),
                self.program.action_timers(time),
                self.input.long_press_timer(),
            ));
        }
        self.embedded.begin_frame(time);
    }

    pub(crate) fn end_source_frame(&mut self) {
        // A source without a usable viewport may not tick this frame.
        // Its unused snapshot must not become a later frame's cutoff.
        self.source_clocks = None;
        self.embedded.end_frame();
    }

    pub(crate) fn input_source(
        &mut self,
        input: desen_frame::Input,
        time: f64,
        boundary: &mut dyn input_boundary::InputBoundary,
    ) -> TickOutput {
        let t = self.stream.clamp_time(time);
        let mut out = TickOutput::default();
        self.program.begin_data_frame();
        let (mut clocks, mut action_timers, mut long_press) =
            self.source_clocks.take().unwrap_or_else(|| {
                (self.program.clock_timers(), self.program.action_timers(t), self.input.long_press_timer())
            });
        for queued in self.stream.take() {
            self.clock_tasks(
                &mut clocks,
                &mut action_timers,
                &mut long_press,
                queued.message.t,
                false,
                &mut out,
            );
            self.scroll_activity_task(queued.message.t, &mut out);
            self.task(queued, &mut out);
        }
        self.clock_tasks(&mut clocks, &mut action_timers, &mut long_press, t, false, &mut out);
        let older = std::mem::take(&mut out.requests);
        for reply in boundary.effects(older) {
            self.stream.push(Message { t, body: MessageBody::Data(reply) });
            out.schedule.vsync = true;
        }
        let id = input.id;
        self.input_task(input, &[id], t, Some(boundary), &mut out);
        self.source_clocks = Some((clocks, action_timers, long_press));
        self.input.settle_text_inputs(&self.pipeline, &*self.program, &mut out.inputs);
        out
    }

    pub(crate) fn native_semantics_density(&self) -> f64 {
        self.environment.density
    }
    pub(crate) fn native_semantics_mark(&self) -> (u64, u64) {
        (
            self.semantics.native_walk(),
            self.embedded_semantics.as_ref().map_or(0, |composition| composition.revision),
        )
    }
    pub(crate) fn native_semantics_focusable(&self, id: &str) -> bool {
        if let Some(thing) = self.semantics.target(id) {
            return self.semantics.link_target(id).is_some()
                || self.pipeline.entry_of(thing).is_some_and(|entry| entry.facts.can_focus());
        }
        self.embedded_semantics
            .as_ref()
            .and_then(|projection| projection.route(id))
            .and_then(|(owner, id)| {
                self.embedded.input_engine(owner).map(|engine| engine.native_semantics_focusable(&id))
            })
            .unwrap_or(false)
    }

    pub(crate) fn source_pointer_active(&self, pointer: u64) -> bool {
        self.input.owns_pointer(pointer)
            || self
                .source_contacts
                .get(&pointer)
                .is_some_and(|owner| self.embedded.pointer_active(*owner, pointer))
    }

    pub(crate) fn scope_engine(&self, path: &[crate::runtime::library_live::SourceOwner]) -> Option<&Engine> {
        match path.split_first() {
            None => Some(self),
            Some((owner, rest)) if self.source_can_receive(*owner) => {
                self.embedded.input_engine(*owner)?.scope_engine(rest)
            }
            _ => None,
        }
    }

    pub(crate) fn source_rect(
        &self,
        path: &[crate::runtime::library_live::SourceOwner],
        rect: desen_frame::Rect,
    ) -> Option<desen_frame::Rect> {
        let Some((owner, rest)) = path.split_first() else { return Some(rect) };
        if !self.source_can_receive(*owner) {
            return None;
        }
        let child = self.embedded.source_rect(*owner, rest, rect)?;
        input_boundary::parent_rect(&self.pipeline.geometry(), owner.thing, child)
    }

    fn source_semantics_alive(&self, path: &[crate::runtime::library_live::SourceOwner]) -> bool {
        let Some((owner, rest)) = path.split_first() else { return true };
        // The same current A1/A2/Source placement, not keyboard input permission.
        self.semantics.source_anchor(&self.pipeline, owner.thing).is_some()
            && self.embedded.input_engine(*owner).is_some_and(|child| child.source_semantics_alive(rest))
    }

    pub(crate) fn source_identity(
        &self,
        path: &[crate::runtime::library_live::SourceOwner],
        id: &str,
    ) -> Option<String> {
        let Some((owner, rest)) = path.split_first() else { return Some(id.to_string()) };
        if !self.source_can_receive(*owner) {
            return None;
        }
        let child = self.embedded.input_engine(*owner)?.source_identity(rest, id)?;
        Some(format!("{}/+{}", self.program.identity(owner.thing)?, child))
    }

    fn window_session_requests(&self, out: &mut Vec<Request>) {
        if !self.input.window.is_root() {
            return;
        }
        let session = self.input.window.take_session().and_then(|mut session| {
            session.value.caret = self.source_rect(&session.owner.scope, session.value.caret)?;
            if let Some(target) = session.value.target.take() {
                session.value.target = self.source_identity(&session.owner.scope, &target);
            }
            Some(session)
        });
        out.extend(self.input.window.session_requests(session));
    }

    pub(crate) fn source_receives_target(
        &self,
        path: &[crate::runtime::library_live::SourceOwner],
        target: ThingId,
    ) -> bool {
        match path.split_first() {
            None => {
                input::source_can_receive(&self.pipeline, target)
                    && self.program.navigation_target(Some(target)) == Some(target)
            }
            Some((owner, rest)) => {
                self.source_can_receive(*owner) && self.embedded.receives_target(*owner, rest, target)
            }
        }
    }

    pub(crate) fn source_escape_active(&self) -> bool {
        self.input.escape_active()
            || self
                .source_contacts
                .values()
                .any(|owner| self.source_can_receive(*owner) && self.embedded.escape_active(*owner))
    }

    fn source_focused_owner(&self, kind: &InputKind) -> Option<crate::runtime::library_live::SourceOwner> {
        if let InputKind::Key(key) = kind
            && key.kind == desen_frame::KeyPhase::Down
            && key.key == "Escape"
        {
            if self.input.escape_active() {
                return None;
            }
            if let Some(owner) = self
                .source_contacts
                .values()
                .copied()
                .find(|owner| self.source_can_receive(*owner) && self.embedded.escape_active(*owner))
            {
                return Some(owner);
            }
        }
        let target = match kind {
            InputKind::Key(key) => self.input.window.key_target(key),
            InputKind::Text(_) | InputKind::Clipboard(_) | InputKind::SelectAll { .. } => {
                self.input.window.focus_target()
            }
            _ => return None,
        };
        let target = target
            .filter(|target| {
                self.input
                    .window
                    .relative_scope(target)
                    .is_some_and(|path| self.source_receives_target(path, target.target.thing()))
            })
            .or_else(|| self.input.window.focus_target());
        let target = target?;
        self.input.window.route_to(&target).filter(|owner| self.source_can_receive(*owner))
    }

    fn source_can_receive(&self, owner: crate::runtime::library_live::SourceOwner) -> bool {
        self.embedded.has_owner(owner)
            && self.program.identity(owner.thing).is_some()
            && self.program.navigation_target(Some(owner.thing)) == Some(owner.thing)
            && input::source_can_receive(&self.pipeline, owner.thing)
    }

    fn source_pointer_owner(
        &mut self,
        kind: &InputKind,
    ) -> Option<crate::runtime::library_live::SourceOwner> {
        if self.embedded.is_empty() {
            return None;
        }
        if let InputKind::Swipe(swipe) = kind {
            return self.source_hit_owner(swipe.position);
        }
        let InputKind::Pointer(pointer) = kind else { return None };
        let saved = self.source_contacts.get(&pointer.pointer).copied().filter(|owner| {
            self.source_can_receive(*owner)
                && (self.input.owns_pointer(pointer.pointer)
                    || self.embedded.pointer_active(*owner, pointer.pointer))
        });
        if saved.is_none() && self.input.capture_target().is_some() {
            return None;
        }
        let owner = saved.or_else(|| self.source_hit_owner(pointer.position));
        if pointer.kind == desen_frame::PointerPhase::Down {
            if let Some(owner) = owner {
                self.source_contacts.insert(pointer.pointer, owner);
            }
        } else if matches!(pointer.kind, desen_frame::PointerPhase::Up | desen_frame::PointerPhase::Cancel) {
            self.source_contacts.remove(&pointer.pointer);
        }
        owner
    }

    /// An external drag owns a real child scope until it leaves that scope.
    /// Scope changes only clear native preview state; no file is imported twice.
    fn drop_source_owner(
        &mut self,
        input: &desen_frame::Input,
        t: f64,
        out: &mut TickOutput,
    ) -> Option<crate::runtime::library_live::SourceOwner> {
        let InputKind::Drop(drop) = &input.kind else { return None };
        let previous = self.source_drop.take().filter(|owner| self.source_can_receive(*owner));
        let owner = if drop.phase == desen_frame::DropPhase::Leave {
            previous
        } else {
            self.source_hit_owner(drop.position)
        };
        if previous != owner
            && let Some(previous) = previous
        {
            // A real scope departure has no payload or activation grant.
            let leave = desen_frame::Input {
                id: input.id,
                kind: InputKind::Drop(desen_frame::DropInput {
                    phase: desen_frame::DropPhase::Leave,
                    position: drop.position,
                    offered: Vec::new(),
                    files: Vec::new(),
                    text: None,
                    modifiers: drop.modifiers,
                }),
            };
            self.source_input_task(previous, &leave, &[], t, None, out);
        }
        self.source_drop =
            if matches!(drop.phase, desen_frame::DropPhase::Leave | desen_frame::DropPhase::Drop) {
                None
            } else {
                owner
            };
        owner
    }

    fn source_hit_owner(
        &self,
        position: desen_frame::Point,
    ) -> Option<crate::runtime::library_live::SourceOwner> {
        let mut at = self.pipeline.hit(Point::new(f64::from(position.x), f64::from(position.y)));
        while let Some(thing) = at {
            if let Some(owner) = self.embedded.owner(thing).filter(|owner| self.source_can_receive(*owner)) {
                return Some(owner);
            }
            at = self
                .pipeline
                .entry_of(thing)
                .and_then(|entry| entry.parent)
                .and_then(|parent| self.pipeline.entries.get(parent))
                .map(|entry| entry.thing);
        }
        None
    }

    fn source_input_task(
        &mut self,
        owner: crate::runtime::library_live::SourceOwner,
        input: &desen_frame::Input,
        ids: &[u64],
        t: f64,
        outer: Option<&mut dyn input_boundary::InputBoundary>,
        out: &mut TickOutput,
    ) -> bool {
        let geometry = self.pipeline.geometry();
        let given = input_boundary::child_input(&geometry, owner.thing, input.clone());
        let content = geometry.content(owner.thing, scene::Space::Local).ok();
        let (Some(given), Some(content)) = (given, content) else {
            self.diagnostics.push(Diagnostic::new(
                "R7011",
                "The embedded input's actual content viewport is unavailable.",
            ));
            out.inputs.extend(ids.iter().map(|&id| InputResult {
                id,
                consumed: false,
                text_input: false,
                native_drag_ready: false,
            }));
            return false;
        };
        let mut parent = TaskOut::default();
        let child = {
            let mut boundary = input_boundary::HostBoundary {
                program: &mut *self.program,
                pipeline: &self.pipeline,
                input: &mut self.input,
                environment: &self.environment,
                raw: &input.kind,
                input_id: input.id,
                thing: owner.thing,
                content,
                owner,
                time: t,
                out: &mut parent,
                outer,
                events: Vec::new(),
                bubbles: Vec::new(),
                capture: program::Outcome::default(),
                kind: None,
                started: false,
                native_completed: false,
            };
            let child = self.embedded.input(owner, given, t, &mut boundary);
            if child.is_some()
                && !boundary.started
                && !boundary.native_completed
                && input_boundary::InputBoundary::active(&boundary)
                && matches!(&input.kind, InputKind::Swipe(_) | InputKind::Drop(_))
            {
                let consumed =
                    child.as_ref().and_then(|out| out.inputs.last()).is_some_and(|input| input.consumed);
                input_boundary::InputBoundary::end_task(
                    &mut boundary,
                    program::Outcome { consumed, ..program::Outcome::default() },
                    false,
                );
            }
            child
        };
        let result = child.as_ref().and_then(|child| child.inputs.last());
        let accepted = result.is_some_and(|result| result.consumed);
        let consumed = parent.consumed || accepted;
        let text_input =
            result.is_some_and(|result| result.text_input) && self.program.identity(owner.thing).is_some();
        let native_drag_ready = result.is_some_and(|result| result.native_drag_ready);
        self.finish_task(parent, t, out);
        let native_drag_ready = native_drag_ready && self.source_can_receive(owner);
        self.flush_source_requests(t, out);
        if let Some(child) = child {
            out.schedule.vsync |= child.schedule.vsync;
        }
        out.inputs.extend(ids.iter().map(|&id| InputResult { id, consumed, text_input, native_drag_ready }));
        accepted
    }

    /// One task (07 §3) for a queued message.
    fn task(&mut self, queued: Queued, out: &mut TickOutput) {
        let message = queued.message;
        let t = message.t;
        match message.body {
            MessageBody::Launch(launch) => {
                self.environment = launch.environment.clone();
                self.cursors = launch.cursors.clone();
                self.input.environment(&self.environment);
                self.input.launch_modality(self.environment.modality);
                self.phase = Phase::Launched;
                let effects = self.program.launch(&self.pipeline.geometry(), &launch, t);
                out.requests.extend(effects.requests);
                self.input.queue_focus(effects.focus, None);
                self.diagnostics.extend(self.program.take_diagnostics());
                self.pipeline.invalidate();
                self.dirty = true;
            }
            MessageBody::Environment(update) => {
                if self.apply_environment(&update) {
                    self.pipeline.invalidate();
                }
                self.embedded.environment(&self.environment, t);
                self.input.environment(&self.environment);
                let mut task = TaskOut::default();
                {
                    let mut cx = Cx {
                        boundary: None,
                        program: &mut *self.program,
                        pipeline: &self.pipeline,
                        env: &self.environment,
                        t,
                        out: &mut task,
                    };
                    self.input.environment_task(&mut cx, &update);
                }
                self.finish_task(task, t, out);
                self.dirty = true;
                // The window lost system focus: the capture is cancelled, held
                // keys and wheel sequences end. 06 §5.11 item 2 puts this in
                // the environment task; it runs in the task right after it.
                if update.window_focused == Some(false) {
                    let mut task = TaskOut::default();
                    {
                        let mut cx = Cx {
                            boundary: None,
                            program: &mut *self.program,
                            pipeline: &self.pipeline,
                            env: &self.environment,
                            t,
                            out: &mut task,
                        };
                        self.input.window_blur(&mut cx);
                    }
                    self.finish_task(task, t, out);
                }
            }
            MessageBody::Input(input) => {
                self.input_task(input, &queued.input_ids, t, None, out);
            }
            MessageBody::Data(reply) => {
                let terminal = !matches!(&reply.part, desen_frame::DataPart::Update { .. });
                if let Some(route) = self.program.source_reply_route(reply.request, terminal) {
                    if self.program.identity(route.owner.thing).is_some() {
                        out.schedule.vsync |= self.embedded.send_data(route, reply.part, t);
                    }
                    // A recognised old generation never falls into the host
                    // ledger; parent ids are monotonic across source owners.
                    return;
                }
                if self.input.owns_drag_reply(reply.request) {
                    let mut task = TaskOut::default();
                    {
                        let mut cx = Cx {
                            boundary: None,
                            program: &mut *self.program,
                            pipeline: &self.pipeline,
                            env: &self.environment,
                            t,
                            out: &mut task,
                        };
                        self.input.drag_export_reply(&mut cx, &reply);
                    }
                    // A real pre-start refresh needs one current normal paint,
                    // even when no authored value changed since the last Frame.
                    self.repaint |= self.input.drag_export_frame_pending();
                    self.finish_task(task, t, out);
                    return;
                }
                let effects = self.program.data(&self.pipeline.geometry(), &reply, t);
                let task = TaskOut {
                    requests: effects.requests,
                    focus: effects.focus,
                    diagnostics: self.program.take_diagnostics(),
                    ..TaskOut::default()
                };
                self.finish_task(task, t, out);
                self.pipeline.invalidate();
                self.dirty = true;
            }
            MessageBody::Response(response) => {
                let image_revision = self.program.as_scene().image_revision();
                let effects = self.program.response(&self.pipeline.geometry(), &response, t);
                self.repaint |= image_revision != self.program.as_scene().image_revision();
                let task = TaskOut {
                    requests: effects.requests,
                    focus: effects.focus,
                    diagnostics: self.program.take_diagnostics(),
                    ..TaskOut::default()
                };
                self.finish_task(task, t, out);
                self.pipeline.invalidate();
                self.dirty = true;
            }
            MessageBody::Load(_) | MessageBody::Tick => {}
        }
    }

    /// Takes a task's requests, diagnostics and scroll changes.
    fn finish_task(&mut self, mut task: TaskOut, t: f64, out: &mut TickOutput) {
        for reply in task.deferred_data.drain(..) {
            self.stream.push(Message { t, body: MessageBody::Data(reply) });
            out.schedule.vsync = true;
        }
        if let Some(projection) = task.drag_projection {
            match self.pipeline.set_drag_projection(projection) {
                Ok(changed) => self.repaint |= changed,
                Err(message) => self.diagnostics.push(Diagnostic::new("R7005", message)),
            }
        }
        self.input.queue_focus(task.focus, task.focus_activation);
        self.sync_pointer_readouts();
        out.requests.extend(task.requests);
        self.diagnostics.extend(task.diagnostics);
        if let Some(strip) = task.strip {
            for (&thing, hold) in self.pipeline.scroll.iter_mut() {
                let hovered = strip == Some(thing);
                if hold.strip != hovered {
                    hold.strip = hovered;
                    hold.fade.set_hovered(hovered, t);
                    self.repaint = true;
                }
            }
        }
        for scrolled in task.scrolls {
            self.pipeline.scrolled(scrolled, t);
        }
        for overscroll in task.overscrolls {
            self.repaint |= self.pipeline.overscrolled(overscroll);
        }
        for thing in task.anchoring_skips {
            self.pipeline.suppress_anchoring(thing);
        }
        self.project_window_changes(out);
    }

    fn sync_pointer_readouts(&mut self) {
        let (pointer, delta) = self.input.pointer_state();
        let pointer = pointer.map(|p| Point::new(f64::from(p.x), f64::from(p.y)));
        let delta = Point::new(f64::from(delta.x), f64::from(delta.y));
        if self.pipeline.live.pointer != pointer {
            self.pipeline.live.pointer = pointer;
            self.program.readout_changed("interaction.pointer.position");
        }
        if self.pipeline.live.pointer_delta != delta {
            self.pipeline.live.pointer_delta = delta;
            self.program.readout_changed("interaction.pointer.delta");
        }
    }

    /// Applies an `environment` message; returns whether layout depends on
    /// what changed (viewport, density, direction).
    fn apply_environment(&mut self, update: &EnvironmentUpdate) -> bool {
        let before = view_of(&self.environment);
        let density = self.environment.density;
        apply_update(&mut self.environment, update);
        if density != self.environment.density {
            self.cursor = None;
        }
        view_of(&self.environment) != before
    }

    /// The effective cursor (schema/03 P3–P5), requested when it differs
    /// from the last one sent.
    fn cursor_request(&mut self) -> Option<Request> {
        let pointer = self.input.position?;
        let hits = &self.pipeline.hits;
        let painted = &self.pipeline.painted;
        let resolved_at = |index: Option<usize>| {
            let chain = std::iter::successors(index, |&i| hits.get(i).and_then(|h| h.parent))
                .filter_map(|i| painted.get(i).map(|p| p.cursor));
            cursor::resolve(chain)
        };
        let point = Point::new(f64::from(pointer.x), f64::from(pointer.y));
        let hit = hit_test(hits, point).and_then(|thing| hits.iter().position(|h| h.id == thing));
        let capture = self.input.capture_target().and_then(|c| hits.iter().position(|h| h.id == c));
        let gesture = self.input.drag_cursor().map(cursor::GestureCursor::Fixed).or_else(|| {
            self.input.claim().and_then(|kind| match kind {
                ClaimKind::Resize => {
                    self.input.resize_cursor(&self.pipeline).map(cursor::GestureCursor::Fixed)
                }
                ClaimKind::Rotate => Some(cursor::GestureCursor::Fixed(Cursor::Rotate)),
                ClaimKind::TextSelection => Some(cursor::GestureCursor::Fixed(Cursor::IBeam)),
                ClaimKind::ScrollPan => Some(cursor::GestureCursor::Fixed(Cursor::Grabbing)),
                _ => None,
            })
        });
        let effective = cursor::effective(
            gesture,
            capture.map(|c| resolved_at(Some(c))),
            self.input.zone_cursor(&self.pipeline, self.environment.density),
            false,
            hit.and_then(|h| hits.get(h)).is_some_and(|h| links::at(&self.pipeline, h.id, pointer).is_some()),
            hit.map(|h| resolved_at(Some(h))),
        );
        if self.cursor == Some(effective) {
            return None;
        }
        self.cursor = Some(effective);
        let image = if self.cursors.contains(&effective) {
            None
        } else {
            cursor::image(effective, self.environment.density)
        };
        Some(Request::Cursor { kind: effective, image })
    }

    /// This frame's runtime diagnostics, at most DIAGNOSTICS_PER_FRAME with
    /// R7211 last when more occurred (10 §5.3).
    fn take_core_diagnostics(&mut self) -> Vec<Diagnostic> {
        let mut all: Vec<Diagnostic> = self.diagnostics.drain(..).collect();
        if all.len() > DIAGNOSTICS_PER_FRAME {
            all.truncate(DIAGNOSTICS_PER_FRAME - 1);
            all.push(Diagnostic::new("R7211", "Further runtime diagnostics in this frame were suppressed."));
        }
        all
    }

    /// The window size in device px for the current environment.
    pub fn frame_size(&self) -> desen_frame::Size {
        device_size(&view_of(&self.environment))
    }
}

/// Writes to the same storage address within a frame come down to the last
/// (09 §5.2 item 3), which keeps its place.
fn coalesce_storage(requests: &mut Vec<Request>) {
    let mut keep = vec![true; requests.len()];
    for (i, request) in requests.iter().enumerate() {
        if let Request::StorageWrite { key, .. } = request {
            let later = requests
                .iter()
                .skip(i + 1)
                .any(|r| matches!(r, Request::StorageWrite { key: k, .. } if k == key));
            if later && let Some(k) = keep.get_mut(i) {
                *k = false;
            }
        }
    }
    let mut flags = keep.into_iter();
    requests.retain(|_| flags.next().unwrap_or(true));
}

/// Scrollbar fades (S12): the earliest due time goes to `schedule`; returns
/// whether one is fading now, which paints this frame and asks for vsync.
fn scrollbars_due(pipeline: &Pipeline, t: f64, schedule: &mut Schedule) -> bool {
    let mut fading = false;
    for hold in pipeline.scroll.values() {
        if let Some(due) = hold.fade.next_due(t) {
            if due <= t {
                fading = true;
                schedule.vsync = true;
            } else {
                schedule.due = Some(schedule.due.map_or(due, |d: f64| d.min(due)));
            }
        }
    }
    fading
}

/// The view the pipeline lays out for.
fn view_of(env: &EnvironmentValues) -> View {
    View {
        viewport: layout::Size::new(finite(env.viewport.width), finite(env.viewport.height)),
        density: if env.density.is_finite() && env.density > 0.0 { env.density } else { 1.0 },
        direction: match env.direction {
            desen_frame::Direction::Ltr => layout::Direction::Ltr,
            desen_frame::Direction::Rtl => layout::Direction::Rtl,
        },
    }
}

fn finite(v: f64) -> f64 {
    if v.is_finite() && v > 0.0 { v } else { 0.0 }
}

fn severity(severity: diag::Severity) -> Severity {
    match severity {
        diag::Severity::Error => Severity::Error,
        diag::Severity::Warning => Severity::Warning,
    }
}

fn runtime_diagnostic(d: &Diagnostic) -> RuntimeDiagnostic {
    RuntimeDiagnostic {
        code: d.code.to_string(),
        severity: severity(d.severity),
        message: d.message.clone(),
        subject: d.identity.clone(),
    }
}

/// A load-time diagnostic for the shell: its place goes before the message.
fn load_diagnostic(d: &Diagnostic) -> RuntimeDiagnostic {
    let place = match (d.file.is_empty(), d.location) {
        (true, _) => String::new(),
        (false, Some(at)) => format!("{}:{}:{}: ", d.file, at.line, at.column),
        (false, None) => format!("{}: ", d.file),
    };
    RuntimeDiagnostic {
        code: d.code.to_string(),
        severity: severity(d.severity),
        message: format!("{place}{}", d.message),
        subject: d.identity.clone(),
    }
}

/// Writes the fields an `environment` message carries (09 §4.5 item 1).
pub(crate) fn apply_update(env: &mut EnvironmentValues, update: &EnvironmentUpdate) {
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

#[cfg(test)]
impl Engine {
    pub(crate) fn native_frame_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        self.frame_context.as_ref().map_or(0, |_| std::mem::size_of::<crate::paint::FrameContext>())
            + self.pipeline.native_paint_heap_bytes(count, seen)
            + self.embedded.native_frame_heap_bytes(count, seen)
    }
    /// Source semantics output owners, separate from the native frame subtotal
    /// and from Runtime World's drawing byte room.
    #[cfg(test)]
    pub(crate) fn native_source_semantics_heap_bytes(&self, count: crate::base::bytes::Count) -> usize {
        let mut seen = crate::base::hash::WordSet::default();
        self.semantics.heap_bytes(count, &mut seen)
            + self.input.window.semantic_payload_bytes(count, &mut seen)
            + self.embedded_semantics.as_ref().map_or(0, |composition| composition.heap_bytes(count))
            + self.embedded.native_source_semantics_heap_bytes(count)
    }
}

#[cfg(test)]
pub(crate) mod oracle;
