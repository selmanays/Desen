//! One engine instance behind a window with everything around it that is
//! not AppKit: the load policy, launch, the environment the core has and
//! its changes, input ids, stored values and the tick planner.
//!
//! Every call takes the message time; the platform reads it from its
//! [`crate::clock::Clock`], tests choose it.

#![forbid(unsafe_code)]

use std::fs;

use desen_core::engine::Engine;
use desen_frame::{
    Cursor, DataReply, EnvironmentValues, HttpRequest, Input, InputKind, InputResult, Launch, Message,
    MessageBody, Response, RuntimeDiagnostic, Schedule, Size,
};
use desen_render_cpu::Renderer;
use desen_shell::host::{FrameReport, Host, HostOutput, ShellRequest};

use crate::Problem;
use crate::environment::{PlatformSettings, Readings, diff};
use crate::load::{Archives, Loaded, Source, load_release};
use crate::storage::{DataDir, DiskStorage, StorageWriter, StoreOp};
use crate::ticks::{TickPlanner, Wake};
use crate::update::Updater;

/// What one tick brought that the platform acts on. Stored values are
/// already written.
#[derive(Debug, Clone, PartialEq)]
pub struct Ticked {
    pub semantics: Option<desen_frame::SemanticsDiff>,
    pub frame: Option<FrameReport>,
    /// The density the frame was rendered at: its device px per point.
    pub density: f64,
    /// The requests other than `storage-write` and `storage-delete`.
    pub requests: Vec<ShellRequest>,
    pub inputs: Vec<InputResult>,
    pub schedule: Schedule,
    pub diagnostics: Vec<RuntimeDiagnostic>,
}

pub struct Session {
    host: Host,
    planner: TickPlanner,
    data: DataDir,
    storage: DiskStorage,
    /// The thread stored values are written on, once the platform asked
    /// for it; until then they are written as they come.
    writer: Option<StorageWriter>,
    source: Option<Source>,
    /// The registry's release that loaded, when it was one.
    release: Option<desen_shell::update::Release>,
    /// The open-time release check, when the app's build asks a registry.
    updater: Option<Updater>,
    /// The platform's latest readings.
    readings: Option<Readings>,
    /// The user's settings the platform read (07 §17 item 4).
    settings: PlatformSettings,
    /// The environment the core has: what `launch` sent, with every
    /// `environment` message since. `None` before launch.
    sent: Option<EnvironmentValues>,
    next_input: u64,
    /// The cursors the platform shows by itself (09 §4.3 item 5).
    cursors: Vec<Cursor>,
    /// The density of the last rendered frame.
    frame_density: f64,
    problems: Vec<Problem>,
}

impl Session {
    /// Loads (09 §7.3) into a new engine that renders with the CPU renderer.
    pub fn open(t: f64, archives: Archives, data: DataDir) -> Session {
        let host = Host::new(Box::new(Engine::new()), Box::new(Renderer::new()), Box::new(Renderer::new()));
        Session::with_host(host, t, archives, data)
    }

    pub fn open_with_bindings(
        t: f64,
        archives: Archives,
        data: DataDir,
        bindings: Option<Vec<u8>>,
    ) -> Session {
        let host = Host::new(Box::new(Engine::new()), Box::new(Renderer::new()), Box::new(Renderer::new()));
        Session::with_host_bindings(host, t, archives, data, bindings)
    }

    /// Loads into `host`.
    pub fn with_host(host: Host, t: f64, archives: Archives, data: DataDir) -> Session {
        Session::with_host_bindings(host, t, archives, data, None)
    }

    /// Loads into `host`, with the developer's bindings.
    pub fn with_host_bindings(
        mut host: Host,
        t: f64,
        archives: Archives,
        data: DataDir,
        bindings: Option<Vec<u8>>,
    ) -> Session {
        let mut problems = Vec::new();
        let build = archives.build.clone();
        let loaded = load_release(&mut host, t, archives, &data, &mut problems, bindings);
        let source = loaded.as_ref().map(|loaded: &Loaded| loaded.source);
        let release = loaded.as_ref().and_then(|loaded| loaded.release.clone());
        let updater = build.map(|build| Updater::new(build, data.clone(), loaded.map(|loaded| loaded.hash)));
        let storage = DiskStorage::new(data.storage());
        Session {
            host,
            planner: TickPlanner::new(),
            data,
            storage,
            writer: None,
            source,
            release,
            updater,
            readings: None,
            settings: PlatformSettings::default(),
            sent: None,
            next_input: 1,
            cursors: Vec::new(),
            frame_density: 1.0,
            problems,
        }
    }

