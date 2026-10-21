//! The application: its delegate, the main menu, the window and the run.
//!
//! The order follows 09 §7.3 and §4.3: the archive loads before the window
//! exists; the window and its view come next; the environment is read from
//! them, `launch` goes with a fresh seed and the stored values, and the
//! first frame is made before the window is shown.

use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::{Rc, Weak};
use std::sync::OnceLock;

use super::appkit::{
    ACTIVATION_POLICY_PROHIBITED, ACTIVATION_POLICY_REGULAR, NSApplication, NSEvent, NSWindow, TERMINATE_NOW,
};
use super::ffi::{BOOL, NO, Object};
use super::foundation::NSBundle;
use super::menu;
use super::objc::{
    ClassBuilder, ClassRef, Error, Id, MainThread, Message, NSRect, NSSize, Sel, autoreleasepool, method,
    nil, object_type, sel, send, send_super,
};
use super::pasteboard::Pasteboard;
#[cfg(feature = "native-tests")]
use super::smoke;
use super::view::{DesenView, Trace, ViewState};
use crate::args::{self, Command, Options, USAGE};
use crate::events::is_command_key_up;
use crate::runtime::clock::Clock;
use crate::runtime::load::Archives;
use crate::runtime::report;
use crate::runtime::session::Session;
use crate::runtime::storage::DataDir;
use desen_shell::update::Build;
use desen_shell_native::app_package::AppPackage;

object_type!(DesenAppDelegate);

/// The smallest content size, in points.
const MIN_SIZE: NSSize = NSSize { width: 320.0, height: 240.0 };

static DELEGATE: OnceLock<Result<ClassRef, Error>> = OnceLock::new();

/// Registers the class once per process.
pub fn delegate_class() -> Result<ClassRef, Error> {
    DELEGATE.get_or_init(register_delegate).clone()
}

type Id_ = *mut Object;

/// The methods `DesenAppDelegate` defines.
pub fn delegate_methods() -> Vec<super::objc::Method> {
    vec![
        method(
            c"applicationShouldTerminateAfterLastWindowClosed:",
            after_last_window as extern "C" fn(Id_, Sel, Id_) -> BOOL,
        ),
        method(c"applicationShouldTerminate:", should_terminate as extern "C" fn(Id_, Sel, Id_) -> usize),
    ]
}

fn register_delegate() -> Result<ClassRef, Error> {
    let mut builder = ClassBuilder::new(c"DesenAppDelegate", ClassRef::get(c"NSObject")?)?;
    builder.add_protocol(c"NSApplicationDelegate")?;
    for m in delegate_methods() {
        // SAFETY: both signatures are NSApplicationDelegate's: BOOL for
        // `…AfterLastWindowClosed:`, NSApplicationTerminateReply
        // (NSUInteger) for `applicationShouldTerminate:`, each taking the
        // NSApplication. `delegate_methods_match_appkit` checks them
        // against the protocol's encodings in the runtime.
        unsafe { builder.add_method(&m)? };
    }
    Ok(builder.register())
}

static APPLICATION: OnceLock<Result<ClassRef, Error>> = OnceLock::new();

/// Registers `DesenApplication` once per process: `NSApplication` with its
/// own `sendEvent:`.
pub fn application_class() -> Result<ClassRef, Error> {
    APPLICATION.get_or_init(register_application).clone()
}

/// The methods `DesenApplication` overrides.
pub fn application_methods() -> Vec<super::objc::Method> {
    vec![method(c"sendEvent:", send_event as extern "C" fn(Id_, Sel, Id_))]
}

fn register_application() -> Result<ClassRef, Error> {
    let mut builder = ClassBuilder::new(c"DesenApplication", ClassRef::get(c"NSApplication")?)?;
    for m in application_methods() {
        // SAFETY: `sendEvent:` is NSApplication's `(NSEvent *) -> void`;
        // `application_methods_match_appkit` checks the encoding.
        unsafe { builder.add_method(&m)? };
    }
    Ok(builder.register())
}

