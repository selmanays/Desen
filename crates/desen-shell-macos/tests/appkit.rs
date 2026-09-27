//! `harness = false`: `main` runs on the process's main thread, which
//! AppKit views need. No window is made.
//!
//! - A `DesenView` owns a session and forwards inputs to its core.
//! - An input sent while the session is borrowed (as a callback nested in
//!   a call into AppKit would) is queued, not a panic, and reaches the core
//!   in order once the session is free.
//! - Releasing the view frees its state: the core is dropped.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]

#[cfg(target_os = "macos")]
fn main() {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    use desen_core::engine::Reply;
    use desen_frame::{
        ColorScheme, Contrast, Direction, Frame, InputKind, Insets, LoadResult, Message, MessageBody,
        Viewport,
    };
    use desen_shell::host::{Core, Host};
    use desen_shell::raster::Raster;
    use desen_shell_macos::platform::objc::{MainThread, NSRect, autoreleasepool};
    use desen_shell_macos::platform::view::{DesenView, ViewState};
    use desen_shell_macos::runtime::clock::Clock;
    use desen_shell_macos::runtime::environment::Readings;
    use desen_shell_macos::runtime::load::Archives;
    use desen_shell_macos::runtime::session::Session;
    use desen_shell_macos::runtime::storage::DataDir;

    /// Loads anything, records the inputs it gets, counts its own drops.
    struct Counted {
        inputs: Rc<RefCell<Vec<u64>>>,
        drops: Rc<Cell<u32>>,
    }

    impl Core for Counted {
        fn send(&mut self, message: Message) -> Reply {
            match message.body {
                MessageBody::Load(_) => {
                    Reply::Load(LoadResult { hash: [0; 32], ok: true, reason: None, diagnostics: Vec::new() })
                }
                MessageBody::Input(input) => {
                    self.inputs.borrow_mut().push(input.id);
                    Reply::None
                }
                MessageBody::Tick => Reply::Tick(Box::default()),
                _ => Reply::None,
            }
        }
    }

    impl Drop for Counted {
        fn drop(&mut self) {
            self.drops.set(self.drops.get() + 1);
        }
    }

    struct NoRaster;

    impl Raster for NoRaster {
        fn render(&mut self, _: &Frame, _: &mut [u8]) {}
    }

    let readings = Readings {
        viewport: Viewport {
            width: 320.0,
            height: 200.0,
            safe_area: Insets { top: 0.0, right: 0.0, bottom: 0.0, left: 0.0 },
        },
        density: 2.0,
        color_scheme: ColorScheme::Light,
        locale: "en-US".into(),
        direction: Direction::Ltr,
        time_zone: "UTC".into(),
        reduced_motion: false,
        reduced_transparency: false,
        contrast: Contrast::Standard,
        window_focused: false,
        fullscreen: false,
        suspended: false,
    };

    let mt = MainThread::get().unwrap();
    let data = std::env::temp_dir().join(format!("desen-macos-appkit-{}", std::process::id()));
    let inputs = Rc::new(RefCell::new(Vec::new()));
    let drops = Rc::new(Cell::new(0));
    autoreleasepool(|| {
        let core = Counted { inputs: inputs.clone(), drops: drops.clone() };
        let host = Host::new(Box::new(core), Box::new(NoRaster), Box::new(NoRaster));
        let archives = Archives { given: Some(b"archive".to_vec()), bundled: None };
        let session = Session::with_host(host, 1.0, archives, DataDir::new(data.clone()));
        let frame = NSRect::new(0.0, 0.0, 320.0, 200.0);
        let view = DesenView::new(mt, frame, ViewState::new(session, Clock::new(), None)).unwrap();
        assert!(!view.layer().is_null(), "the view hosts a layer");
        let launched = view
            .with_state(|s| {
                s.with_session(|session| {
                    session.set_readings(2.0, readings.clone());
                    session.launch(2.0, 7)
                })
            })
            .flatten();
        assert_eq!(launched, Some(true));

        view.send_input(InputKind::Back);
        assert_eq!(*inputs.borrow(), [1]);

        // A send nested inside a borrow of the session is queued.
        view.with_state(|s| {
            s.with_session(|_| {
                view.send_input(InputKind::Back);
                view.send_input(InputKind::SelectAll);
            })
        });
        assert_eq!(*inputs.borrow(), [1], "nothing reached the core while it was borrowed");
        view.send_input(InputKind::Back);
        assert_eq!(*inputs.borrow(), [1, 2, 3, 4], "the queue went first, in order");
        assert_eq!(drops.get(), 0);
        drop(view);
    });
    assert_eq!(drops.get(), 1, "dealloc freed the view's state and its engine");
    let _ = std::fs::remove_dir_all(&data);
    println!("appkit: ok");
}

#[cfg(not(target_os = "macos"))]
fn main() {}
