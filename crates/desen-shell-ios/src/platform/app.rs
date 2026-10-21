//! The application: its delegate, the scene's delegate, which opens the
//! session and makes the window and the view when its scene connects, and
//! `UIApplicationMain`, which runs them. The app's `Info.plist` names the
//! scene's delegate class.

use std::ffi::{CStr, c_void};
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::OnceLock;

use desen_shell_native::clock::Clock;
use desen_shell_native::load::Archives;
use desen_shell_native::session::Session;
use desen_shell_native::storage::DataDir;

use super::ffi::{self, BOOL, Object, YES};
use super::foundation::{NSBundle, NSString, new_object};
use super::objc::{
    ClassBuilder, ClassRef, Error, Id, MainThread, Message, NSRect, Sel, autoreleasepool, ivar_offset,
    method, nil, object_type, sel, send, send_super,
};
use super::view::{DesenView, ViewState};
use crate::runtime::report;

object_type!(DesenSceneDelegate);

type Id_ = *mut Object;

const SCENE_IVAR: &CStr = c"desenScene";

/// What one connected scene keeps alive.
struct Scene {
    window: Id<Object>,
    _controller: Id<Object>,
    view: Id<DesenView>,
}

/// Runs the app; returns only if UIKit cannot start.
pub fn main() -> ExitCode {
    let started = autoreleasepool(|| -> Result<Id<NSString>, Error> {
        MainThread::get()?;
        app_delegate_class()?;
        scene_delegate_class()?;
        NSString::new("DesenAppDelegate")
    });
    let delegate = match started {
        Ok(delegate) => delegate,
        Err(error) => {
            report(&error.to_string());
            return ExitCode::FAILURE;
        }
    };
    // SAFETY: main thread; the arguments are the process's own; a nil
    // principal class is UIApplication; the delegate's class is registered
    // and named by a live NSString.
    unsafe { ffi::UIApplicationMain(*ffi::_NSGetArgc(), *ffi::_NSGetArgv(), nil(), delegate.as_object()) };
    ExitCode::SUCCESS
}

static APP_DELEGATE: OnceLock<Result<ClassRef, Error>> = OnceLock::new();
static SCENE_DELEGATE: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();

fn app_delegate_class() -> Result<ClassRef, Error> {
    APP_DELEGATE
        .get_or_init(|| {
            // UIKit's images do not make `UIApplicationDelegate` known to
            // the runtime (an app's compiled code does); UIKit sends the
            // delegate's methods by `respondsToSelector:`, so the class
            // defines them without adopting it.
            let mut builder = ClassBuilder::new(c"DesenAppDelegate", ClassRef::get(c"UIResponder")?)?;
            let launched = method(
                c"application:didFinishLaunchingWithOptions:",
                did_finish_launching as extern "C" fn(Id_, Sel, Id_, Id_) -> BOOL,
            );
            // SAFETY: the IMP's signature is UIApplicationDelegate's.
            unsafe { builder.add_method(&launched)? };
            Ok(builder.register())
        })
        .clone()
}

fn scene_delegate_class() -> Result<(ClassRef, isize), Error> {
    SCENE_DELEGATE
        .get_or_init(|| {
            let mut builder = ClassBuilder::new(c"DesenSceneDelegate", ClassRef::get(c"UIResponder")?)?;
            builder.add_ivar::<*mut c_void>(SCENE_IVAR)?;
            builder.add_protocol(c"UIWindowSceneDelegate")?;
            type Scene_ = extern "C" fn(Id_, Sel, Id_);
            let methods = [
                method(
                    c"scene:willConnectToSession:options:",
                    will_connect as extern "C" fn(Id_, Sel, Id_, Id_, Id_),
                ),
                method(c"sceneDidBecomeActive:", did_become_active as Scene_),
                method(c"sceneWillResignActive:", will_resign_active as Scene_),
                method(c"sceneDidEnterBackground:", did_enter_background as Scene_),
                method(c"sceneWillEnterForeground:", will_enter_foreground as Scene_),
                method(c"sceneDidDisconnect:", did_disconnect as Scene_),
                method(c"dealloc", scene_dealloc as extern "C" fn(Id_, Sel)),
            ];
            for m in &methods {
                // SAFETY: each IMP's signature is UISceneDelegate's.
                unsafe { builder.add_method(m)? };
            }
            let cls = builder.register();
            Ok((cls, ivar_offset(cls, SCENE_IVAR)?))
        })
        .clone()
}

