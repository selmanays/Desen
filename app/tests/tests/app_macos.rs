//! Desen App behind the macOS shell's session, without AppKit:
//! it loads from its folder, launches with a macOS environment, draws its
//! first frame, stores nothing, and a second session on that folder starts
//! from the last archive that loaded.

// Test helpers outside `#[test]` functions may unwrap.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use desen_core::engine::{Engine, Reply};
use desen_frame::{
    ColorScheme, Contrast, Direction, InputKind, Insets, Message, MessageBody, Modifiers, Point,
    PointerButton, PointerInput, PointerPhase, PointerType, Severity, Size, Viewport, WheelInput,
    WheelSource, WheelUnit,
};
use desen_render_cpu::Renderer;
use desen_shell::host::{Core, Host};
use desen_shell::pixels::PixelRect;
use desen_shell_macos::runtime::environment::Readings;
use desen_shell_macos::runtime::load::{Archives, Source};
use desen_shell_macos::runtime::session::{Session, Ticked};
use desen_shell_macos::runtime::storage::DataDir;
use desen_shell_macos::runtime::{DEVICE, TEXT_SCALE};
#[path = "support/cloud.rs"]
mod cloud;
#[path = "support/project.rs"]
mod project;

const W: u32 = 1280;
const H: u32 = 800;
const ROOT: &str = "screens/playground.dsn#playground";
const EDITOR_ROOT: &str = "screens/playground.dsn#playground/editor";

fn package() -> PathBuf {
    std::env::var_os("DESEN_APP_TEST_SOURCE")
        .map(PathBuf::from)
        .unwrap_or_else(|| Path::new(env!("CARGO_MANIFEST_DIR")).join("../project/desen.package"))
}

fn archive() -> Vec<u8> {
    desen_core::base::archive::archive_folder(&package()).unwrap().to_bytes()
}

/// A fresh folder under the system's temporary folder, removed on drop.
struct TempDir(PathBuf);

