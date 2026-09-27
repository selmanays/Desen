//! The engine instance a shell drives with the message stream (spec 09 §4–§6,
//! 07 §2).
//!
//! [`Engine::send`] takes every shell message. `load` is answered at once
//! with its `load-result`; `launch`, inputs, environment changes, responses
//! and data wait in the [`stream::Stream`] until a `tick`, which runs one
//! frame (07 §2.2): a task per queued message in stream order, the layout
//! phase, paint, and the tick's outputs (09 §5.1).
//!
//! The running package is reached through [`scene::Scene`]: the frame
//! pipeline ([`pipeline`], [`draw`]) reads the top layer's things and
//! their leaves from it and writes the layout readouts back.

pub mod cursor;
pub mod draw;
pub mod hit;
pub mod load;
pub mod pipeline;
pub mod scene;
pub mod stream;
pub mod style;
pub mod text;

use desen_frame::{
    Cursor, EnvironmentUpdate, EnvironmentValues, InputKind, InputResult, LoadFailure, LoadResult, Message,
    MessageBody, PointerPhase, Request, RuntimeDiagnostic, Schedule, Severity, TickOutput,
};

use crate::diag::{self, Diagnostic};
use crate::layout::{self, Point};

use self::draw::{Editing, device_size};
use self::hit::hit_test;
use self::load::{LoadedDocument, load_document};
use self::pipeline::{PhaseReport, Pipeline, View};
use self::scene::Scene;
use self::stream::{Queued, Stream};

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

/// One engine instance: a running package behind the message stream.
pub struct Engine {
    phase: Phase,
    stream: Stream,
    /// The document of the last successful `load`.
    document: Option<LoadedDocument>,
    scene: Option<Box<dyn Scene>>,
    environment: EnvironmentValues,
    /// The shell's own cursors (09 §4.3 item 5).
    cursors: Vec<Cursor>,
    pipeline: Pipeline,
    editing: Option<Editing>,
    /// Something a frame shows may have changed since the last paint.
    dirty: bool,
    /// The primary pointer's last position in viewport px, while it is in
    /// the window (06 §4.13).
    pointer: Option<Point>,
    /// The cursor last requested (09 §5.8 item 1).
    cursor: Option<Cursor>,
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
    pub fn new() -> Self {
        Engine {
            phase: Phase::Empty,
            stream: Stream::new(),
            document: None,
            scene: None,
            environment: default_environment(),
            cursors: Vec::new(),
            pipeline: Pipeline::new(),
            editing: None,
            dirty: false,
            pointer: None,
            cursor: None,
            dropped: Vec::new(),
            diagnostics: Vec::new(),
        }
    }