extern "C" fn did_finish_launching(_this: Id_, _cmd: Sel, _app: Id_, _options: Id_) -> BOOL {
    YES
}

/// The scene's slot for its `Scene`.
fn slot(this: Id_) -> Option<*mut *mut Scene> {
    let Some(Ok((_, offset))) = SCENE_DELEGATE.get() else { return None };
    // SAFETY: `this` is a live instance of our class; `offset` is its
    // pointer-sized ivar.
    Some(unsafe { this.cast::<u8>().offset(*offset).cast::<*mut Scene>() })
}

fn scene_of<'a>(this: Id_) -> Option<&'a Scene> {
    // SAFETY: the slot is NULL or the box `will_connect` leaked, which
    // only `did_disconnect` and `dealloc` free; main thread.
    unsafe { slot(this)?.read().as_ref() }
}

/// Takes the scene's `Scene` out of its slot.
fn take_scene(this: Id_) -> Option<Box<Scene>> {
    let slot = slot(this)?;
    // SAFETY: as in `scene_of`; the slot is cleared before the box goes.
    unsafe {
        let scene = slot.read();
        slot.write(std::ptr::null_mut());
        (!scene.is_null()).then(|| Box::from_raw(scene))
    }
}

/// The session of the package bundled with the app (09 §7.3): the data
/// folder is the app's own, the bindings are the developer's file in the
/// bundle, beside the archive and outside the design.
fn open_session(
    clock: &mut Clock,
    #[cfg(feature = "native-tests")] observed: &super::observation::Observed,
) -> Result<Session, String> {
    let bundle = NSBundle::main().map_err(|e| e.to_string())?;
    let home = std::env::var_os("HOME").map(PathBuf::from);
    let data =
        DataDir::resolve(None, home.as_deref(), bundle.identifier().as_deref(), None).map_err(|p| p.0)?;
    let bindings = bundle
        .resource("bindings", "json")
        .map(|path| std::fs::read(&path).map_err(|e| format!("cannot read the bundled bindings: {e}")))
        .transpose()?;
    // A bundle that names its registry checks for its release (09 §7.4).
    let build = desen_shell_apple::platform::release::build(
        &bundle,
        bindings.as_deref(),
        desen_shell::update::Platform::Ios,
    )
    .map_err(|problem| report(&format!("release check: {problem}")))
    .ok()
    .flatten();
    let archives = Archives {
        given: None,
        bundled: bundle.resource("app", "dsnpkg").map(PathBuf::from),
        build,
        app: None,
    };
    #[cfg(not(feature = "native-tests"))]
    let mut session = Session::open_with_bindings(clock.now(), archives, data, bindings);
    #[cfg(feature = "native-tests")]
    let mut session = observed.open(clock.now(), archives, data, bindings);
    if !session.write_in_background() {
        report("stored values are written on the main thread: no thread could be made for them");
    }
    for problem in session.take_problems() {
        report(&problem.0);
    }
    report(&session.running());
    Ok(session)
}

extern "C" fn will_connect(this: Id_, _cmd: Sel, scene: Id_, _session: Id_, _options: Id_) {
    autoreleasepool(|| {
        if let Err(error) = connect(this, scene) {
            report(&error);
        }
    })
}

