//! The MVP playground behind the macOS shell's session, without AppKit:
//! it loads from its folder, launches with a macOS environment, draws its
//! first frame, keeps what it stores in the data folder, and a second
//! session on that folder starts from the last archive that loaded and the
//! stored document.

// Test helpers outside `#[test]` functions may unwrap.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use desen_core::engine::{Engine, Reply};
use desen_frame::{
    ColorScheme, Contrast, Direction, InputKind, Insets, KeyInput, KeyPhase, Message, Modifiers, Point,
    PointerButton, PointerInput, PointerPhase, PointerType, Severity, Size, TextEvent, Viewport, WheelInput,
    WheelSource, WheelUnit,
};
use desen_render_cpu::Renderer;
use desen_shell::host::{Core, Host};
use desen_shell::pixels::PixelRect;
use desen_shell_macos::runtime::environment::Readings;
use desen_shell_macos::runtime::load::{Archives, Source};
use desen_shell_macos::runtime::session::{Session, Ticked};
use desen_shell_macos::runtime::storage::DataDir;

const W: u32 = 1280;
const H: u32 = 800;
const ROOT: &str = "screens/playground.dsn#playground";

fn package() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../playground.desen")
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
struct Shared(Rc<RefCell<Engine>>);

impl Core for Shared {
    fn send(&mut self, message: Message) -> Reply {
        self.0.borrow_mut().send(message)
    }
}

fn readings() -> Readings {
    Readings {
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
}

impl Mac {
    /// Loads, launches and draws the first frame.
    fn open(data: &Path, archives: Archives) -> (Mac, Ticked) {
        let engine = Rc::new(RefCell::new(Engine::new()));
        let host =
            Host::new(Box::new(Shared(engine.clone())), Box::new(Renderer::new()), Box::new(Renderer::new()));
        let mut session = Session::with_host(host, 1.0, archives, DataDir::new(data.to_path_buf()));
        assert!(session.take_problems().is_empty());
        session.set_readings(2.0, readings());
        assert!(session.launch(2.0, 0x5eed));
        let mut mac = Mac { session, engine, t: 3.0 };
        let first = mac.tick();
        (mac, first)
    }

    fn tick(&mut self) -> Ticked {
        self.t += 16.0;
        let ticked = self.session.tick(self.t);
        let errors: Vec<_> = ticked.diagnostics.iter().filter(|d| d.severity == Severity::Error).collect();
        assert!(errors.is_empty(), "runtime errors: {errors:#?}");
        assert!(self.session.take_problems().is_empty());
        ticked
    }

    fn input(&mut self, kind: InputKind) {
        self.t += 1.0;
        self.session.input(self.t, kind).expect("launched");
    }

    fn pointer(&mut self, phase: PointerPhase, x: f32, y: f32) {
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
        }));
    }

    fn click(&mut self, x: f32, y: f32) {
        self.pointer(PointerPhase::Move, x, y);
        self.pointer(PointerPhase::Down, x, y);
        self.pointer(PointerPhase::Up, x, y);
        self.tick();
    }

    fn wheel(&mut self, x: f32, y: f32, dy: f32) {
        self.input(InputKind::Wheel(WheelInput {
            position: Point { x, y },
            delta: Point { x: 0.0, y: dy },
            unit: WheelUnit::Px,
            modifiers: Modifiers::default(),
            source: WheelSource::Mouse,
            phase: None,
            momentum: false,
        }));
        self.tick();
    }

    fn key(&mut self, name: &str) {
        for kind in [KeyPhase::Down, KeyPhase::Up] {
            self.input(InputKind::Key(KeyInput {
                kind,
                key: name.into(),
                physical: name.into(),
                text: None,
                repeat: false,
                modifiers: Modifiers::default(),
                clipboard: None,
            }));
        }
    }

    fn find(&self, identity: &str) -> Option<u64> {
        self.engine.borrow().find(identity)
    }

    fn center(&self, thing: u64) -> (f32, f32) {
        let b = self.engine.borrow().bounds(thing).expect("laid out");
        ((b.x + b.width / 2.0) as f32, (b.y + b.height / 2.0) as f32)
    }

    /// The field of the Properties row whose path is `path`, scrolled into
    /// the window.
    fn row_field(&mut self, path: &str) -> u64 {
        let suffix = format!("{path}\"]/.field");
        let field_of = |mac: &Mac| {
            let engine = mac.engine.borrow();
            let things: Vec<u64> = engine.pipeline().things().collect();
            things.into_iter().find(|&t| {
                engine
                    .identity(t)
                    .is_some_and(|i| i.contains("/properties-panel/row[") && i.ends_with(&suffix))
            })
        };
        let mut field = field_of(self).unwrap_or_else(|| panic!("the {path} row"));
        for _ in 0..40 {
            let b = self.engine.borrow().bounds(field).unwrap();
            if b.y > 100.0 && b.y + b.height < 700.0 {
                break;
            }
            let step = (b.y - 300.0).clamp(-600.0, 600.0) as f32;
            self.wheel(1100.0, 400.0, step);
            field = field_of(self).expect("the row stays mounted");
        }
        field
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
    let (mac, first) = Mac::open(&data.0, Archives { given: Some(archive.clone()), bundled: None });
    assert_eq!(mac.session.source(), Some(Source::Given));
    let frame = first.frame.expect("the first frame");
    assert_eq!((frame.width, frame.height), (W, H));
    assert_eq!(frame.damage, [PixelRect { x: 0, y: 0, width: W, height: H }]);
    assert_eq!(first.density, 1.0);
    assert_eq!(mac.session.frame_size(), Size { width: W, height: H });
    assert!(mac.session.pixels().chunks_exact(4).all(|p| p[3] == 255), "the window is opaque");
    let environment = mac.session.environment().unwrap();
    assert_eq!((environment.os, environment.shell), (desen_frame::Os::Macos, desen_frame::ShellKind::Native));
    assert_eq!(std::fs::read(data.0.join("last-good.dsnpkg")).unwrap(), archive, "last-good is written");
    assert!(data.0.join("storage").is_dir());
}