    /// Where the running archive came from; `None` for an empty window.
    pub fn source(&self) -> Option<Source> {
        self.source
    }

    /// What runs, for the developer: where it came from, and the
    /// registry's version when it was a release.
    pub fn running(&self) -> String {
        let from = match self.source {
            None => return "nothing loaded".into(),
            Some(Source::Given) => "the given archive",
            Some(Source::Current) => "the current release",
            Some(Source::LastGood) => "the last archive that loaded",
            Some(Source::Bundled) => "the bundled archive",
        };
        match &self.release {
            Some(release) => format!("runs {from}, {} {}", release.identity, release.version),
            None => format!("runs {from}"),
        }
    }

    pub fn data(&self) -> &DataDir {
        &self.data
    }

    pub fn launched(&self) -> bool {
        self.sent.is_some()
    }

    /// The environment the core has, once launched.
    pub fn environment(&self) -> Option<&EnvironmentValues> {
        self.sent.as_ref()
    }

    /// The platform's latest readings; a change starts from them.
    pub fn readings(&self) -> Option<&Readings> {
        self.readings.as_ref()
    }

    /// Takes the platform's readings. Before launch they are what `launch`
    /// will send; after it, the fields that changed go to the core as an
    /// `environment` message (09 §4.5 item 1). Whether the app is
    /// suspended goes to the tick planner too.
    pub fn set_readings(&mut self, t: f64, readings: Readings) {
        self.planner.set_suspended(readings.suspended);
        self.readings = Some(readings);
        self.send_changes(t);
    }

    /// Takes the user's settings (07 §17 item 4); after launch those that
    /// changed go to the core, as the readings do.
    pub fn set_settings(&mut self, t: f64, settings: PlatformSettings) {
        self.settings = settings;
        self.send_changes(t);
    }

    /// The whole environment of the readings and the settings.
    fn values(&self) -> Option<EnvironmentValues> {
        let mut values = self.readings.as_ref()?.values();
        self.settings.apply(&mut values);
        Some(values)
    }

    /// After launch, the fields that changed since the core last heard of
    /// them, as one `environment` message; the core keeps its modality.
    fn send_changes(&mut self, t: f64) {
        let (Some(sent), Some(mut values)) = (&self.sent, self.values()) else { return };
        values.modality = sent.modality;
        if let Some(update) = diff(sent, &values) {
            self.sent = Some(values);
            self.send(t, MessageBody::Environment(update));
        }
    }

    /// The cursors `launch` lists: those the platform shows by itself.
    pub fn set_cursors(&mut self, cursors: Vec<Cursor>) {
        self.cursors = cursors;
    }

    /// Writes stored values on a thread of their own from now on, so a
    /// tick never waits for the disk. Returns whether it does: without a
    /// thread they keep being written as they come.
    pub fn write_in_background(&mut self) -> bool {
        if self.writer.is_none() {
            self.writer = StorageWriter::start(self.storage.clone());
        }
        self.writer.is_some()
    }

    /// Waits until every stored value sent so far is on disk: before the
    /// app ends, which runs no destructor. Returns whether a writer
    /// thread had them to write; without one they were written as they
    /// came.
    pub fn flush_storage(&mut self) -> bool {
        let Some(writer) = &self.writer else { return false };
        writer.flush();
        let problems = writer.take_problems();
        self.problems.extend(problems);
        true
    }