/// Opens the session and shows its view as the window's root view.
fn connect(this: Id_, scene: Id_) -> Result<(), String> {
    let mt = MainThread::get().map_err(|e| e.to_string())?;
    let mut clock = Clock::new();
    #[cfg(not(feature = "native-tests"))]
    let session = open_session(&mut clock)?;
    #[cfg(feature = "native-tests")]
    let observed = super::observation::Observed::start();
    #[cfg(feature = "native-tests")]
    let session = open_session(&mut clock, &observed)?;
    let window_cls = ClassRef::get(c"UIWindow").map_err(|e| e.to_string())?;
    // SAFETY: `+alloc` is +1; `-initWithWindowScene:` takes a UIWindowScene
    // and returns +1 or nil; `-bounds` returns CGRect.
    let (window, bounds) = unsafe {
        let raw: Id_ = send(window_cls.as_object(), sel!(c"alloc"), ());
        let window: Id_ = send(raw, sel!(c"initWithWindowScene:"), (scene,));
        let window =
            Id::<Object>::from_owned(window).ok_or("-[UIWindow initWithWindowScene:] returned nil")?;
        let bounds: NSRect = send(window.as_ptr(), sel!(c"bounds"), ());
        (window, bounds)
    };
    #[cfg(not(feature = "native-tests"))]
    let state = ViewState::new(session, clock);
    #[cfg(feature = "native-tests")]
    let state = ViewState::new(session, clock, observed);
    let view = DesenView::new(mt, bounds, state).map_err(|e| e.to_string())?;
    // SAFETY: UIViewController's plain `-init` is its designated
    // initializer; main thread.
    let controller: Id<Object> = unsafe { new_object(c"UIViewController") }.map_err(|e| e.to_string())?;
    // SAFETY: `-setView:` takes a UIView, `-setRootViewController:` a
    // UIViewController; `-makeKeyAndVisible` takes nothing.
    unsafe {
        send::<_, ()>(controller.as_ptr(), sel!(c"setView:"), (view.as_object(),));
        send::<_, ()>(window.as_ptr(), sel!(c"setRootViewController:"), (controller.as_ptr(),));
        send::<_, ()>(window.as_ptr(), sel!(c"makeKeyAndVisible"), ());
    }
    view.attach().map_err(|e| e.to_string())?;
    #[cfg(feature = "native-tests")]
    super::smoke::start(&view).map_err(|e| e.to_string())?;
    let boxed = Box::into_raw(Box::new(Scene { window, _controller: controller, view }));
    let slot = slot(this).ok_or("the scene delegate has no slot")?;
    // SAFETY: the slot is our class's pointer-sized ivar of a live
    // instance; a scene connects once.
    unsafe { slot.write(boxed) };
    Ok(())
}

extern "C" fn did_become_active(this: Id_, _cmd: Sel, _scene: Id_) {
    autoreleasepool(|| {
        if let Some(scene) = scene_of(this) {
            scene.view.set_active(true);
            #[cfg(feature = "native-tests")]
            super::observation::scene("sceneDidBecomeActive", &scene.view);
        }
    })
}

extern "C" fn will_resign_active(this: Id_, _cmd: Sel, _scene: Id_) {
    autoreleasepool(|| {
        if let Some(scene) = scene_of(this) {
            scene.view.set_active(false);
            #[cfg(feature = "native-tests")]
            super::observation::scene("sceneWillResignActive", &scene.view);
        }
    })
}

extern "C" fn did_enter_background(this: Id_, _cmd: Sel, _scene: Id_) {
    autoreleasepool(|| {
        if let Some(scene) = scene_of(this) {
            scene.view.set_background(true);
            #[cfg(feature = "native-tests")]
            super::observation::scene("sceneDidEnterBackground", &scene.view);
        }
    })
}

extern "C" fn will_enter_foreground(this: Id_, _cmd: Sel, _scene: Id_) {
    autoreleasepool(|| {
        if let Some(scene) = scene_of(this) {
            scene.view.set_background(false);
            #[cfg(feature = "native-tests")]
            super::observation::scene("sceneWillEnterForeground", &scene.view);
        }
    })
}

extern "C" fn did_disconnect(this: Id_, _cmd: Sel, _scene: Id_) {
    autoreleasepool(|| {
        if let Some(scene) = take_scene(this) {
            scene.view.close();
            // SAFETY: `-setHidden:` takes BOOL.
            unsafe { send::<_, ()>(scene.window.as_ptr(), sel!(c"setHidden:"), (YES,)) };
        }
    })
}

extern "C" fn scene_dealloc(this: Id_, _cmd: Sel) {
    drop(take_scene(this));
    if let Ok(parent) = ClassRef::get(c"UIResponder") {
        // SAFETY: `-[UIResponder dealloc]` takes nothing; `this` is not
        // used after it.
        unsafe { send_super::<_, ()>(this, parent, sel!(c"dealloc"), ()) };
    }
}