#[test]
fn the_document_survives_a_relaunch_from_the_data_folder() {
    // The web shell's add-a-thing scenario (desen-shell-web
    // tests/playground.rs), replayed through the session.
    let data = TempDir::new("relaunch");
    let (mut mac, _) = Mac::open(&data.0, Archives { given: Some(archive()), bundled: None });
    let add = mac.find(&format!("{ROOT}/stage/toolbar/tool[add]")).expect("the Add tool");
    let (x, y) = mac.center(add);
    mac.click(x, y);
    mac.click(500.4, 300.6);
    mac.tick();
    assert!(mac.find(&format!("{ROOT}/properties-panel")).is_some(), "the Properties panel opened");
    let field = mac.row_field("content.text.value");
    let (fx, fy) = mac.center(field);
    mac.click(fx, fy);
    assert_eq!(mac.engine.borrow().focused(), Some(field), "the field has focus");
    mac.input(InputKind::Text(TextEvent::Insert { text: "\"Hello\"".into() }));
    mac.tick();
    mac.key("Enter");
    mac.tick();
    mac.tick();
    assert!(mac.ink(490, 290, 560, 330, 0x60) > 30, "Hello on the canvas");
    let stored: Vec<_> =
        std::fs::read_dir(data.0.join("storage")).unwrap().map(|e| e.unwrap().path()).collect();
    assert!(!stored.is_empty(), "the document is stored on disk");
    drop(mac);

    // No archive given: the last one that loaded runs, with the stored
    // document.
    let (again, first) = Mac::open(&data.0, Archives::default());
    assert_eq!(again.session.source(), Some(Source::LastGood));
    assert!(first.frame.is_some());
    assert!(again.ink(490, 290, 560, 330, 0x60) > 30, "Hello after a relaunch");
    assert!(again.find(&format!("{ROOT}/properties-panel")).is_none(), "nothing is selected");
}

#[test]
fn inputs_come_back_with_their_ids() {
    let data = TempDir::new("ids");
    let (mut mac, _) = Mac::open(&data.0, Archives { given: Some(archive()), bundled: None });
    mac.pointer(PointerPhase::Move, 600.0, 400.0);
    mac.input(InputKind::Wheel(WheelInput {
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
    assert_eq!(ids, [1, 2]);
    assert!(ticked.inputs[1].consumed, "the canvas takes the wheel");
}