    /// Sends `launch` (09 §4.3): `seed`, the whole environment from the
    /// readings, every stored value, no deep link, and the platform's own
    /// cursors. Returns whether it launched: it needs a loaded archive and
    /// readings, and happens once.
    pub fn launch(&mut self, t: f64, seed: u64) -> bool {
        if self.source.is_none() || self.sent.is_some() {
            return false;
        }
        let Some(environment) = self.values() else { return false };
        let (storage, problems) = self.storage.snapshot();
        self.problems.extend(problems);
        if let Err(e) = fs::create_dir_all(self.storage.dir()) {
            self.problems.push(Problem(format!("cannot create {}: {e}", self.storage.dir().display())));
        }
        let launch = Launch {
            seed,
            environment: environment.clone(),
            storage,
            deep_link: None,
            cursors: self.cursors.clone(),
        };
        self.sent = Some(environment);
        self.send(t, MessageBody::Launch(launch));
        true
    }

    /// Sends an input with the next id (09 §4.1 item 3) and returns the id.
    /// Before launch nothing runs to take it.
    pub fn input(&mut self, t: f64, kind: InputKind) -> Option<u64> {
        if !self.launched() {
            return None;
        }
        let id = self.next_input;
        self.next_input += 1;
        self.send(t, MessageBody::Input(Input { id, kind }));
        Some(id)
    }

    /// Delivers the terminal reply to a platform system request.
    pub fn reply(&mut self, t: f64, reply: DataReply) {
        if self.launched() {
            self.send(t, MessageBody::Data(reply));
        }
    }

    /// Delivers a transport response through the same public engine message path.
    pub fn response(&mut self, t: f64, response: Response) {
        if self.launched() {
            self.send(t, MessageBody::Response(response));
        }
    }

    /// The release check's first request (09 §7.4), once launched; `None`
    /// when the build asks no registry, or later. The platform's HTTP
    /// client carries it and gives every part of the answers to
    /// [`Session::update_response`]. The check never changes what runs
    /// now.
    pub fn update_start(&mut self) -> Option<HttpRequest> {
        if !self.launched() {
            return None;
        }
        self.updater.as_mut()?.start()
    }

    /// A part of an answer to the release check; returns the next request
    /// when it calls for one. What it found goes to the problems once it
    /// is over (a note, or why it changed nothing).
    pub fn update_response(&mut self, response: Response) -> Option<HttpRequest> {
        let updater = self.updater.as_mut()?;
        let next = updater.response(response);
        self.problems.extend(updater.take_problems());
        if updater.done()
            && let Some(note) = updater.note()
        {
            self.problems.push(Problem(format!("release check: {note}")));
            self.updater = None;
        } else if updater.done() {
            self.updater = None;
        }
        next
    }

    /// Whether the release check waits for an answer.
    pub fn updating(&self) -> bool {
        self.updater.as_ref().is_some_and(Updater::waiting)
    }

    /// Sends `tick` (09 §4.8), writes the stored values it asks for in
    /// order (09 §5.2), and returns the rest.
    pub fn tick(&mut self, t: f64) -> Ticked {
        let density = self.sent.as_ref().map_or(1.0, |e| e.density);
        let report = match self.host.send(Message { t, body: MessageBody::Tick }) {
            HostOutput::Tick(report) => report,
            HostOutput::None | HostOutput::Load(_) => Default::default(),
        };
        self.planner.ticked(report.schedule);
        if report.frame.is_some() {
            self.frame_density = density;
        }
        let mut requests = Vec::new();
        for request in report.requests {
            let op = match request {
                ShellRequest::StorageWrite { key, value } => StoreOp::Write { key, value },
                ShellRequest::StorageDelete { key } => StoreOp::Delete { key },
                other => {
                    requests.push(other);
                    continue;
                }
            };
            let written = match (&self.writer, op) {
                (Some(writer), op) => {
                    writer.push(op);
                    Ok(())
                }
                (None, StoreOp::Write { key, value }) => self.storage.write(&key, &value),
                (None, StoreOp::Delete { key }) => self.storage.delete(&key),
            };
            if let Err(problem) = written {
                self.problems.push(problem);
            }
        }
        Ticked {
            frame: report.frame,
            semantics: report.semantics,
            density,
            requests,
            inputs: report.inputs,
            schedule: report.schedule,
            diagnostics: report.diagnostics,
        }
    }

    /// Whether a display-link callback (`vsync`) or a timer callback at
    /// `now` ticks (07 §2.3; see [`crate::ticks`]).
    pub fn ticks(&self, now: f64, vsync: bool) -> bool {
        self.planner.ticks(now, vsync)
    }