    /// An engine that runs `scene` instead of a loaded package: it takes
    /// `launch` without a `load`. Headless tests drive the pipeline this way.
    pub fn with_scene(scene: Box<dyn Scene>) -> Self {
        Engine { phase: Phase::Loaded, scene: Some(scene), ..Engine::new() }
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

    /// The load steps (09 §7.3). Checking comes with the checker; until
    /// then a package that parses loads.
    fn load(&mut self, load: &desen_frame::Load) -> LoadResult {
        match load_document(load) {
            Ok(document) => {
                let result = LoadResult {
                    hash: document.hash,
                    ok: true,
                    reason: None,
                    diagnostics: document.diagnostics.iter().map(load_diagnostic).collect(),
                };
                self.document = Some(document);
                self.phase = Phase::Loaded;
                result
            }
            Err(error) => {
                let mut diagnostics = vec![load_diagnostic(&Diagnostic::new(
                    "R7401",
                    format!("The package failed to load: {}.", failure_name(error.reason)),
                ))];
                diagnostics.extend(error.diagnostics.iter().map(load_diagnostic));
                LoadResult { hash: error.hash, ok: false, reason: Some(error.reason), diagnostics }
            }
        }
    }

    /// One frame (07 §2.2) at time `t`.
    fn tick(&mut self, t: f64) -> TickOutput {
        let mut out = TickOutput::default();
        for queued in self.stream.take() {
            self.task(queued, &mut out);
        }
        out.inputs.extend(self.dropped.drain(..).map(|id| InputResult { id, consumed: false }));
        if self.phase == Phase::Launched
            && let Some(scene) = self.scene.as_deref_mut()
        {
            let view = view_of(&self.environment);
            // The scene changes only in tasks: a frame without one has no
            // layout work unless layout left some for it.
            let report = if self.dirty || self.pipeline.needs_layout() {
                self.pipeline.layout_phase(scene, &view, self.editing.as_ref())
            } else {
                PhaseReport::default()
            };
            if report.overflowed {
                self.diagnostics.push(Diagnostic::new(
                    "R7205",
                    "Layout input was still changing after 3 layout passes; the rest waits for the next frame.",
                ));
                out.schedule.vsync = true;
            }
            let animating = scrollbars_due(&self.pipeline, t, &mut out.schedule);
            if self.dirty || report.passes > 0 || animating {
                out.frame = self.pipeline.draw(scene, &view, t, self.editing.as_ref());
            }
            self.dirty = false;
            if let Some(request) = self.cursor_request() {
                out.requests.push(request);
            }
        }
        out.diagnostics = self.take_diagnostics();
        out
    }

    /// One task (07 §3) for a queued message.
    fn task(&mut self, queued: Queued, out: &mut TickOutput) {
        let message = queued.message;
        match message.body {
            MessageBody::Launch(launch) => {
                self.environment = launch.environment;
                self.cursors = launch.cursors;
                self.phase = Phase::Launched;
                self.pipeline.invalidate();
                self.dirty = true;
            }
            MessageBody::Environment(update) => {
                if self.apply_environment(&update) {
                    self.pipeline.invalidate();
                }
                self.dirty = true;
            }
            MessageBody::Input(input) => {
                self.dirty = true;
                if let InputKind::Pointer(pointer) = &input.kind {
                    self.pointer = match pointer.kind {
                        PointerPhase::Leave => None,
                        _ => Some(Point::new(f64::from(pointer.position.x), f64::from(pointer.position.y))),
                    };
                }
                out.inputs.extend(queued.input_ids.iter().map(|&id| InputResult { id, consumed: false }));
            }
            // No request of this engine is answered with a response or
            // data yet; a stray answer is dropped (09 §4.6 item 2).
            MessageBody::Response(_) | MessageBody::Data(_) => {}
            MessageBody::Load(_) | MessageBody::Tick => {}
        }
    }

    /// Applies an `environment` message; returns whether layout depends on
    /// what changed (viewport, density, direction).
    fn apply_environment(&mut self, update: &EnvironmentUpdate) -> bool {
        let before = view_of(&self.environment);
        apply_update(&mut self.environment, update);
        view_of(&self.environment) != before
    }

    /// The effective cursor at the pointer (schema/03 P3–P5), requested when
    /// it differs from the last one sent.
    fn cursor_request(&mut self) -> Option<Request> {
        let pointer = self.pointer?;
        let hits = &self.pipeline.hits;
        let painted = &self.pipeline.painted;
        let hit = hit_test(hits, pointer).and_then(|thing| hits.iter().position(|h| h.id == thing));
        let chain = std::iter::successors(hit, |&i| hits.get(i).and_then(|h| h.parent))
            .filter_map(|i| painted.get(i).map(|p| p.cursor));
        let resolved = cursor::resolve(chain);
        let effective = cursor::effective(None, None, None, false, false, hit.map(|_| resolved));
        if self.cursor == Some(effective) {
            return None;
        }
        self.cursor = Some(effective);
        Some(Request::Cursor { kind: effective, image: None })
    }

    /// This frame's runtime diagnostics, at most DIAGNOSTICS_PER_FRAME with
    /// R7211 last when more occurred (10 §5.3).
    fn take_diagnostics(&mut self) -> Vec<RuntimeDiagnostic> {
        let mut all: Vec<RuntimeDiagnostic> =
            self.diagnostics.drain(..).map(|d| runtime_diagnostic(&d)).collect();
        if all.len() > DIAGNOSTICS_PER_FRAME {
            all.truncate(DIAGNOSTICS_PER_FRAME - 1);
            all.push(runtime_diagnostic(&Diagnostic::new(
                "R7211",
                "Further runtime diagnostics in this frame were suppressed.",
            )));
        }
        all
    }

    /// The window size in device px for the current environment.
    pub fn frame_size(&self) -> desen_frame::Size {
        device_size(&view_of(&self.environment))
    }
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

fn failure_name(reason: LoadFailure) -> &'static str {
    match reason {
        LoadFailure::Hash => "the archive does not match its hash",
        LoadFailure::Archive => "the archive is malformed",
        LoadFailure::Header => "the manifest has no `desen 1` header",
        LoadFailure::Engine => "this engine cannot run it",
        LoadFailure::Check => "it has errors",
    }
}

/// DEFAULT_ENVIRONMENT (07 §17) plus the shell fields of 09 §4.5 at what a
/// shell reports when it knows nothing: no platform settings, not suspended,
/// no clipboard formats, every permission `prompt`. An engine lays out with
/// it until `launch` brings the real values.
pub fn default_environment() -> EnvironmentValues {
    use desen_frame::{
        ColorScheme, Contrast, Direction, Insets, Modality, Os, Permission, Permissions, PointerKind,
        ShellKind, Viewport,
    };
    EnvironmentValues {
        viewport: Viewport {
            width: 1280.0,
            height: 800.0,
            safe_area: Insets { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 },
        },
        density: 1.0,
        pointer: PointerKind::Fine,
        touch: false,
        hover: true,
        keyboard: true,
        modality: Modality::Pointer,
        os: Os::Linux,
        shell: ShellKind::Web,
        color_scheme: ColorScheme::Light,
        locale: "en".into(),
        direction: Direction::Ltr,
        time_zone: "UTC".into(),
        reduced_motion: false,
        reduced_transparency: false,
        contrast: Contrast::Standard,
        text_scale: 1.0,
        window_focused: true,
        fullscreen: false,
        multi_click: None,
        key_repeat: None,
        caret_blink: None,
        scroll_line: None,
        suspended: false,
        clipboard_formats: None,
        permissions: Permissions {
            camera: Permission::Prompt,
            microphone: Permission::Prompt,
            notifications: Permission::Prompt,
        },
    }
}

/// Writes the fields an `environment` message carries (09 §4.5 item 1).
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
