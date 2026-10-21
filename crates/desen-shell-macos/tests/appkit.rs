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
        ColorScheme, Contrast, DataErrorKind, DataPart, DataReply, Direction, Frame, HttpMethod, HttpRequest,
        InputKind, Insets, LoadResult, Message, MessageBody, Request, Response, ResponsePart, TickOutput,
        Viewport,
    };
    use desen_shell::host::{Core, Host};
    use desen_shell::raster::Raster;
    use desen_shell_macos::platform::objc::{MainThread, Message as _, NSRect, autoreleasepool};
    use desen_shell_macos::platform::view::{DesenView, ViewState};
    use desen_shell_macos::runtime::clock::Clock;
    use desen_shell_macos::runtime::environment::Readings;
    use desen_shell_macos::runtime::load::Archives;
    use desen_shell_macos::runtime::session::Session;
    use desen_shell_macos::runtime::storage::DataDir;
    use desen_shell_macos::runtime::{DEVICE, TEXT_SCALE};

    /// Loads anything, records the inputs it gets, counts its own drops.
    struct Counted {
        inputs: Rc<RefCell<Vec<u64>>>,
        drops: Rc<Cell<u32>>,
        requests: Rc<RefCell<Vec<Request>>>,
        data: Rc<RefCell<Vec<DataReply>>>,
        responses: Rc<RefCell<Vec<Response>>>,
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
                MessageBody::Tick => Reply::Tick(Box::new(TickOutput {
                    requests: std::mem::take(&mut *self.requests.borrow_mut()),
                    ..TickOutput::default()
                })),
                MessageBody::Data(reply) => {
                    self.data.borrow_mut().push(reply);
                    Reply::None
                }
                MessageBody::Response(reply) => {
                    self.responses.borrow_mut().push(reply);
                    Reply::None
                }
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
        device: DEVICE,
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
        text_scale: TEXT_SCALE,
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
    let requests = Rc::new(RefCell::new(Vec::new()));
    let data_replies = Rc::new(RefCell::new(Vec::new()));
    let responses = Rc::new(RefCell::new(Vec::new()));
    autoreleasepool(|| {
        let core = Counted {
            inputs: inputs.clone(),
            drops: drops.clone(),
            requests: requests.clone(),
            data: data_replies.clone(),
            responses: responses.clone(),
        };
        let host = Host::new(Box::new(core), Box::new(NoRaster), Box::new(NoRaster));
        let archives = Archives { given: Some(b"archive".to_vec()), bundled: None, build: None, app: None };
        let session = Session::with_host(host, 1.0, archives, DataDir::new(data.clone()));
        let frame = NSRect::new(0.0, 0.0, 320.0, 200.0);
        let view = DesenView::new(mt, frame, ViewState::new(session, Clock::new(), None)).unwrap();
        assert!(!view.layer().is_null(), "the view hosts a layer");
        cursor_tracking(&view);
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
                view.send_input(InputKind::SelectAll { token: None });
            })
        });
        assert_eq!(*inputs.borrow(), [1], "nothing reached the core while it was borrowed");
        view.send_input(InputKind::Back);
        assert_eq!(*inputs.borrow(), [1, 2, 3, 4], "the queue went first, in order");
        assert_eq!(drops.get(), 0);

        // A file-save request crosses the public shell/core message boundary.
        // Unsafe download schemes are denied before opening any modal panel.
        requests.borrow_mut().push(Request::FileSave {
            id: 51,
            name: "archive.zip".into(),
            content: None,
            url: Some("http://127.0.0.1:8000/archive.zip".into()),
        });
        view.send_input(InputKind::Back);
        // SAFETY: this is the registered display callback of the live view.
        unsafe {
            desen_shell_macos::platform::objc::send::<_, ()>(
                view.as_object(),
                desen_shell_macos::platform::objc::Sel::register(c"desenFrame:"),
                (std::ptr::null_mut::<desen_shell_macos::platform::ffi::Object>(),),
            );
        }
        assert!(
            matches!(
                data_replies.borrow().as_slice(),
                [DataReply { request: 51, part: DataPart::Error { kind: DataErrorKind::Denied, .. } }]
            ),
            "file-save denial must reach the core, rather than dropping its handle"
        );
        // A transport result wakes an otherwise idle core from the poll timer.
        // The invalid URL is rejected locally, without making a network request.
        requests.borrow_mut().push(Request::Http(HttpRequest {
            id: 52,
            method: HttpMethod::Get,
            url: "http://example.com/unsafe".into(),
            headers: Vec::new(),
            body: None,
            credentials: Vec::new(),
            cookies: false,
            stream: None,
            timeout: 1000,
        }));
        view.send_input(InputKind::Back);
        // SAFETY: these are the registered display/poll callbacks of the view.
        unsafe {
            use desen_shell_macos::platform::objc::{Sel, send};
            let nil = std::ptr::null_mut::<desen_shell_macos::platform::ffi::Object>();
            send::<_, ()>(view.as_object(), Sel::register(c"desenFrame:"), (nil,));
            assert!(responses.borrow().is_empty());
            send::<_, ()>(view.as_object(), Sel::register(c"desenTimer:"), (nil,));
        }
        assert!(
            matches!(
                responses.borrow().as_slice(),
                [Response { request: 52, part: ResponsePart::Error { .. } }]
            ),
            "idle polling must deliver the queued HTTP result without another user input"
        );
        drop(view);
    });
    assert_eq!(drops.get(), 1, "dealloc freed the view's state and its engine");
    let _ = std::fs::remove_dir_all(&data);

    autoreleasepool(|| clipboard(mt));
    autoreleasepool(|| edit_menu(mt));
    // Cursors need the application's connection to the window server.
    let _app = desen_shell_macos::platform::app::application(mt).unwrap();
    autoreleasepool(cursors);
    autoreleasepool(surfaces);
    println!("appkit: ok");
}

