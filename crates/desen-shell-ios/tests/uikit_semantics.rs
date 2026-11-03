//! Main-thread, no-window UIKit selector proof over the actual Engine/Host.
//! The neutral Objective-C probe is identical on BASE and candidate. The first
//! BASE boundary is absent real semantics children, never missing DAX symbols.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::print_stdout)]
#[cfg(target_os = "ios")]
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
    use desen_shell_ios::platform::{
        ffi::{self, BOOL},
        foundation::NSString,
        objc::{MainThread, Message as _, NSRect, autoreleasepool, sel, send},
        observation::Observed,
        view::{DesenView, ViewState},
    };
    use desen_shell_native::{
        clock::Clock, environment::Readings, load::Archives, session::Session, storage::DataDir,
    };
    use std::cell::RefCell;
    use std::rc::Rc;
    unsafe extern "C" {
        fn DAXProbeFind(view: *mut ffi::Object, id: *mut ffi::Object) -> *mut ffi::Object;
        fn DAXProbeLabel(view: *mut ffi::Object, id: *mut ffi::Object, label: *mut ffi::Object) -> BOOL;
        fn DAXProbeActivate(view: *mut ffi::Object, id: *mut ffi::Object) -> BOOL;
        fn DAXProbeHasNoProtectedValue(view: *mut ffi::Object, id: *mut ffi::Object) -> BOOL;
    }
    struct Shared(Rc<RefCell<Engine>>, Rc<RefCell<Vec<(f64, InputKind)>>>);
    impl Core for Shared {
        fn send(&mut self, message: Message) -> Reply {
            if let MessageBody::Input(input) = &message.body {
                self.1.borrow_mut().push((message.t, input.kind.clone()));
            }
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
    let sent = Rc::new(RefCell::new(Vec::new()));
    let data = std::env::temp_dir().join(format!("desen-uikit-semantics-{}", std::process::id()));
    let mt = MainThread::get().unwrap();
    autoreleasepool(|| {
        let host =
            Host::new(Box::new(Shared(core.clone(), sent.clone())), Box::new(NoRaster), Box::new(NoRaster));
        let mut clock = Clock::new();
        let time = clock.now();
        let mut session = Session::with_host(
            host,
            time,
            Archives { given: Some(archive), bundled: None, build: None, app: None },
            DataDir::new(data),
        );
        let readings = Readings {
            device: desen_shell_ios::readings::device(false, false, false),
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
            text_scale: 1.0,
            reduced_motion: false,
            reduced_transparency: false,
            contrast: Contrast::Standard,
            window_focused: false,
            fullscreen: false,
            suspended: false,
        };
        session.set_readings(time, readings);
        assert!(session.launch(time, 7));
        let view = DesenView::new(
            mt,
            NSRect::new(0.0, 0.0, 200.0, 200.0),
            ViewState::new(session, clock, Observed::start()),
        )
        .unwrap();
        // SAFETY: registered display callback of this live main-thread view;
        // no Driver/Engine/RefCell borrow is held over the Objective-C call.
        unsafe {
            send::<_, ()>(view.as_object(), sel!(c"desenFrame:"), (std::ptr::null_mut::<ffi::Object>(),));
        }
        let action = NSString::new(&format!("{ROOT}/action")).unwrap();
        let label = NSString::new("Actual native action").unwrap();
        // SAFETY: neutral SDK selector probe over the live UIView, borrowed
        // NSString objects live for the complete call; it retains no Rust ptr.
        assert!(
            desen_shell_ios::platform::objc::bool_of(unsafe {
                DAXProbeLabel(view.as_object(), action.as_object(), label.as_object())
            }),
            "actual accessibilityChildren must expose the authored runtime id and label"
        );
        // Later assertions are depth coverage; the absent-child BASE boundary
        // does not independently prove action/privacy branches RED.
        assert!(desen_shell_ios::platform::objc::bool_of(unsafe {
            DAXProbeActivate(view.as_object(), action.as_object())
        }));
        // SAFETY: same registered main-thread callback; all borrows ended.
        unsafe {
            send::<_, ()>(view.as_object(), sel!(c"desenFrame:"), (std::ptr::null_mut::<ffi::Object>(),));
        }
        assert_eq!(
            core.borrow_mut().state(ROOT, "calls"),
            Some(Value::Number(1.0)),
            "native action reaches the actual engine exactly once"
        );
        assert!(sent.borrow().iter().any(|(_,kind)|matches!(kind,InputKind::Assist(a)if a.node==format!("{ROOT}/action")&&a.action==AssistAction::Activate)));
        let secret = NSString::new(&format!("{ROOT}/secret")).unwrap();
        // SAFETY: same no-borrow public native selector boundary.
        assert!(desen_shell_ios::platform::objc::bool_of(unsafe {
            DAXProbeHasNoProtectedValue(view.as_object(), secret.as_object())
        }));
        // SAFETY: retain the actual public element while its view is live.
        let retained = unsafe {
            desen_shell_ios::platform::objc::Id::<ffi::Object>::retain(DAXProbeFind(
                view.as_object(),
                action.as_object(),
            ))
        }
        .expect("actual retained UIKit accessibility element");
        let before_close = sent.borrow().len();
        view.close();
        // SAFETY: these are public selectors on the retained old native
        // object and its still-live UIView after close; no Core borrow exists.
        unsafe {
            assert!(DAXProbeFind(view.as_object(), action.as_object()).is_null());
            let activated: BOOL = send(retained.as_ptr(), sel!(c"accessibilityActivate"), ());
            assert!(!desen_shell_ios::platform::objc::bool_of(activated));
        }
        assert_eq!(sent.borrow().len(), before_close, "closed native elements have no input authority");
    });
    println!("UIKit semantics public selector: ok");
}
#[cfg(not(target_os = "ios"))]
fn main() {}