impl TempDir {
    fn new(name: &str) -> TempDir {
        let dir = std::env::temp_dir().join(format!("desen-macos-playground-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The engine behind the session, shared so the test can find things.
struct Shared {
    engine: Rc<RefCell<Engine>>,
    bindings: Option<Vec<u8>>,
}

impl Core for Shared {
    fn send(&mut self, mut message: Message) -> Reply {
        if let MessageBody::Load(load) = &mut message.body {
            load.bindings = self.bindings.clone();
        }
        self.engine.borrow_mut().send(message)
    }
}

fn readings() -> Readings {
    Readings {
        device: DEVICE,
        viewport: Viewport {
            width: f64::from(W),
            height: f64::from(H),
            safe_area: Insets { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 },
        },
        density: 1.0,
        color_scheme: ColorScheme::Light,
        locale: "en-US".into(),
        direction: Direction::Ltr,
        time_zone: "UTC".into(),
        text_scale: TEXT_SCALE,
        reduced_motion: false,
        reduced_transparency: false,
        contrast: Contrast::Standard,
        window_focused: true,
        fullscreen: false,
        suspended: false,
    }
}

struct Mac {
    session: Session,
    engine: Rc<RefCell<Engine>>,
    t: f64,
    cloud: Option<cloud::Cloud>,
}

impl Mac {
    fn open_project(&mut self, archive: &[u8]) {
        if let Some(cloud) = &mut self.cloud {
            let saved = cloud.seed(archive, "Fixture project");
            let desen_core::base::json::Json::String(id) = saved.get("id").unwrap() else {
                panic!("a seeded project's identity")
            };
            let suffix = format!("/project[\"{id}\"]");
            let refresh = self.find_suffix("/refresh").expect("the visible Refresh control");
            let (x, y) = self.center(refresh);
            self.click(x, y);
            let row = self.find_suffix(&suffix).expect("the authenticated project's visible row");
            let (x, y) = self.center(row);
            self.click(x, y);
            let workspace = if self.shared_editor() {
                "sidebar/templates-panel/template[\"editor-workspace\"]"
            } else {
                "sidebar/pages-panel/page[\"playground\"]"
            };
            let row = self.find(&self.editor_path(workspace)).expect("the authored editor workspace");
            let (x, y) = self.center(row);
            self.click(x, y);
            return;
        }
        let open = self
            .find(&format!("{EDITOR_ROOT}/project-controls/open"))
            .or_else(|| self.find(&format!("{ROOT}/sidebar/project-panel/open")))
            .expect("Open project");
        let (x, y) = self.center(open);
        self.pointer(PointerPhase::Move, x, y);
        self.pointer(PointerPhase::Down, x, y);
        self.pointer(PointerPhase::Up, x, y);
        let out = self.tick();
        let request = out
            .requests
            .iter()
            .find_map(|request| match request {
                desen_shell::host::ShellRequest::Store {
                    id,
                    operation: desen_frame::StoreOperation::Open,
                    ..
                } => Some(*id),
                _ => None,
            })
            .expect("the folder request");
        self.t += 1.0;
        self.session.reply(self.t, project::open_reply(request, archive));
        self.tick();
    }

    /// Loads, launches and draws the first frame.
    fn open(data: &Path, archives: Archives) -> (Mac, Ticked) {
        let chosen = archives.given.clone().unwrap_or_else(|| {
            let folder = DataDir::new(data.to_path_buf());
            std::fs::read(folder.last_good_archive().expect("a last-good record")).unwrap()
        });
        let bindings = cloud::bindings(&chosen);
        let cloud = bindings.as_ref().map(|_| cloud::Cloud::new());
        let engine = Rc::new(RefCell::new(Engine::new()));
        let host = Host::new(
            Box::new(Shared { engine: engine.clone(), bindings }),
            Box::new(Renderer::new()),
            Box::new(Renderer::new()),
        );
        let mut session = Session::with_host(host, 1.0, archives, DataDir::new(data.to_path_buf()));
        assert!(session.take_problems().is_empty());
        session.set_readings(2.0, readings());
        assert!(session.launch(2.0, 0x5eed));
        let mut mac = Mac { session, engine, t: 3.0, cloud };
        let first = mac.tick_once();
        if mac.reply_http(&first.requests) {
            mac.tick();
        }
        (mac, first)
    }

    fn reply_http(&mut self, requests: &[desen_shell::host::ShellRequest]) -> bool {
        let replies = self.cloud.as_mut().map_or_else(Vec::new, |cloud| {
            requests
                .iter()
                .flat_map(|request| match request {
                    desen_shell::host::ShellRequest::Http(request) => cloud.respond(request),
                    _ => Vec::new(),
                })
                .collect::<Vec<_>>()
        });
        let delivered = !replies.is_empty();
        for response in replies {
            self.t += 1.0;
            self.session.response(self.t, response);
        }
        delivered
    }

    fn tick(&mut self) -> Ticked {
        let mut requests = Vec::new();
        for _ in 0..16 {
            let mut ticked = self.tick_once();
            let delivered = self.reply_http(&ticked.requests);
            requests.extend(ticked.requests.iter().cloned());
            if !delivered {
                ticked.requests = requests;
                return ticked;
            }
        }
        panic!("the fixture API did not settle");
    }

    fn tick_once(&mut self) -> Ticked {
        self.t += 16.0;
        let ticked = self.session.tick(self.t);
        let errors: Vec<_> = ticked.diagnostics.iter().filter(|d| d.severity == Severity::Error).collect();
        assert!(errors.is_empty(), "runtime errors: {errors:#?}");
        assert!(self.session.take_problems().is_empty());
        ticked
    }

    fn input(&mut self, kind: InputKind) -> u64 {
        self.t += 1.0;
        self.session.input(self.t, kind).expect("launched")
    }

    fn pointer(&mut self, phase: PointerPhase, x: f32, y: f32) -> u64 {
        let button = matches!(phase, PointerPhase::Down | PointerPhase::Up).then_some(PointerButton::Primary);
        let buttons = if phase == PointerPhase::Down { vec![PointerButton::Primary] } else { Vec::new() };
        self.input(InputKind::Pointer(PointerInput {
            kind: phase,
            pointer: 1,
            pointer_type: PointerType::Mouse,
            button,
            buttons,
            position: Point { x, y },
            pressure: 0.0,
            modifiers: Modifiers::default(),
        }))
    }

    fn click(&mut self, x: f32, y: f32) {
        self.pointer(PointerPhase::Move, x, y);
        self.pointer(PointerPhase::Down, x, y);
        self.pointer(PointerPhase::Up, x, y);
        self.tick();
    }

    fn find(&self, identity: &str) -> Option<u64> {
        self.engine.borrow().find(identity)
    }

    fn shared_editor(&self) -> bool {
        self.find(EDITOR_ROOT).is_some()
    }

    fn editor_path(&self, path: &str) -> String {
        if self.shared_editor() { format!("{EDITOR_ROOT}/.{path}") } else { format!("{ROOT}/{path}") }
    }

    fn find_suffix(&self, suffix: &str) -> Option<u64> {
        let engine = self.engine.borrow();
        let mut things = engine
            .pipeline()
            .things()
            .filter(|thing| engine.identity(*thing).is_some_and(|identity| identity.ends_with(suffix)));
        let found = things.next()?;
        assert!(things.next().is_none(), "one visible control ends with {suffix}");
        Some(found)
    }

    fn center(&self, thing: u64) -> (f32, f32) {
        let b = self.engine.borrow().bounds(thing).expect("laid out");
        ((b.x + b.width / 2.0) as f32, (b.y + b.height / 2.0) as f32)
    }

    fn reveal(&mut self, thing: u64, scroller: u64) {
        let bounds = self.engine.borrow().bounds(scroller).expect("laid out");
        let (_, y) = self.center(thing);
        if f64::from(y) >= bounds.y && f64::from(y) < bounds.y + bounds.height {
            return;
        }
        let (x, middle) = self.center(scroller);
        self.input(InputKind::Wheel(WheelInput {
            position: Point { x, y: middle },
            delta: Point { x: 0.0, y: y - middle },
            unit: WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: WheelSource::Trackpad,
            phase: Some(desen_frame::GesturePhase::Begin),
            momentum: false,
        }));
        self.tick();
        let (_, y) = self.center(thing);
        assert!(f64::from(y) >= bounds.y && f64::from(y) < bounds.y + bounds.height, "row is visible");
    }

    /// Pixels in a box darker than `threshold` on every channel. Opaque
    /// pixels read the same premultiplied or not.
    fn ink(&self, x0: u32, y0: u32, x1: u32, y1: u32, threshold: u8) -> usize {
        let pixels = self.session.pixels();
        let mut count = 0;
        for y in y0..y1 {
            for x in x0..x1 {
                let i = ((y * W + x) * 4) as usize;
                if pixels[i] < threshold && pixels[i + 1] < threshold && pixels[i + 2] < threshold {
                    count += 1;
                }
            }
        }
        count
    }
}

#[test]
fn the_playground_loads_from_its_folder_launches_and_draws() {
    let data = TempDir::new("first-frame");
    let archive = archive();
    let (mac, first) =
        Mac::open(&data.0, Archives { given: Some(archive.clone()), bundled: None, build: None, app: None });
    assert_eq!(mac.session.source(), Some(Source::Given));
    let frame = first.frame.expect("the first frame");
    assert_eq!((frame.width, frame.height), (W, H));
    assert_eq!(frame.damage, [PixelRect { x: 0, y: 0, width: W, height: H }]);
    assert_eq!(first.density, 1.0);
    assert_eq!(mac.session.frame_size(), Size { width: W, height: H });
    assert!(mac.session.pixels().chunks_exact(4).all(|p| p[3] == 255), "the window is opaque");
    assert!(mac.ink(16, 20, 300, 90, 0xB0) > 20, "the project list's authored title is drawn");
    let environment = mac.session.environment().unwrap();
    assert_eq!((environment.os, environment.shell), (desen_frame::Os::Macos, desen_frame::ShellKind::Native));
    let folder = DataDir::new(data.0.clone());
    assert_eq!(std::fs::read(folder.last_good_archive().unwrap()).unwrap(), archive, "last-good is written");
    assert!(data.0.join("storage").is_dir());
}

/// The viewer's selection through the session: a Layers row selects the
/// design's Pages title, which the canvas frames and Properties shows.
/// Nothing is stored; a relaunch runs the last archive that loaded.
#[test]
fn the_viewer_selects_stores_nothing_and_relaunches_from_the_data_folder() {
    let data = TempDir::new("relaunch");
    let (mut mac, _) =
        Mac::open(&data.0, Archives { given: Some(archive()), bundled: None, build: None, app: None });
    mac.open_project(&archive());
    let title = if mac.shared_editor() {
        "templates%2Feditor-workspace.dsn%23editor-workspace%2Fsidebar%2Fpages-panel%2Fheader%2Ftitle"
    } else {
        "pages%2Fplayground.dsn%23playground%2Fsidebar%2Fpages-panel%2Fheader%2Ftitle"
    };
    let row = mac
        .find(&mac.editor_path(&format!("sidebar/layers-panel/layer[\"{title}\"]")))
        .expect("the title's Layers row");
    let layers = mac.find(&mac.editor_path("sidebar/layers-panel")).unwrap();
    mac.reveal(row, layers);
    let (x, y) = mac.center(row);
    mac.click(x, y);
    mac.tick();
    assert!(mac.find(&mac.editor_path("properties-panel")).is_some(), "the Properties panel opened");
    let field = mac
        .find(
            &mac.editor_path("properties-panel/.group[\"content\"]/.row[\"content.text.value\"]/.field/text"),
        )
        .unwrap();
    let b = mac.engine.borrow().bounds(field).unwrap();
    assert!(b.x > 960.0, "the panel is on the right: {b:?}");
    let mark = mac.find(&mac.editor_path("stage/workspace/selection")).unwrap();
    let m = mac.engine.borrow().bounds(mark).unwrap();
    assert!(m.x >= 240.0 && m.width > 20.0 && m.height > 10.0, "the canvas frames the title: {m:?}");
    let stored: Vec<_> =
        std::fs::read_dir(data.0.join("storage")).unwrap().map(|e| e.unwrap().path()).collect();
    assert!(stored.is_empty(), "the viewer stores nothing: {stored:?}");
    drop(mac);

    // No archive given: the last one that loaded runs, nothing selected.
    let (again, first) = Mac::open(&data.0, Archives::default());
    assert_eq!(again.session.source(), Some(Source::LastGood));
    assert!(first.frame.is_some());
    assert!(again.find(&again.editor_path("properties-panel")).is_none(), "nothing is selected");
    assert!(again.find_suffix("/refresh").is_some(), "the authenticated project list");
    assert!(
        again.find(&again.editor_path("sidebar/pages-panel/page[\"playground\"]")).is_none(),
        "the project starts empty"
    );
}

#[test]
fn inputs_come_back_with_their_ids() {
    let data = TempDir::new("ids");
    let (mut mac, _) =
        Mac::open(&data.0, Archives { given: Some(archive()), bundled: None, build: None, app: None });
    mac.open_project(&archive());
    let moved = mac.pointer(PointerPhase::Move, 600.0, 400.0);
    let wheeled = mac.input(InputKind::Wheel(WheelInput {
        position: Point { x: 600.0, y: 400.0 },
        delta: Point { x: 0.0, y: 40.0 },
        unit: WheelUnit::Px,
        modifiers: Modifiers::default(),
        source: WheelSource::Trackpad,
        phase: Some(desen_frame::GesturePhase::Begin),
        momentum: false,
    }));
    let ticked = mac.tick();
    let ids: Vec<u64> = ticked.inputs.iter().map(|r| r.id).collect();
    assert_eq!(ids, [moved, wheeled]);
    assert!(ticked.inputs[1].consumed, "the canvas takes the wheel");
}