/// The shared application. The first call makes it a `DesenApplication`;
/// it must come before anything else asks for `NSApp`.
pub fn application(_mt: MainThread) -> Result<Id<NSApplication>, Error> {
    let cls = application_class()?;
    // SAFETY: `+sharedApplication` sent to a subclass of NSApplication
    // creates NSApp as an instance of it when there is none yet, and
    // returns it +0; main thread.
    let ptr: Id_ = unsafe { send(cls.as_object(), sel!(c"sharedApplication"), ()) };
    // SAFETY: nil or live.
    unsafe { Id::retain(ptr.cast()) }.ok_or(Error::Nil("+[DesenApplication sharedApplication]"))
}

/// AppKit's `sendEvent:` drops a key release while Command is held, so
/// the core would see ⌘A go down and never up. Those go to their window
/// (the key window when the event names none), which hands them to the
/// first responder's `keyUp:`; every other event is AppKit's.
extern "C" fn send_event(this: Id_, _cmd: Sel, event: Id_) {
    // SAFETY: AppKit passes a live NSEvent for the call's duration.
    if let Some(e) = unsafe { NSEvent::from_ptr(event) }
        && is_command_key_up(e.event_type(), e.modifier_flags())
    {
        let mut window = e.window_ptr();
        if window.is_null() {
            // SAFETY: `-keyWindow` returns a +0 NSWindow or nil.
            window = unsafe { send(this, sel!(c"keyWindow"), ()) };
        }
        if !window.is_null() {
            // SAFETY: `-[NSWindow sendEvent:]` takes an NSEvent.
            unsafe { send::<_, ()>(window, sel!(c"sendEvent:"), (event,)) };
            return;
        }
    }
    if let Ok(superclass) = ClassRef::get(c"NSApplication") {
        // SAFETY: `-[NSApplication sendEvent:]` takes an NSEvent;
        // NSApplication is our direct superclass.
        unsafe { send_super::<_, ()>(this, superclass, sel!(c"sendEvent:"), (event,)) }
    }
}

/// The window's close ends the run itself (the view stops the app), so
/// that `main` releases the engine before the process exits; AppKit's own
/// termination after the last window would exit first.
extern "C" fn after_last_window(_this: Id_, _cmd: Sel, _app: Id_) -> BOOL {
    NO
}

/// Quit needs no waiting: the view writes every queued stored value when
/// the app will terminate (`NSApplicationWillTerminateNotification`).
extern "C" fn should_terminate(_this: Id_, _cmd: Sel, _app: Id_) -> usize {
    TERMINATE_NOW
}

/// The program: parses the command line and runs the app.
pub fn main() -> ExitCode {
    match args::parse(std::env::args_os().skip(1)) {
        Ok(Command::Help) => {
            report(USAGE);
            ExitCode::SUCCESS
        }
        Ok(Command::Run(options)) => run(&options),
        Err(error) => {
            report(&error.0);
            report(USAGE);
            ExitCode::from(2)
        }
    }
}

/// Runs the app until its window closes or it quits.
pub fn run(options: &Options) -> ExitCode {
    #[cfg(not(feature = "native-tests"))]
    if options.smoke.is_some() {
        report("--smoke requires the native-tests feature");
        return ExitCode::FAILURE;
    }
    let Ok(mt) = MainThread::get() else {
        report("the app must run on the main thread");
        return ExitCode::FAILURE;
    };
    // Autoreleased references (a display link, the window's) go with the
    // pool, so a smoke run checks that the view's state was freed after it.
    let (code, watched) = autoreleasepool(|| match start(mt, options) {
        Ok(ended) => ended,
        Err(error) => {
            report(&error.to_string());
            (ExitCode::FAILURE, None)
        }
    });
    if let Some(trace) = watched {
        if trace.upgrade().is_some() {
            report("smoke: the view's state was not freed");
            return ExitCode::FAILURE;
        }
        report("smoke: ok, the view's state was freed");
    }
    code
}