/// A pasteboard of the test's own (never the user's clipboard): plain text
/// goes in and comes back; a file on it crosses with a reference, its
/// bytes and its type (09 §5.6).
#[cfg(target_os = "macos")]
fn clipboard(mt: desen_shell_macos::platform::objc::MainThread) {
    use desen_shell_macos::files::Files;
    use desen_shell_macos::platform::pasteboard::{Pasteboard, mime_type};

    let pasteboard = Pasteboard::private(mt).unwrap();
    assert_eq!(pasteboard.text(), None);
    assert!(pasteboard.write_text("héllo 😀\u{FEFF}"));
    assert_eq!(pasteboard.text().as_deref(), Some("héllo 😀\u{FEFF}"));
    assert!(pasteboard.file_paths().is_empty());

    let folder = std::env::temp_dir().join(format!("desen-macos-appkit-files-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    let png = folder.join("pasted.png");
    std::fs::write(&png, b"\x89PNG").unwrap();
    assert!(pasteboard.write_files(&[png.as_path()]));
    let files = std::cell::RefCell::new(Files::new());
    let content = pasteboard.content(&files);
    let files = files.into_inner();
    assert_eq!(content.files.len(), 1, "{content:?}");
    let file = &content.files[0];
    assert_eq!((file.name.as_str(), file.mime_type.as_str(), file.size), ("pasted.png", "image/png", 4));
    assert_eq!(file.bytes.as_deref(), Some(&b"\x89PNG"[..]));
    assert_eq!(files.path(file.reference).and_then(|p| p.file_name()), png.file_name());
    assert_eq!(mime_type(std::path::Path::new("notes.txt")).as_deref(), Some("text/plain"));
    assert_eq!(mime_type(std::path::Path::new("no-extension")), None);
    let _ = std::fs::remove_dir_all(&folder);
}

/// An IOSurface takes a frame's damage as BGRA and gives back exactly the
/// frame; the presenter writes only what changed, never into the buffer
/// on screen.
#[cfg(target_os = "macos")]
fn surfaces() {
    use desen_frame::Size;
    use desen_shell::pixels::PixelRect;
    use desen_shell_macos::platform::surface::{Presenter, Surface};
    use desen_shell_macos::present::Copy;

    let (w, h) = (5usize, 3usize);
    let frame: Vec<u8> = (0..w * h * 4).map(|i| (i * 7 % 251) as u8).collect();
    let surface = Surface::new(w, h).unwrap();
    assert!(surface.copy(&frame, &Copy::Full));
    assert_eq!(surface.read().unwrap(), frame);
    let mut changed = frame.clone();
    changed[(w + 2) * 4..(w + 3) * 4].copy_from_slice(&[1, 2, 3, 255]);
    assert!(surface.copy(&changed, &Copy::Rects(vec![PixelRect { x: 2, y: 1, width: 1, height: 1 }])));
    assert_eq!(surface.read().unwrap(), changed);

    let mut presenter = Presenter::new();
    let size = Size { width: w as u32, height: h as u32 };
    let full = PixelRect { x: 0, y: 0, width: size.width, height: size.height };
    let first = presenter.prepare(&frame, size, &[full]).unwrap();
    presenter.take_shown(first).unwrap();
    let second = presenter.prepare(&changed, size, &[PixelRect { x: 2, y: 1, width: 1, height: 1 }]).unwrap();
    assert_ne!(first, second, "never the buffer on screen");
    assert_eq!(presenter.buffers(), 2);
}

/// Every cursor `launch` lists is one AppKit has; an image the core drew
/// becomes a cursor of its size in points (09 §5.8).
#[cfg(target_os = "macos")]
fn cursors() {
    use desen_frame::Point;
    use desen_shell::host::{Bitmap, CursorBitmap};
    use desen_shell_macos::cursors::{Native, launch_cursors, native};
    use desen_shell_macos::platform::cursor::{has_macos15_cursors, image_cursor, native_cursor};
    use desen_shell_macos::platform::objc::{NSSize, Sel, send};

    let macos15 = has_macos15_cursors();
    for kind in launch_cursors(macos15) {
        let native = native(kind, macos15).unwrap();
        native_cursor(native).unwrap_or_else(|e| panic!("{kind:?} as {native:?}: {e}"));
    }
    // The shared cursors are AppKit's own objects.
    assert_eq!(
        native_cursor(Native::IBeam).unwrap().as_ptr(),
        native_cursor(Native::IBeam).unwrap().as_ptr()
    );
    let image = CursorBitmap {
        bitmap: Bitmap { width: 8, height: 4, pixels: vec![0x80; 8 * 4 * 4] },
        hotspot: Point { x: 2.0, y: 2.0 },
    };
    let cursor = image_cursor(&image, 2.0).unwrap();
    // SAFETY: `-image` returns the cursor's +0 NSImage; `-size` NSSize;
    // `-hotSpot` NSPoint.
    let (size, hotspot): (NSSize, desen_shell_macos::platform::objc::NSPoint) = unsafe {
        let ns_image: *mut desen_shell_macos::platform::ffi::Object =
            send(cursor.as_ptr(), Sel::register(c"image"), ());
        (send(ns_image, Sel::register(c"size"), ()), send(cursor.as_ptr(), Sel::register(c"hotSpot"), ()))
    };
    assert_eq!((size.width, size.height, hotspot.x, hotspot.y), (4.0, 2.0, 1.0, 1.0));
    let hidden = native_cursor(Native::Hidden).unwrap();
    assert_ne!(hidden.as_ptr(), native_cursor(Native::Arrow).unwrap().as_ptr());
}

/// The menu bar: its menus' items send the standard actions, and the
/// chords of every item but the Edit ones are chords the system keeps
/// (09 §4.4 item 5); the edit menu of a text input has the core's
/// commands, sent to the view (09 §5.10 item 4).
#[cfg(target_os = "macos")]
fn edit_menu(mt: desen_shell_macos::platform::objc::MainThread) {
    use desen_frame::EditCommand;
    use desen_shell_macos::keys::{KeyFields, is_reserved};
    use desen_shell_macos::platform::appkit::{NSMenu, NSMenuItem};
    use desen_shell_macos::platform::menu::{edit_menu_for, main_menu};
    use desen_shell_macos::platform::objc::Message;

    let app = desen_shell_macos::platform::app::application(mt).unwrap();
    let bar = main_menu(mt, &app, "Desen").unwrap();
    // SAFETY: the bar's items and their submenus live as long as the bar.
    let item = |ptr| unsafe { NSMenuItem::from_ptr(ptr) }.unwrap();
    // SAFETY: as above; a submenu is an NSMenu.
    let menu_of = |i: &NSMenuItem| unsafe { i.submenu().cast::<NSMenu>().as_ref() }.expect("a submenu");
    type Row = (String, String, String, u64);
    let rows = |menu: &NSMenu| -> Vec<Row> {
        menu.items()
            .into_iter()
            .map(item)
            .map(|i| (i.title(), i.action().name(), i.key_equivalent(), i.modifiers()))
            .collect()
    };
    let menus: Vec<(String, Vec<Row>)> =
        bar.items().into_iter().map(item).map(|i| (i.title(), rows(menu_of(i)))).collect();
    let titles: Vec<&str> =
        menus.iter().map(|(_, items)| items.first().map_or("", |r| r.0.as_str())).collect();
    assert_eq!(titles, ["About Desen", "Close", "Cut", "Minimize"]);
    let cmd = 1u64 << 20;
    let (_, edit) = &menus[2];
    let edit: Vec<(&str, &str, &str)> =
        edit.iter().map(|r| (r.0.as_str(), r.1.as_str(), r.2.as_str())).collect();
    assert_eq!(
        edit,
        [
            ("Cut", "cut:", "x"),
            ("Copy", "copy:", "c"),
            ("Paste", "paste:", "v"),
            ("Select All", "selectAll:", "a")
        ]
    );
    // Every other chord is one the system keeps: the core never sees it.
    for (menu, items) in [&menus[0], &menus[1], &menus[3]] {
        for (title, action, key, modifiers) in items.iter().filter(|r| !r.2.is_empty()) {
            let fields = KeyFields {
                key_code: 0,
                characters: key.clone(),
                unmodified: key.clone(),
                ignoring: key.clone(),
                modifier_flags: *modifiers,
                repeat: false,
            };
            assert!(is_reserved(&fields), "{menu} › {title} ({action}) {key} {modifiers:#x}");
            assert!(modifiers & cmd != 0);
        }
    }
    // The edit menu of a text input.
    let target = bar.as_object();
    let context = edit_menu_for(mt, &[EditCommand::Copy, EditCommand::SelectAll], target).unwrap();
    let context: Vec<(String, String, String)> = context
        .items()
        .into_iter()
        .map(item)
        .map(|i| (i.title(), i.action().name(), i.key_equivalent()))
        .collect();
    assert_eq!(
        context,
        [
            ("Copy".to_string(), "copy:".to_string(), String::new()),
            ("Select All".to_string(), "desenMenuSelectAll:".to_string(), String::new())
        ]
    );
}

#[cfg(not(target_os = "macos"))]
fn main() {}

/// AppKit suppresses cursor updates in an ActiveAlways tracking area.
/// Hover and cursor tracking therefore have separate activation policies.
#[cfg(target_os = "macos")]
fn cursor_tracking(view: &desen_shell_macos::platform::view::DesenView) {
    use desen_shell_macos::platform::ffi::Object;
    use desen_shell_macos::platform::objc::{Message, Sel, send};
    // SAFETY: NSView returns its live NSArray of NSTrackingArea objects;
    // each area's options is an NSTrackingAreaOptions bit mask.
    let options: Vec<usize> = unsafe {
        send::<_, ()>(view.as_object(), Sel::register(c"updateTrackingAreas"), ());
        let areas: *mut Object = send(view.as_object(), Sel::register(c"trackingAreas"), ());
        let count: usize = send(areas, Sel::register(c"count"), ());
        (0..count)
            .map(|i| {
                let area: *mut Object = send(areas, Sel::register(c"objectAtIndex:"), (i,));
                send(area, Sel::register(c"options"), ())
            })
            .collect()
    };
    assert!(options.iter().any(|o| o & 0x03 == 0x03 && o & 0x80 != 0), "hover works in inactive windows");
    assert!(
        options.iter().any(|o| o & 0x04 != 0 && o & 0x20 != 0),
        "cursor updates remain active in the key window: {options:?}"
    );
    assert!(options.iter().all(|o| o & 0x04 == 0 || o & 0x80 == 0), "AppKit must not suppress cursorUpdate");
}