    /// What the platform arms next.
    pub fn wake(&self, now: f64) -> Wake {
        self.planner.wake(now)
    }

    /// Whether the app is suspended, as the last readings said.
    pub fn suspended(&self) -> bool {
        self.planner.suspended()
    }

    /// The last frame: premultiplied RGBA8, `frame_size()` large.
    pub fn pixels(&self) -> &[u8] {
        self.host.pixels()
    }

    /// A platform decoder repaints its actual resource in the retained scene.
    /// No message timestamp, input, runtime task or core Frame is fabricated.
    pub fn accepts_media(&self, id: u64) -> bool {
        self.host.accepts_media(id)
    }
    pub fn media(&mut self, image: desen_frame::ImageResource) -> Option<FrameReport> {
        self.host.media(image)
    }

    pub fn frame_size(&self) -> Size {
        self.host.size()
    }

    /// The density the last frame was rendered at.
    pub fn frame_density(&self) -> f64 {
        self.frame_density
    }

    /// What went wrong since the last call, for the platform to report:
    /// the background writer's failures too.
    pub fn take_problems(&mut self) -> Vec<Problem> {
        if let Some(writer) = &self.writer {
            self.problems.extend(writer.take_problems());
        }
        std::mem::take(&mut self.problems)
    }

    fn send(&mut self, t: f64, body: MessageBody) {
        self.host.send(Message { t, body });
        self.planner.message();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;

    use desen_core::engine::Reply;
    use desen_frame::{
        ColorScheme, Contrast, Direction, Frame, Insets, Layer, LoadResult, Modality, Os, PointerKind, Rect,
        Request, Resources, TickOutput, Viewport,
    };
    use desen_shell::host::Core;
    use desen_shell::raster::Raster;

    use super::*;
    use crate::environment::Device;
    use crate::storage::tests::TempDir;

    /// Records every message; answers `load` with success and each tick
    /// with a frame of the environment's size plus the scripted requests.
    #[derive(Clone, Default)]
    struct Recorder {
        seen: Rc<RefCell<Vec<Message>>>,
        requests: Rc<RefCell<Vec<Request>>>,
        density: Rc<RefCell<(f64, f64, f64)>>,
    }

    impl Core for Recorder {
        fn send(&mut self, message: Message) -> Reply {
            let reply = match &message.body {
                MessageBody::Load(_) => {
                    Reply::Load(LoadResult { hash: [0; 32], ok: true, reason: None, diagnostics: Vec::new() })
                }
                MessageBody::Launch(launch) => {
                    let e = &launch.environment;
                    *self.density.borrow_mut() = (e.viewport.width, e.viewport.height, e.density);
                    Reply::None
                }
                MessageBody::Environment(update) => {
                    let mut d = self.density.borrow_mut();
                    if let Some(v) = update.viewport {
                        (d.0, d.1) = (v.width, v.height);
                    }
                    if let Some(density) = update.density {
                        d.2 = density;
                    }
                    Reply::None
                }
                MessageBody::Tick => {
                    let (w, h, density) = *self.density.borrow();
                    let size = Size { width: (w * density) as u32, height: (h * density) as u32 };
                    let frame = Frame {
                        size,
                        root: Layer::plain(1),
                        resources: Resources::default(),
                        damage: vec![Rect::new(0.0, 0.0, 1.0, 1.0)],
                    };
                    Reply::Tick(Box::new(TickOutput {
                        frame: Some(frame),
                        requests: std::mem::take(&mut *self.requests.borrow_mut()),
                        schedule: Schedule { due: Some(message.t + 1000.0), vsync: false },
                        ..TickOutput::default()
                    }))
                }
                _ => Reply::None,
            };
            self.seen.borrow_mut().push(message);
            reply
        }
    }

    struct NoRaster;

    impl Raster for NoRaster {
        fn render(&mut self, _: &Frame, _: &mut [u8]) {}
    }

    fn readings(width: f64, density: f64) -> Readings {
        Readings {
            device: Device {
                os: Os::Macos,
                pointer: PointerKind::Fine,
                touch: false,
                hover: true,
                keyboard: true,
                modality: Modality::Pointer,
            },
            viewport: Viewport {
                width,
                height: 100.0,
                safe_area: Insets { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 },
            },
            density,
            color_scheme: ColorScheme::Light,
            locale: "en-US".into(),
            direction: Direction::Ltr,
            time_zone: "UTC".into(),
            text_scale: 1.0,
            reduced_motion: false,
            reduced_transparency: false,
            contrast: Contrast::Standard,
            window_focused: true,
            fullscreen: false,
            suspended: false,
        }
    }

    fn session(temp: &TempDir) -> (Session, Recorder) {
        let core = Recorder::default();
        let host = Host::new(Box::new(core.clone()), Box::new(NoRaster), Box::new(NoRaster));
        let archives = Archives { given: Some(b"archive".to_vec()), bundled: None, build: None, app: None };
        (Session::with_host(host, 1.0, archives, DataDir::new(temp.0.clone())), core)
    }

    fn bodies(core: &Recorder) -> Vec<String> {
        core.seen
            .borrow()
            .iter()
            .map(|m| match &m.body {
                MessageBody::Load(_) => "load".to_string(),
                MessageBody::Launch(l) => format!("launch {} values", l.storage.len()),
                MessageBody::Environment(u) => {
                    format!("environment {:?} {:?}", u.viewport.map(|v| v.width), u.density)
                }
                MessageBody::Input(i) => format!("input {}", i.id),
                MessageBody::Tick => "tick".to_string(),
                other => format!("{other:?}"),
            })
            .collect()
    }

    #[test]
    fn readings_before_launch_are_launched_and_changes_after_it_are_sent() {
        let temp = TempDir::new("session-env");
        let (mut s, core) = session(&temp);
        assert_eq!(s.source(), Some(Source::Given));
        assert_eq!(s.input(2.0, InputKind::Back), None, "nothing runs before launch");
        assert!(!s.launch(2.0, 7), "no readings yet");
        s.set_readings(2.0, readings(300.0, 1.0));
        s.set_readings(2.5, readings(320.0, 1.0));
        s.set_cursors(vec![desen_frame::Cursor::Default, desen_frame::Cursor::IBeam]);
        assert!(s.launch(3.0, 7));
        assert!(!s.launch(3.0, 7), "once");
        assert!(temp.0.join("storage").is_dir(), "the storage folder exists from launch on");
        {
            let seen = core.seen.borrow();
            let MessageBody::Launch(launch) = &seen[1].body else { panic!("launch second") };
            assert_eq!((launch.seed, launch.environment.viewport.width), (7, 320.0));
            assert_eq!(launch.cursors, [desen_frame::Cursor::Default, desen_frame::Cursor::IBeam]);
            assert_eq!(launch.environment, readings(320.0, 1.0).values());
        }
        s.set_readings(4.0, readings(320.0, 1.0));
        s.set_readings(5.0, readings(400.0, 2.0));
        assert_eq!(s.input(6.0, InputKind::Back), Some(1));
        assert_eq!(s.input(6.0, InputKind::Back), Some(2));
        assert_eq!(
            bodies(&core),
            ["load", "launch 0 values", "environment Some(400.0) Some(2.0)", "input 1", "input 2"]
        );
        assert_eq!(s.environment().map(|e| e.density), Some(2.0));
        assert!(s.take_problems().is_empty());
    }

    #[test]
    fn settings_go_with_launch_and_their_changes_after_it() {
        let temp = TempDir::new("session-settings");
        let (mut s, core) = session(&temp);
        let settings = PlatformSettings::from_macos(0.4, 0.3, 0.05, Some(600.0), Some(400.0));
        s.set_settings(1.5, settings);
        s.set_readings(2.0, readings(300.0, 1.0));
        s.launch(3.0, 7);
        s.set_settings(4.0, settings);
        s.set_settings(5.0, PlatformSettings { caret_blink: Some(0.0), ..settings });
        let seen = core.seen.borrow();
        let MessageBody::Launch(launch) = &seen[1].body else { panic!("launch second") };
        assert_eq!(
            (launch.environment.multi_click, launch.environment.caret_blink),
            (Some(400.0), Some(500.0))
        );
        assert_eq!(launch.environment.key_repeat.map(|k| k.delay), Some(300.0));
        // The same settings again change nothing; a new blink is sent.
        assert_eq!(seen.len(), 3);
        let MessageBody::Environment(update) = &seen[2].body else { panic!("an environment message") };
        assert_eq!(update.caret_blink, Some(Some(0.0)));
        assert_eq!((update.multi_click, update.viewport), (None, None));
        // Readings keep the settings.
        drop(seen);
        s.set_readings(6.0, readings(310.0, 1.0));
        assert_eq!(s.environment().map(|e| e.caret_blink), Some(Some(0.0)));
    }

    #[test]
    fn the_core_keeps_its_modality() {
        let temp = TempDir::new("session-modality");
        let (mut s, core) = session(&temp);
        s.set_readings(2.0, readings(300.0, 1.0));
        s.launch(3.0, 7);
        // The launch said pointer; readings always say pointer too, so a
        // change of anything else never sends a modality.
        s.set_readings(4.0, readings(310.0, 1.0));
        let seen = core.seen.borrow();
        let MessageBody::Environment(update) = &seen[2].body else { panic!("an environment message") };
        assert_eq!(update.modality, None);
        assert_eq!(s.environment().map(|e| e.modality), Some(Modality::Pointer));
    }

    #[test]
    fn ticks_follow_the_planner_and_frames_carry_their_density() {
        let temp = TempDir::new("session-ticks");
        let (mut s, _) = session(&temp);
        s.set_readings(2.0, readings(300.0, 1.0));
        s.launch(3.0, 7);
        assert!(s.ticks(3.0, true));
        assert_eq!(s.wake(3.0), Wake::Vsync);
        let ticked = s.tick(4.0);
        assert_eq!(ticked.frame.as_ref().map(|f| (f.width, f.height)), Some((300, 100)));
        assert_eq!((ticked.density, s.frame_density()), (1.0, 1.0));
        assert!(!s.ticks(5.0, true));
        assert_eq!(s.wake(5.0), Wake::At(1004.0));
        // A density change: the next frame is twice as large, and the
        // frame shown until then keeps its density.
        s.set_readings(6.0, readings(300.0, 2.0));
        assert_eq!(s.frame_density(), 1.0);
        assert!(s.ticks(6.0, true));
        let ticked = s.tick(7.0);
        assert_eq!(ticked.frame.as_ref().map(|f| (f.width, f.height)), Some((600, 200)));
        assert_eq!((ticked.density, s.frame_density()), (2.0, 2.0));
        assert_eq!(s.frame_size(), Size { width: 600, height: 200 });
    }

    #[test]
    fn a_hidden_window_suspends_the_app() {
        let temp = TempDir::new("session-suspend");
        let (mut s, core) = session(&temp);
        s.set_readings(2.0, readings(300.0, 1.0));
        s.launch(3.0, 7);
        s.tick(4.0);
        assert_eq!(s.wake(5.0), Wake::At(1004.0));
        // Hidden: the core hears it at once, by the timer, and the due
        // time then waits.
        let mut hidden = readings(300.0, 1.0);
        hidden.suspended = true;
        s.set_readings(6.0, hidden.clone());
        assert!(s.suspended());
        assert_eq!(s.environment().map(|e| e.suspended), Some(true));
        assert_eq!(s.wake(6.0), Wake::At(6.0));
        assert!(s.ticks(6.0, false));
        s.tick(7.0);
        assert_eq!(s.wake(2000.0), Wake::Idle, "the due time waits");
        assert!(!s.ticks(2000.0, false) && !s.ticks(2000.0, true));
        // An input still ticks.
        s.input(2001.0, InputKind::Back);
        assert!(s.ticks(2001.0, false));
        s.tick(2002.0);
        // Shown again: the next vsync ticks and runs the late timer.
        s.set_readings(3000.0, readings(300.0, 1.0));
        assert!(!s.suspended());
        assert_eq!(s.wake(3000.0), Wake::Vsync);
        assert!(s.ticks(3001.0, true));
        let seen = core.seen.borrow();
        let suspensions: Vec<Option<bool>> = seen
            .iter()
            .filter_map(|m| match &m.body {
                MessageBody::Environment(update) => Some(update.suspended),
                _ => None,
            })
            .collect();
        assert_eq!(suspensions, [Some(true), Some(false)]);
    }

    #[test]
    fn stored_values_are_written_in_order_and_other_requests_pass_on() {
        let temp = TempDir::new("session-storage");
        let (mut s, core) = session(&temp);
        s.set_readings(2.0, readings(300.0, 1.0));
        s.launch(3.0, 7);
        core.requests.borrow_mut().extend([
            Request::StorageWrite { key: [1; 32], value: b"one".to_vec() },
            Request::ClipboardWrite { text: "x".into() },
            Request::StorageWrite { key: [2; 32], value: b"two".to_vec() },
            Request::StorageDelete { key: [1; 32] },
            Request::StorageWrite { key: [2; 32], value: b"two again".to_vec() },
        ]);
        let ticked = s.tick(4.0);
        assert_eq!(ticked.requests, [ShellRequest::ClipboardWrite { text: "x".into() }]);
        assert!(!s.flush_storage(), "no writer thread: written in the tick");
        let (values, problems) = DiskStorage::new(temp.0.join("storage")).snapshot();
        assert!(problems.is_empty());
        assert_eq!(values, [([2; 32], b"two again".to_vec())]);
        // The next session launches with them.
        let (mut again, core) = session(&temp);
        again.set_readings(5.0, readings(300.0, 1.0));
        again.launch(6.0, 8);
        let seen = core.seen.borrow();
        let MessageBody::Launch(launch) = &seen[1].body else { panic!("launch second") };
        assert_eq!(launch.storage, [([2; 32], b"two again".to_vec())]);
    }

    #[test]
    fn stored_values_can_be_written_in_the_background() {
        let temp = TempDir::new("session-background");
        let (mut s, core) = session(&temp);
        assert!(s.write_in_background());
        s.set_readings(2.0, readings(300.0, 1.0));
        s.launch(3.0, 7);
        core.requests.borrow_mut().extend([
            Request::StorageWrite { key: [3; 32], value: b"three".to_vec() },
            Request::ClipboardWrite { text: "x".into() },
            Request::StorageWrite { key: [3; 32], value: b"three again".to_vec() },
        ]);
        let ticked = s.tick(4.0);
        assert_eq!(ticked.requests, [ShellRequest::ClipboardWrite { text: "x".into() }]);
        assert!(s.flush_storage(), "the writer thread had them");
        let (values, problems) = DiskStorage::new(temp.0.join("storage")).snapshot();
        assert!(problems.is_empty());
        assert_eq!(values, [([3; 32], b"three again".to_vec())]);
        // A failure comes back as a problem: a folder where the value goes.
        fs::create_dir_all(temp.0.join("storage").join(desen_core::base::sha256::to_hex(&[4; 32]))).unwrap();
        core.requests.borrow_mut().push(Request::StorageWrite { key: [4; 32], value: b"four".to_vec() });
        s.tick(5.0);
        s.flush_storage();
        assert_eq!(s.take_problems().len(), 1);
        // Dropping the session writes what is queued.
        core.requests.borrow_mut().push(Request::StorageWrite { key: [5; 32], value: b"five".to_vec() });
        s.tick(6.0);
        drop(s);
        let (values, _) = DiskStorage::new(temp.0.join("storage")).snapshot();
        assert!(values.contains(&([5; 32], b"five".to_vec())));
    }

    #[test]
    fn an_empty_window_never_launches() {
        let temp = TempDir::new("session-empty");
        let host = Host::new(Box::new(Recorder::default()), Box::new(NoRaster), Box::new(NoRaster));
        let mut s = Session::with_host(host, 1.0, Archives::default(), DataDir::new(temp.0.clone()));
        assert_eq!(s.source(), None);
        s.set_readings(2.0, readings(300.0, 1.0));
        assert!(!s.launch(3.0, 7));
        assert_eq!(s.take_problems().len(), 1, "nothing could be loaded");
        assert!(!s.ticks(4.0, true));
    }
}