/// Runs the app; returns its exit code and, for a smoke run, the trace
/// the view's state held.
fn start(mt: MainThread, options: &Options) -> Result<(ExitCode, Option<Weak<Trace>>), Error> {
    // The archive loads before there is a window (09 §7.3).
    let given = options.source.as_ref().and_then(|source| source.archive().map_err(|e| report(&e)).ok());
    let bundle = NSBundle::main()?;
    let home = std::env::var_os("HOME").map(PathBuf::from);
    // An opened app package is its own app: its archive, bindings,
    // registry and data folder, never this runner bundle's.
    let opened = match options.app.as_deref().map(AppPackage::open).transpose() {
        Ok(opened) => opened,
        Err(problem) => {
            report(&problem.0);
            return Ok((ExitCode::FAILURE, None));
        }
    };
    let source_path = options.source.as_ref().map(|s| s.path());
    let data = match (&opened, options.data.as_deref(), home.as_deref()) {
        (Some(package), None, Some(home)) => Ok(package.data(home)),
        _ => DataDir::resolve(
            options.data.as_deref(),
            home.as_deref(),
            bundle.identifier().as_deref().filter(|_| opened.is_none()),
            source_path,
        ),
    };
    let data = match data {
        Ok(data) => data,
        Err(problem) => {
            report(&problem.0);
            return Ok((ExitCode::FAILURE, None));
        }
    };
    // The package's bindings; else the supplied ones, else the developer's
    // file in the bundle, beside the archive and outside the design.
    let bindings = match &opened {
        Some(package) => package.bindings.clone(),
        None => {
            let supplied =
                options.bindings.clone().or_else(|| bundle.resource("bindings", "json").map(PathBuf::from));
            match supplied.as_deref().map(std::fs::read).transpose() {
                Ok(bindings) => bindings,
                Err(error) => {
                    report(&format!("cannot read the supplied bindings: {error}"));
                    return Ok((ExitCode::FAILURE, None));
                }
            }
        }
    };
    // A bundle or package that names its registry checks for its release
    // (09 §7.4); a given archive is a development run and runs as it is.
    let platform = desen_shell::update::Platform::Macos;
    let build = match &opened {
        Some(package) => package
            .registry
            .as_deref()
            .zip(bindings.as_deref())
            .map(|(registry, bindings)| Build::new(registry, bindings.to_vec(), platform))
            .transpose(),
        None => desen_shell_apple::platform::release::build(&bundle, bindings.as_deref(), platform),
    };
    let build = match build {
        Ok(build) => build.filter(|_| options.runs_bundled()),
        Err(problem) => {
            report(&format!("release check: {problem}"));
            None
        }
    };
    let bundled = match &opened {
        Some(package) => Some(package.archive.clone()),
        None => bundle.resource("app", "dsnpkg").map(PathBuf::from),
    };
    let app = opened.as_ref().map(|package| package.identity.clone());
    let archives = Archives { given, bundled, build, app };
    let mut clock = Clock::new();
    let frame_name = data.frame_name();
    let mut session = Session::open_with_bindings(clock.now(), archives, data, bindings);
    // A tick never waits for the disk; without a thread for it, stored
    // values are written as they come.
    if !session.write_in_background() {
        report("stored values are written on the main thread: no thread could be made for them");
    }
    for problem in session.take_problems() {
        report(&problem.0);
    }
    report(&session.running());

    // Before anything else asks for NSApp, so NSApp is ours.
    let app = application(mt)?;
    let smoke = options.smoke;
    // A smoke run must never take focus from the user. `finishLaunching`
    // activates even an accessory app started from a terminal (macOS 26),
    // and one that becomes an accessory later is activated then; a
    // prohibited app is never activated and still shows its window.
    app.set_policy(if smoke.is_some() { ACTIVATION_POLICY_PROHIBITED } else { ACTIVATION_POLICY_REGULAR });
    let delegate_cls = delegate_class()?;
    // SAFETY: `+new` returns +1; our delegate class has no other state.
    let delegate: Option<Id<DesenAppDelegate>> =
        unsafe { Id::from_owned(send::<_, Id_>(delegate_cls.as_object(), sel!(c"new"), ()).cast()) };
    let delegate = delegate.ok_or(Error::Nil("+[DesenAppDelegate new]"))?;
    app.set_delegate(delegate.as_object());
    let name = title(options);
    app.set_main_menu(&*menu::main_menu(mt, &app, "Desen")?);

    // Without --size the window's frame is the usable area of the screen it
    // opens on; a frame saved from an earlier run then replaces it.
    let (size, screen) = match options.size {
        Some((width, height)) => (NSSize { width, height }, None),
        None => {
            let frame =
                NSWindow::main_screen_visible_frame(mt).ok_or(Error::Nil("+[NSScreen mainScreen]"))?;
            (NSWindow::content_rect_for_frame(frame)?.size, Some(frame))
        }
    };
    let window = NSWindow::new(mt, size, MIN_SIZE, &name)?;
    let trace = smoke.map(|_| Rc::new(Trace::default()));
    // A smoke run never touches the user's clipboard.
    let pasteboard = if smoke.is_some() { Pasteboard::private(mt)? } else { Pasteboard::general(mt)? };
    let mut state = ViewState::new(session, clock, trace.clone()).with_pasteboard(pasteboard);
    // A smoke run moves the pointer itself; the user's must not mix in.
    if smoke.is_some() {
        state = state.without_pointer_tracking();
    }
    let view = DesenView::new(mt, NSRect::new(0.0, 0.0, size.width, size.height), state)?;
    // The display link comes autoreleased: its pool ends before the run.
    autoreleasepool(|| view.attach(&window))?;
    // A development check's window keeps no frame between runs.
    #[cfg(feature = "native-tests")]
    if smoke.is_some() {
        smoke::place(&window);
    }
    if smoke.is_none() {
        match screen {
            Some(frame) => window.set_frame_origin(frame.origin),
            None => window.center(),
        }
        if options.size.is_none() {
            window.set_frame_autosave_name(&frame_name)?;
        }
    }

    let seed = match options.seed {
        Some(seed) => seed,
        None => desen_shell_apple::platform::system::fresh_seed()?,
    };
    // The window is key once shown exactly when the app takes focus; the
    // first frame is made for the shown window, not the unshown one.
    let focused = options.takes_focus();
    view.launch(&window, seed, focused);
    if focused {
        app.activate();
        window.make_key_and_order_front();
    } else {
        window.order_front_regardless();
    }

    #[cfg(feature = "native-tests")]
    let harness = match smoke {
        None => None,
        Some(end) => {
            let trace = trace.clone().ok_or(Error::Nil("the smoke trace"))?;
            Some(smoke::start(mt, &app, &window, &view, trace, end)?)
        }
    };
    app.run();

    // The window closed. AppKit keeps a closed window alive for a while,
    // so the view leaves it now and goes with the last reference.
    #[cfg(feature = "native-tests")]
    drop(harness);
    window.remove_content_view();
    drop(view);
    drop(window);
    // The application lets go of its delegate before the delegate goes.
    app.set_delegate(nil());
    drop(delegate);
    Ok((ExitCode::SUCCESS, trace.map(|t| Rc::downgrade(&t))))
}

/// The window's title: the package's name, or the app's.
fn title(options: &Options) -> String {
    options
        .source
        .as_ref()
        .map(|s| s.path())
        .or(options.app.as_deref())
        .and_then(|path| path.file_stem())
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_else(|| "Desen".into())
}
