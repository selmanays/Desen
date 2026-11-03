//! Main-thread, no-window public selector proof over the actual Engine/Host.
//! The neutral Objective-C probe is identical on BASE and candidate. The first
//! BASE boundary is absent real semantics children, never missing DAX symbols.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]
#[cfg(target_os = "macos")]
fn main() {
    use desen_core::{
        base::archive::{Archive, Entry},
        engine::{Engine, Reply},
        value::Value,
    };
    use desen_frame::*;
    use desen_shell::{
        host::{Core, Host},
        raster::Raster,
    };
    use desen_shell_macos::{
        platform::{
            ffi::{self, BOOL},
            foundation::NSString,
            objc::{MainThread, Message as _, NSRect, autoreleasepool, sel, send},
            view::{DesenView, Trace, ViewState},
        },
        runtime::{
            DEVICE, TEXT_SCALE, clock::Clock, environment::Readings, load::Archives, session::Session,
            storage::DataDir,
        },
    };
    use std::cell::RefCell;
    use std::rc::Rc;
    unsafe extern "C" {
        fn DAXProbeFind(view: *mut ffi::Object, id: *mut ffi::Object) -> *mut ffi::Object;
        fn DAXProbeLabel(view: *mut ffi::Object, id: *mut ffi::Object, label: *mut ffi::Object) -> BOOL;
        fn DAXProbeActivate(view: *mut ffi::Object, id: *mut ffi::Object) -> BOOL;
        fn DAXProbeLegacyActivate(view: *mut ffi::Object, id: *mut ffi::Object) -> BOOL;
        fn DAXProbeOnlyPress(view: *mut ffi::Object, id: *mut ffi::Object) -> BOOL;
        fn DAXProbeHasNoProtectedValue(view: *mut ffi::Object, id: *mut ffi::Object) -> BOOL;
    }
    struct Shared(Rc<RefCell<Engine>>);
    impl Core for Shared {
        fn send(&mut self, message: Message) -> Reply {
            self.0.borrow_mut().send(message)
        }
    }
    struct NoRaster;
    impl Raster for NoRaster {
        fn render(&mut self, _: &Frame, _: &mut [u8]) {}
    }
    const ROOT: &str = "screens/native.dsn#native";
    let source = r#"page native
thing native
  structure.screen: true
  geometry.size: 200
  state.local: { $calls = 0 }
  thing action
    geometry.size: 40
    accessibility.label: "Actual native action"
    accessibility.role: button
    interaction.pointer.click: set $calls = $calls + 1
  thing secret
    geometry.size: 40
    accessibility.label: "Actual password"
    input.type: line
    input.secure-entry: true
    input.value: "Never expose this secret"
"#;
    let archive = Archive::from_entries(vec![
        Entry {
            path: "package.dsn".into(),
            bytes:
                b"desen 1\n\npackage test/native\n  version: \"0.0.0\"\n  engine: \"1.0\"\n  entry: native\n"
                    .to_vec(),
        },
        Entry { path: "pages/native.dsn".into(), bytes: source.as_bytes().to_vec() },
    ])
    .unwrap()
    .to_bytes();
    let core = Rc::new(RefCell::new(Engine::new()));
    let trace = Rc::new(Trace::default());
    let data = std::env::temp_dir().join(format!("desen-native-semantics-{}", std::process::id()));
    let mt = MainThread::get().unwrap();
    autoreleasepool(|| {
        let host = Host::new(Box::new(Shared(core.clone())), Box::new(NoRaster), Box::new(NoRaster));
        let session = Session::with_host(
            host,
            1.0,
            Archives { given: Some(archive), bundled: None, build: None, app: None },
            DataDir::new(data),
        );
        let view = DesenView::new(
            mt,
            NSRect::new(0.0, 0.0, 200.0, 200.0),
            ViewState::new(session, Clock::new(), Some(trace.clone())).without_pointer_tracking(),
        )
        .unwrap();
        let readings = Readings {
            device: DEVICE,
            viewport: Viewport {
                width: 200.0,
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
        assert_eq!(
            view.with_state(|s| s.with_session(|session| {
                session.set_readings(2.0, readings);
                session.launch(2.0, 7)
            }))
            .flatten(),
            Some(true)
        );
        view.send_input(InputKind::Back);
        // SAFETY: registered display callback of this live main-thread view;
        // no Driver/Engine/RefCell borrow is held over the Objective-C call.
        unsafe {
            send::<_, ()>(view.as_object(), sel!(c"desenFrame:"), (std::ptr::null_mut::<ffi::Object>(),));
        }
        let action = NSString::new(&format!("{ROOT}/action")).unwrap();
        let label = NSString::new("Actual native action").unwrap();
        // SAFETY: neutral SDK selector probe over the live NSView, borrowed
        // NSString objects live for the complete call; it retains no Rust ptr.
        assert!(
            desen_shell_macos::platform::objc::bool_of(unsafe {
                DAXProbeLabel(view.as_object(), action.as_object(), label.as_object())
            }),
            "actual accessibilityChildren must expose the authored runtime id and label"
        );
        // SAFETY: the SDK selector-admission query observes the actual node.
        assert!(
            desen_shell_macos::platform::objc::bool_of(unsafe {
                DAXProbeOnlyPress(view.as_object(), action.as_object())
            }),
            "native action admission must match the actual offered actions"
        );
        // SAFETY: the public legacy AX selector probe catches Objective-C
        // exceptions entirely in Objective-C and retains no Rust pointer.
        assert!(
            desen_shell_macos::platform::objc::bool_of(unsafe {
                DAXProbeLegacyActivate(view.as_object(), action.as_object())
            }),
            "the actual legacy AX query and Press action must not throw"
        );
        view.send_input(InputKind::Back);
        // SAFETY: same live registered main-thread callback, without borrows.
        unsafe {
            send::<_, ()>(view.as_object(), sel!(c"desenFrame:"), (std::ptr::null_mut::<ffi::Object>(),));
        }
        assert_eq!(core.borrow_mut().state(ROOT, "calls"), Some(Value::Number(1.0)));
        // Later assertions are depth coverage; the absent-child BASE boundary
        // does not independently prove action/privacy branches RED.
        assert!(desen_shell_macos::platform::objc::bool_of(unsafe {
            DAXProbeActivate(view.as_object(), action.as_object())
        }));
        view.send_input(InputKind::Back);
        // SAFETY: same registered main-thread callback; all borrows ended.
        unsafe {
            send::<_, ()>(view.as_object(), sel!(c"desenFrame:"), (std::ptr::null_mut::<ffi::Object>(),));
        }
        assert_eq!(
            core.borrow_mut().state(ROOT, "calls"),
            Some(Value::Number(2.0)),
            "legacy and modern native actions each reach the actual engine once"
        );
        assert!(trace.sent.borrow().iter().any(|(_,kind)|matches!(kind,InputKind::Assist(a)if a.node==format!("{ROOT}/action")&&a.action==AssistAction::Activate)));
        let secret = NSString::new(&format!("{ROOT}/secret")).unwrap();
        // SAFETY: same no-borrow public native selector boundary.
        assert!(desen_shell_macos::platform::objc::bool_of(unsafe {
            DAXProbeHasNoProtectedValue(view.as_object(), secret.as_object())
        }));
        // Retain the actual SDK element and close through the view's existing
        // public NSWindow notification selector; no private producer hook.
        let retained = unsafe {
            desen_shell_macos::platform::objc::Id::<ffi::Object>::retain(DAXProbeFind(
                view.as_object(),
                action.as_object(),
            ))
        }
        .expect("actual retained macOS accessibility element");
        let before_close = trace.sent.borrow().len();
        // SAFETY: registered main-thread notification callback on the live
        // view; the callback accepts an unused nil notification argument.
        unsafe {
            send::<_, ()>(
                view.as_object(),
                sel!(c"windowWillClose:"),
                (std::ptr::null_mut::<ffi::Object>(),),
            );
            assert!(DAXProbeFind(view.as_object(), action.as_object()).is_null());
            let activated: BOOL = send(retained.as_ptr(), sel!(c"accessibilityPerformPress"), ());
            assert!(!desen_shell_macos::platform::objc::bool_of(activated));
        }
        assert_eq!(trace.sent.borrow().len(), before_close, "closed element cannot enqueue input");
    });
    println!("native semantics public selector: ok");
}
#[cfg(not(target_os = "macos"))]
fn main() {}
