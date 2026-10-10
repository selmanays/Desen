//! `DesenView`: the window's content view, an `NSView` subclass defined at
//! run time. It owns the [`Session`] through one ivar, hosts its own layer
//! and shows the frames there, turns AppKit's events into inputs, ticks
//! from a display link and a timer, and is the window's delegate.
//!
//! Reentrancy: AppKit may call back into the view while the view is inside
//! a call into AppKit. No `RefCell` borrow is held across an Objective-C
//! send; a message that finds the session borrowed is queued and delivered
//! when it is free, never a panic.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, VecDeque};
use std::ffi::{CStr, c_void};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::OnceLock;

use desen_frame::{
    Cursor, DataErrorKind, DataPart, DataReply, EnvironmentValues, InputKind, InputResult, Insets,
    PastedContent, Point, ReplyValue, Response, Viewport,
};
use desen_shell::host::{CursorBitmap, ShellRequest};
use desen_shell::pixels::PixelRect;

use super::appkit::{self, NSApplication, NSEvent, NSWindow};
use super::edit::{EditMenu, MenuEvent};
use super::ffi::{BOOL, Object, YES};
use super::foundation::{NSDate, NSRunLoop, NSTimer, current_locale, time_zone_name};
use super::objc::{
    ClassBuilder, ClassRef, Error, Id, MainThread, Message, Method, NSRect, NSSize, Sel, autoreleasepool,
    bool_of, ivar_offset, method, nil, object_type, sel, send, send_super, to_bool,
};
use super::pasteboard::Pasteboard;
use super::surface::{self, Presenter};
use super::{cursor, edit, keyboard, picker, quartz, settings, text};
use crate::cursors::{self, Native, Shown};
use crate::events::{
    ButtonHandler, MagnifyFields, MagnifyTracker, MouseFields, MouseKind, PointerTracker, ScrollFields,
    WheelTracker,
};
use crate::files::{Directory, Files};
use crate::frame_bytes::FrameImage;
use crate::keys::KeysDown;
use crate::runtime::clock::Clock;
use crate::runtime::environment::{PlatformSettings, Readings};
use crate::runtime::file_save::{FileSaveWorker, Source as SaveSource};
use crate::runtime::file_store::{FileStoreWorker, Job as StoreJob};
use crate::runtime::session::Session;
use crate::runtime::ticks::Wake;
use crate::runtime::{report, report_diagnostics};
use crate::text_input::{SecureInput, TextInputClient};

object_type!(DesenView);

const STATE_IVAR: &CStr = c"desenState";

/// Mouse hover remains active in inactive windows. AppKit does not send
/// cursorUpdate for ActiveAlways, so cursor tracking uses its own area
/// active only in the key window. Both follow the view's visible rect.
const HOVER_TRACKING_OPTIONS: usize = 0x01 | 0x02 | 0x80 | 0x200;
const CURSOR_TRACKING_OPTIONS: usize = 0x04 | 0x20 | 0x200;

/// A repeating timer whose fire date the view sets; the interval only
/// matters if nothing resets it.
const TIMER_INTERVAL_S: f64 = 3600.0;

/// What arrives while the session is borrowed further up the stack.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Pending {
    Input(InputKind),
    Readings(Readings),
    Settings(PlatformSettings),
    Data(DataReply),
    Response(Response),
}

/// Which callback ran.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Callback {
    DisplayLink,
    Timer,
}

/// One frame the view presented.
#[derive(Debug, Clone, PartialEq)]
pub struct FrameRecord {
    pub t: f64,
    pub width: u32,
    pub height: u32,
    pub damage: Vec<PixelRect>,
    pub density: f64,
}

/// What a smoke run watches: the view's traffic, recorded as it happens.
#[derive(Debug, Default)]
pub struct Trace {
    /// Inputs sent to the core with their ids.
    pub sent: RefCell<Vec<(u64, InputKind)>>,
    pub results: RefCell<Vec<InputResult>>,
    pub frames: RefCell<Vec<FrameRecord>>,
    /// Every tick's time and the due time it reported.
    pub ticks: RefCell<Vec<(f64, Option<f64>)>>,
    /// At each tick, how many inputs and readings had gone to the core.
    pub messages_at_tick: RefCell<Vec<usize>>,
    /// Every display-link and timer callback, and whether it ran on the
    /// main thread.
    pub callbacks: RefCell<Vec<(Callback, bool)>>,
    /// Every request the core sent, in order.
    pub requests: RefCell<Vec<ShellRequest>>,
    /// Every change of the platform's readings after launch, with its time.
    pub readings: RefCell<Vec<(f64, Readings)>>,
    /// Every cursor request and what the view shows for it.
    pub cursors: RefCell<Vec<(Cursor, Shown)>>,
    /// What the text's edit menu did.
    pub menus: RefCell<Vec<MenuEvent>>,
}

/// The cursor the view shows and whether the pointer is over it.
#[derive(Default)]
struct PointerCursor {
    current: Option<Id<Object>>,
    inside: bool,
}

/// The Rust side of one view.
pub struct ViewState {
    /// `None` once the window has closed: the engine is gone.
    session: RefCell<Option<Session>>,
    clock: RefCell<Clock>,
    pending: RefCell<VecDeque<Pending>>,
    pointer: RefCell<PointerTracker>,
    wheel: RefCell<WheelTracker>,
    magnify: RefCell<MagnifyTracker>,
    /// The key presses that went to the core.
    pub(super) keys: RefCell<KeysDown>,
    /// The focused text input's document for the input methods.
    pub(super) text: RefCell<TextInputClient>,
    pub(super) secure: RefCell<SecureInput>,
    /// The clipboard: the system's, or a smoke run's own.
    pasteboard: Option<Pasteboard>,
    /// The files pasted so far, by reference.
    files: RefCell<Files>,
    /// A modal panel may run callbacks that deliver another request.
    picking: Cell<bool>,
    file_stores: RefCell<FileStoreWorker>,
    file_saves: RefCell<FileSaveWorker>,
    save_destinations: RefCell<BTreeMap<u64, Option<PathBuf>>>,
    save_picker: Cell<Option<u64>>,
    downloads: RefCell<super::http::HttpClient>,
    http: RefCell<super::http::HttpClient>,
    cursor: RefCell<PointerCursor>,
    /// The text's edit menu.
    pub(super) edit_menu: RefCell<EditMenu>,
    /// Whether this macOS has macOS 15's cursors.
    macos15: bool,
    /// The view follows pointer hover and cursor updates with tracking areas.
    follows_pointer: bool,
    /// The view this state belongs to: it frees the state in `dealloc`,
    /// so the pointer is live whenever the state is. Set once, before the
    /// state goes into the view.
    pub(super) view: Id_,
    /// The hosted layer, retained here as well as by the view; set once,
    /// before the state goes into the view.
    layer: Option<Id<Object>>,
    /// The buffers the layer shows the frames in.
    presenter: RefCell<Presenter>,
    link: RefCell<Option<Id<Object>>>,
    timer: RefCell<Option<Id<NSTimer>>>,
    tracking: RefCell<Option<(Id<Object>, Id<Object>)>>,
    trace: Option<Rc<Trace>>,
}

impl ViewState {
    /// The state of a view whose `session` was opened at a time `clock`
    /// read, so the messages that follow never go back from it.
    pub fn new(session: Session, clock: Clock, trace: Option<Rc<Trace>>) -> ViewState {
        ViewState {
            session: RefCell::new(Some(session)),
            clock: RefCell::new(clock),
            pending: RefCell::new(VecDeque::new()),
            pointer: RefCell::new(PointerTracker::new()),
            wheel: RefCell::new(WheelTracker::new()),
            magnify: RefCell::new(MagnifyTracker::new()),
            keys: RefCell::new(KeysDown::new()),
            text: RefCell::new(TextInputClient::new()),
            secure: RefCell::new(SecureInput::default()),
            pasteboard: None,
            files: RefCell::new(Files::new()),
            picking: Cell::new(false),
            file_stores: RefCell::new(FileStoreWorker::new()),
            file_saves: RefCell::new(FileSaveWorker::default()),
            save_destinations: RefCell::new(BTreeMap::new()),
            save_picker: Cell::new(None),
            downloads: RefCell::new(super::http::HttpClient::default()),
            http: RefCell::new(super::http::HttpClient::default()),
            cursor: RefCell::new(PointerCursor::default()),
            edit_menu: RefCell::new(EditMenu::default()),
            macos15: cursor::has_macos15_cursors(),
            follows_pointer: true,
            view: nil(),
            layer: None,
            presenter: RefCell::new(Presenter::new()),
            link: RefCell::new(None),
            timer: RefCell::new(None),
            tracking: RefCell::new(None),
            trace,
        }
    }

    /// The state with its clipboard.
    pub fn with_pasteboard(self, pasteboard: Pasteboard) -> ViewState {
        ViewState { pasteboard: Some(pasteboard), ..self }
    }

    /// The state of a view with no tracking area: the user's pointer never
    /// moves over it or leaves it. A smoke run drives the pointer itself,
    /// and a real one over its window would mix in.
    pub fn without_pointer_tracking(self) -> ViewState {
        ViewState { follows_pointer: false, ..self }
    }

    fn now(&self) -> f64 {
        self.clock.borrow_mut().now()
    }

    /// What a paste carries, read from the clipboard now (09 §4.4 item 6).
    pub(super) fn paste_content(&self) -> PastedContent {
        match &self.pasteboard {
            Some(pasteboard) => pasteboard.content(&self.files),
            None => PastedContent { text: None, files: Vec::new() },
        }
    }

    /// The clipboard's plain text.
    pub fn clipboard_text(&self) -> Option<String> {
        self.pasteboard.as_ref().and_then(Pasteboard::text)
    }

    /// Whether the text's edit menu shows.
    pub fn edit_menu_open(&self) -> bool {
        self.edit_menu.borrow().is_open()
    }

    pub(super) fn trace_menu(&self, event: MenuEvent) {
        if let Some(trace) = &self.trace {
            trace.menus.borrow_mut().push(event);
        }
    }

    /// The `NSCursor` the view shows over itself, if the core chose one.
    pub fn cursor(&self) -> Option<Id<Object>> {
        self.cursor.borrow().current.clone()
    }

    /// The hosted layer, nil before the view has one.
    fn layer(&self) -> *mut Object {
        self.layer.as_ref().map_or_else(nil, Id::as_ptr)
    }

    /// Runs `f` with the session unless it is borrowed further up the
    /// stack or gone.
    pub fn with_session<R>(&self, f: impl FnOnce(&mut Session) -> R) -> Option<R> {
        let mut slot = self.session.try_borrow_mut().ok()?;
        slot.as_mut().map(f)
    }

    /// The text-input session the shell has from the core.
    pub fn text_session(&self) -> Option<desen_frame::TextInputSession> {
        self.text.borrow().session().cloned()
    }

    /// Whether the input method takes part: the view offers its input
    /// context.
    pub fn uses_input_method(&self) -> bool {
        self.text.borrow().uses_input_method()
    }

    /// The environment the core has.
    pub fn environment(&self) -> Option<EnvironmentValues> {
        self.with_session(|s| s.environment().cloned()).flatten()
    }

    /// The last frame as the image the layer should show.
    pub fn frame_image(&self) -> Option<FrameImage> {
        self.with_session(|s| FrameImage::new(s.pixels(), s.frame_size(), s.frame_density())).flatten()
    }

    /// Hands a message to the session behind any queued before it; while
    /// the session is borrowed it waits in the queue.
    pub(super) fn deliver(&self, pending: Pending) {
        self.pending.borrow_mut().push_back(pending);
        self.drain();
    }

    /// Delivers what was queued, in order, while the session is free.
    /// After the window closed there is no session and the queue empties.
    fn drain(&self) {
        loop {
            let Ok(mut slot) = self.session.try_borrow_mut() else { return };
            let Some(pending) = self.pending.borrow_mut().pop_front() else { return };
            let now = self.now();
            if let Some(session) = slot.as_mut() {
                self.apply(session, now, &pending);
            }
        }
    }

    fn apply(&self, session: &mut Session, now: f64, pending: &Pending) {
        match pending {
            Pending::Input(kind) => {
                if let (Some(id), Some(trace)) = (session.input(now, kind.clone()), &self.trace) {
                    trace.sent.borrow_mut().push((id, kind.clone()));
                }
            }
            Pending::Readings(readings) => {
                if let Some(trace) = &self.trace {
                    trace.readings.borrow_mut().push((now, readings.clone()));
                }
                session.set_readings(now, readings.clone());
            }
            Pending::Settings(settings) => session.set_settings(now, *settings),
            Pending::Data(reply) => session.reply(now, reply.clone()),
            Pending::Response(response) => session.response(now, response.clone()),
        }
    }

    /// The readings with one change, delivered. Changes come from AppKit's
    /// notifications at the top of the stack, where the session is free;
    /// before launch there are no readings yet and launch reads them all.
    fn update_readings(&self, change: impl FnOnce(&mut Readings)) {
        let Some(Some(mut readings)) = self.with_session(|s| s.readings().cloned()) else { return };
        change(&mut readings);
        self.deliver(Pending::Readings(readings));
    }
}

static CLASS: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();

/// Registers the class once per process (a second `objc_allocateClassPair`
/// with the same name would fail).
pub fn view_class() -> Result<(ClassRef, isize), Error> {
    CLASS.get_or_init(register).clone()
}

fn register() -> Result<(ClassRef, isize), Error> {
    let mut builder = ClassBuilder::new(c"DesenView", ClassRef::get(c"NSView")?)?;
    builder.add_ivar::<*mut c_void>(STATE_IVAR)?;
    builder.add_protocol(c"NSWindowDelegate")?;
    builder.add_protocol(c"NSTextInputClient")?;
    for m in methods() {
        // SAFETY: each IMP's Rust signature is the C signature AppKit's
        // headers declare for that selector (checked against the runtime's
        // own encodings by the tests).
        unsafe { builder.add_method(&m)? };
    }
    let cls = builder.register();
    Ok((cls, ivar_offset(cls, STATE_IVAR)?))
}

type Id_ = *mut Object;

/// The methods `DesenView` defines or overrides.
pub fn methods() -> Vec<Method> {
    type Event = extern "C" fn(Id_, Sel, Id_);
    type Plain = extern "C" fn(Id_, Sel);
    let mut methods = vec![
        method(c"isFlipped", yes as extern "C" fn(Id_, Sel) -> BOOL),
        method(c"acceptsFirstResponder", yes as extern "C" fn(Id_, Sel) -> BOOL),
        method(c"mouseDown:", mouse_down as Event),
        method(c"mouseUp:", mouse_up as Event),
        method(c"mouseDragged:", mouse_dragged as Event),
        method(c"rightMouseDown:", mouse_down as Event),
        method(c"rightMouseUp:", mouse_up as Event),
        method(c"rightMouseDragged:", mouse_dragged as Event),
        method(c"otherMouseDown:", mouse_down as Event),
        method(c"otherMouseUp:", mouse_up as Event),
        method(c"otherMouseDragged:", mouse_dragged as Event),
        method(c"mouseMoved:", mouse_moved as Event),
        method(c"mouseEntered:", mouse_entered as Event),
        method(c"mouseExited:", mouse_exited as Event),
        method(c"scrollWheel:", scroll_wheel as Event),
        method(c"magnifyWithEvent:", magnify_with_event as Event),
        method(c"cursorUpdate:", cursor_update as Event),
        method(c"updateTrackingAreas", update_tracking_areas as Plain),
        method(c"setFrameSize:", set_frame_size as extern "C" fn(Id_, Sel, NSSize)),
        method(c"viewDidChangeBackingProperties", backing_changed as Plain),
        method(c"desenFrame:", desen_frame as Event),
        method(c"desenTimer:", desen_timer as Event),
        method(c"desenSettingsChanged:", settings_changed as Event),
        method(c"desenWillTerminate:", will_terminate as Event),
        method(c"viewDidChangeEffectiveAppearance", appearance_changed as Plain),
        method(c"dealloc", dealloc as Plain),
        // NSWindowDelegate.
        method(c"windowWillClose:", window_will_close as Event),
        method(c"windowDidBecomeKey:", window_did_become_key as Event),
        method(c"windowDidResignKey:", window_did_resign_key as Event),
        method(c"windowDidEnterFullScreen:", window_full_screen_changed as Event),
        method(c"windowDidExitFullScreen:", window_full_screen_changed as Event),
        method(c"windowDidChangeOcclusionState:", window_occlusion_changed as Event),
    ];
    methods.extend(keyboard::methods());
    methods.extend(edit::methods());
    methods.extend(text::methods());
    methods
}

/// The state behind an instance. The runtime dispatches our IMPs only to
/// live instances of our class, and only `dealloc` frees the state, so the
/// reference is valid for the whole callback; all access is on the main
/// thread. Mutable parts sit in cells and are borrowed briefly.
pub(super) fn state_of<'a>(this: Id_) -> Option<&'a ViewState> {
    let Some(Ok((_, offset))) = CLASS.get() else { return None };
    // SAFETY: `this` is a live instance of our class (or a KVO subclass,
    // which keeps the ivar layout); `offset` is our pointer-sized ivar.
    let slot = unsafe { this.cast::<u8>().offset(*offset).cast::<*const ViewState>() };
    // SAFETY: the slot is NULL (alloc zero-fills) or the box `new` leaked,
    // which only `dealloc` frees.
    unsafe { slot.read().as_ref() }
}

impl DesenView {
    /// A new view with `frame` owning `state`, hosting its own layer.
    pub fn new(_mt: MainThread, frame: NSRect, state: ViewState) -> Result<Id<DesenView>, Error> {
        let (cls, offset) = view_class()?;
        // SAFETY: `+alloc` returns a +1, zero-filled instance.
        let raw: Id_ = unsafe { send(cls.as_object(), sel!(c"alloc"), ()) };
        // SAFETY: `-[NSView initWithFrame:]` takes NSRect and returns +1 or
        // nil; main thread.
        let ptr: Id_ = unsafe { send(raw, sel!(c"initWithFrame:"), (frame,)) };
        // SAFETY: nil or +1.
        let view = unsafe { Id::<DesenView>::from_owned(ptr.cast()) }
            .ok_or(Error::Nil("-[DesenView initWithFrame:]"))?;
        // SAFETY: the view is live; main thread. Until the state is written
        // below, a callback finds no state and does nothing.
        let layer = unsafe { quartz::host_layer(view.as_object())? };
        let boxed =
            Box::into_raw(Box::new(ViewState { layer: Some(layer), view: view.as_object(), ..state }));
        // SAFETY: `offset` is the pointer-sized `desenState` ivar of our
        // class; the instance is live and nothing else has written it.
        unsafe { view.as_object().cast::<u8>().offset(offset).cast::<*mut ViewState>().write(boxed) };
        Ok(view)
    }

    /// Runs `f` with the view's state.
    pub fn with_state<R>(&self, f: impl FnOnce(&ViewState) -> R) -> Option<R> {
        state_of(self.as_object()).map(f)
    }

    /// The hosted layer.
    pub fn layer(&self) -> *mut Object {
        self.with_state(ViewState::layer).unwrap_or_else(nil)
    }

    /// Makes the view `window`'s content view, first responder and
    /// delegate, and starts its display link (paused) and timer.
    pub fn attach(&self, window: &NSWindow) -> Result<(), Error> {
        window.set_content_view(self.as_object());
        window.set_delegate(self.as_object());
        let this = self.as_object();
        let view_cls = ClassRef::get(c"NSView")?;
        if !view_cls.instances_respond_to(sel!(c"displayLinkWithTarget:selector:")) {
            return Err(Error::Unavailable("-[NSView displayLinkWithTarget:selector:] (macOS 14)"));
        }
        // SAFETY: `-displayLinkWithTarget:selector:` takes (id, SEL) and
        // returns a +0 CADisplayLink that retains the target until
        // invalidated; `-setPaused:` takes BOOL; `-addToRunLoop:forMode:`
        // takes (NSRunLoop *, NSRunLoopMode). Our `desenFrame:` takes one
        // object.
        let link = unsafe {
            let link: Id_ =
                send(this, sel!(c"displayLinkWithTarget:selector:"), (this, sel!(c"desenFrame:")));
            let link = Id::retain(link).ok_or(Error::Nil("-[NSView displayLinkWithTarget:selector:]"))?;
            send::<_, ()>(link.as_ptr(), sel!(c"setPaused:"), (to_bool(true),));
            let main = NSRunLoop::main()?;
            send::<_, ()>(
                link.as_ptr(),
                sel!(c"addToRunLoop:forMode:"),
                (main.as_object(), super::ffi::NSRunLoopCommonModes),
            );
            link
        };
        // SAFETY: the view is live and `desenTimer:` takes one object.
        let timer = unsafe { NSTimer::repeating(TIMER_INTERVAL_S, this, sel!(c"desenTimer:"))? };
        timer.set_fire_date(&*NSDate::distant_future()?);
        NSRunLoop::main()?.add_common(&timer);
        // SAFETY: the view's `desenSettingsChanged:` and
        // `desenWillTerminate:` take one object; the view stops observing
        // when its window closes and in `dealloc`.
        unsafe {
            settings::observe(this);
            settings::observe_termination(this);
        }
        self.with_state(|s| {
            *s.link.borrow_mut() = Some(link);
            *s.timer.borrow_mut() = Some(timer);
        });
        Ok(())
    }

    /// Reads the environment, launches with `seed` and runs the first tick
    /// at once, so the window never shows an empty layer, then arms the
    /// next one. Launch comes just before the window is shown; `focused`
    /// is whether the window will be key then. Returns whether the session
    /// launched (an empty window does not).
    pub fn launch(&self, window: &NSWindow, seed: u64, focused: bool) -> bool {
        let this = self.as_object();
        let Some(readings) = read_environment(this, window, focused) else { return false };
        let launched = self
            .with_state(|s| {
                let now = s.now();
                s.with_session(|session| {
                    session.set_settings(now, settings::platform_settings());
                    session.set_readings(now, readings);
                    session.set_cursors(cursors::launch_cursors(s.macos15));
                    session.launch(now, seed)
                })
            })
            .flatten()
            .unwrap_or(false);
        if launched {
            self.with_state(|s| {
                tick_now(s);
                schedule(s);
            });
        }
        launched
    }

    /// Sends an input as an event handler does.
    pub fn send_input(&self, kind: InputKind) {
        self.with_state(|s| {
            s.deliver(Pending::Input(kind));
            after_messages(s);
        });
    }

    /// Whether the view still has a display link, a timer and an engine.
    pub fn alive_parts(&self) -> (bool, bool, bool) {
        self.with_state(|s| {
            let engine = s.session.try_borrow().map(|slot| slot.is_some()).unwrap_or(true);
            (s.link.borrow().is_some(), s.timer.borrow().is_some(), engine)
        })
        .unwrap_or((false, false, false))
    }

    /// Presents the last frame again as a frame with `damage`, for
    /// measuring: how long until the present returned, and until Core
    /// Animation had also committed it. The layer keeps showing the same
    /// frame.
    pub fn present_again(&self, damage: &[PixelRect]) -> Option<(f64, f64)> {
        self.with_state(|s| {
            let started = std::time::Instant::now();
            let prepared = s.with_session(|session| {
                s.presenter.borrow_mut().prepare(session.pixels(), session.frame_size(), damage)
            })?;
            show_buffer(s, prepared.ok()?, s.with_session(|session| session.frame_density())?);
            let presented = started.elapsed().as_secs_f64() * 1000.0;
            quartz::flush();
            Some((presented, started.elapsed().as_secs_f64() * 1000.0))
        })
        .flatten()
    }

    /// Whether the display link is paused; `None` without one.
    pub fn link_paused(&self) -> Option<bool> {
        let link = self.with_state(|s| s.link.borrow().clone()).flatten()?;
        // SAFETY: `-isPaused` returns BOOL.
        Some(bool_of(unsafe { send::<_, BOOL>(link.as_ptr(), sel!(c"isPaused"), ()) }))
    }
}

/// The environment of the view's window (09 §4.5) as it will be once
/// shown: launch comes just before the window is shown, so the app is not
/// suspended, and the window is focused when it will be key (`focused`).
/// The unshown window is neither key nor visible; its key and occlusion
/// notifications tell of later changes.
fn read_environment(this: Id_, window: &NSWindow, focused: bool) -> Option<Readings> {
    let mt = MainThread::get().ok()?;
    let app = NSApplication::shared(mt).ok()?;
    let (reduced_motion, reduced_transparency, contrast) = appkit::accessibility();
    Some(Readings {
        viewport: viewport_of(this),
        density: window.backing_scale(),
        // SAFETY: `this` is a live view; main thread.
        color_scheme: unsafe { appkit::color_scheme_of(this) },
        locale: current_locale().and_then(|codes| codes.tag()).unwrap_or_else(|| "en".into()),
        direction: app.layout_direction(),
        time_zone: time_zone_name().unwrap_or_else(|| "UTC".into()),
        reduced_motion,
        reduced_transparency,
        contrast,
        window_focused: focused,
        fullscreen: window.is_full_screen(),
        suspended: false,
    })
}

/// The view's size and safe area in points.
fn viewport_of(this: Id_) -> Viewport {
    // SAFETY: `this` is a live view; main thread.
    let (bounds, insets) = unsafe { (appkit::view_bounds(this), appkit::view_safe_area(this)) };
    Viewport {
        width: bounds.size.width,
        height: bounds.size.height,
        safe_area: Insets { top: insets.top, right: insets.right, bottom: insets.bottom, left: insets.left },
    }
}

/// Delivers what was queued and plans the next tick.
pub(super) fn after_messages(state: &ViewState) {
    state.drain();
    schedule(state);
}

/// Runs a tick now and shows its frame. The borrow of the session ends
/// before anything reaches Quartz.
fn tick_now(state: &ViewState) {
    take_store_replies(state);
    take_save_replies(state);
    take_http_replies(state);
    state.drain();
    let now = state.now();
    let Some((ticked, buffer, problems)) = state.with_session(|session| {
        let ticked = session.tick(now);
        // The damage goes into a buffer now, while the pixels are at hand;
        // Quartz sees it once the session is free.
        let buffer =
            ticked.frame.as_ref().filter(|f| !f.damage.is_empty()).map(|f| {
                state.presenter.borrow_mut().prepare(session.pixels(), session.frame_size(), &f.damage)
            });
        (ticked, buffer, session.take_problems())
    }) else {
        return;
    };
    for problem in problems {
        report(&problem.0);
    }
    report_diagnostics(&ticked.diagnostics);
    if let Some(trace) = &state.trace {
        trace.results.borrow_mut().extend(ticked.inputs.iter().copied());
        trace.ticks.borrow_mut().push((now, ticked.schedule.due));
        let messages = trace.sent.borrow().len() + trace.readings.borrow().len();
        trace.messages_at_tick.borrow_mut().push(messages);
        if let Some(f) = &ticked.frame {
            trace.frames.borrow_mut().push(FrameRecord {
                t: now,
                width: f.width,
                height: f.height,
                damage: f.damage.clone(),
                density: ticked.density,
            });
        }
    }
    match buffer {
        Some(Ok(index)) => show_buffer(state, index, ticked.density),
        Some(Err(e)) => report(&format!("cannot show the frame: {e}")),
        None => {}
    }
    apply_requests(state, ticked.requests);
}

/// Shows a prepared buffer in the layer. No borrow is held across Quartz.
fn show_buffer(state: &ViewState, index: usize, density: f64) {
    let (Some(layer), Some(surface)) = (&state.layer, state.presenter.borrow_mut().take_shown(index)) else {
        return;
    };
    // SAFETY: the layer is the view's own, retained by the state; the
    // surface is retained for the call.
    if let Err(e) = unsafe { surface::show(layer.as_ptr(), &surface, density) } {
        report(&format!("cannot show the frame: {e}"));
    }
}

/// Carries out the tick's requests, in order (09 §5.2); stored values are
/// already written.
fn apply_requests(state: &ViewState, requests: Vec<ShellRequest>) {
    for request in requests {
        if let Some(trace) = &state.trace {
            trace.requests.borrow_mut().push(request.clone());
        }
        match request {
            ShellRequest::TextInput(session) => {
                let applied = state.text.borrow_mut().apply(&session);
                text::applied(state, applied);
                secure_input_follows(state);
            }
            ShellRequest::ClipboardWrite { text } => {
                if !state.pasteboard.as_ref().is_some_and(|p| p.write_text(&text)) {
                    report("cannot write to the clipboard");
                }
            }
            ShellRequest::OpenUrl { url } => {
                if let Err(error) = super::url::open(&url) {
                    report(&format!("cannot open URL: {error}"));
                }
            }
            ShellRequest::Cursor { kind, image } => show_cursor(state, kind, image.as_ref()),
            // A touch callout (`kind`) is a menu on the Mac; the anchor
            // is for callouts.
            ShellRequest::EditMenu { position, commands, .. } => edit::request(state, position, commands),
            ShellRequest::EditMenuClose => edit::close(state),
            ShellRequest::FileOpen { id, multiple, accept } => {
                open_files(state, id, false, multiple, &accept)
            }
            ShellRequest::DirectoryOpen { id } => open_files(state, id, true, false, &[]),
            ShellRequest::FileSave { id, name, content, url } => file_save(state, id, &name, content, url),
            ShellRequest::RequestCancel { id } => cancel_save(state, id),
            ShellRequest::Store { id, operation, store, prefix, revision, label, files } => {
                file_store(
                    state,
                    StoreJob { id, operation, token: store, path: None, prefix, revision, label, files },
                );
            }
            ShellRequest::Http(request) => state.http.borrow_mut().send(request),
            ShellRequest::HttpCancel { id } => state.http.borrow_mut().cancel(id),
            _ => {}
        }
    }
}

fn take_http_replies(state: &ViewState) {
    let responses = state.http.borrow_mut().take();
    for response in responses {
        state.deliver(Pending::Response(response));
    }
}

fn save_error(state: &ViewState, id: u64, kind: DataErrorKind, message: String) {
    state.save_destinations.borrow_mut().remove(&id);
    state.deliver(Pending::Data(DataReply { request: id, part: DataPart::Error { kind, message } }));
}

fn file_save(state: &ViewState, id: u64, name: &str, content: Option<Vec<u8>>, url: Option<String>) {
    if content.is_some() == url.is_some() {
        save_error(state, id, DataErrorKind::Network, "file save requires one source".into());
        return;
    }
    if url.as_ref().is_some_and(|url| !super::http::https_download(url)) {
        save_error(state, id, DataErrorKind::Denied, "file downloads require HTTPS".into());
        return;
    }
    if state.picking.replace(true) {
        save_error(state, id, DataErrorKind::Denied, "a location picker is already open".into());
        return;
    }
    state.save_destinations.borrow_mut().insert(id, None);
    state.save_picker.set(Some(id));
    // The panel's nested run loop may cancel the request or deliver inputs.
    // No session or RefCell borrow crosses this AppKit call.
    let selected = picker::save(name);
    state.save_picker.set(None);
    state.picking.set(false);
    if !state.save_destinations.borrow().contains_key(&id) {
        return;
    }
    let path = match selected {
        Ok(Some(path)) => path,
        Ok(None) => {
            state.save_destinations.borrow_mut().remove(&id);
            state.deliver(Pending::Data(DataReply { request: id, part: DataPart::Cancelled }));
            return;
        }
        Err(error) => {
            save_error(state, id, DataErrorKind::Denied, error.to_string());
            return;
        }
    };
    state.save_destinations.borrow_mut().insert(id, Some(path.clone()));
    if let Some(bytes) = content {
        let result = state.file_saves.borrow_mut().submit(id, path, SaveSource::Bytes(bytes));
        if let Err(message) = result {
            save_error(state, id, DataErrorKind::Network, message);
        }
    } else if let Some(url) = url {
        state.downloads.borrow_mut().download(id, url);
    }
}

fn cancel_save(state: &ViewState, id: u64) {
    state.save_destinations.borrow_mut().remove(&id);
    state.downloads.borrow_mut().cancel(id);
    state.file_saves.borrow_mut().cancel(id);
    if state.save_picker.get() == Some(id)
        && let Err(error) = picker::cancel_save()
    {
        report(&format!("cannot cancel the save panel: {error}"));
    }
}

fn take_save_replies(state: &ViewState) {
    use super::http::DownloadPart;
    let downloads = state.downloads.borrow_mut().take_downloads();
    for reply in downloads {
        let id = reply.request;
        match reply.part {
            DownloadPart::Progress(progress) => {
                if state.save_destinations.borrow().contains_key(&id) {
                    state.deliver(Pending::Data(DataReply {
                        request: id,
                        part: DataPart::Update {
                            value: ReplyValue::Record(vec![(
                                "progress".into(),
                                ReplyValue::Number(progress),
                            )]),
                        },
                    }));
                }
            }
            DownloadPart::File(path) => {
                let source = SaveSource::Temporary(path);
                let destination = state.save_destinations.borrow().get(&id).cloned().flatten();
                if let Some(destination) = destination {
                    let result = state.file_saves.borrow_mut().submit(id, destination, source);
                    if let Err(message) = result {
                        save_error(state, id, DataErrorKind::Network, message);
                    }
                }
            }
            DownloadPart::Error(reason) => {
                if state.save_destinations.borrow().contains_key(&id) {
                    save_error(
                        state,
                        id,
                        DataErrorKind::Network,
                        format!("file download failed: {reason:?}"),
                    );
                }
            }
        }
    }
    let replies = state.file_saves.borrow_mut().take();
    for reply in replies {
        if state.save_destinations.borrow_mut().remove(&reply.request).is_some() {
            state.deliver(Pending::Data(reply));
        }
    }
}

fn file_store(state: &ViewState, mut job: StoreJob) {
    use desen_frame::StoreOperation;
    if matches!(job.operation, StoreOperation::Create | StoreOperation::Open | StoreOperation::Export) {
        if state.picking.replace(true) {
            state.deliver(Pending::Data(DataReply {
                request: job.id,
                part: DataPart::Error {
                    kind: DataErrorKind::Denied,
                    message: "a location picker is already open".into(),
                },
            }));
            return;
        }
        let selected = if job.operation == StoreOperation::Export {
            picker::save("file-store.zip")
        } else {
            picker::open(true, false, &[]).map(|paths| paths.and_then(|paths| paths.into_iter().next()))
        };
        state.picking.set(false);
        match selected {
            Ok(Some(path)) => job.path = Some(path),
            result => {
                let part = match result {
                    Ok(None) => DataPart::Cancelled,
                    Err(error) => {
                        DataPart::Error { kind: DataErrorKind::Unsupported, message: error.to_string() }
                    }
                    Ok(Some(_)) => unreachable!(),
                };
                state.deliver(Pending::Data(DataReply { request: job.id, part }));
                return;
            }
        }
    }
    let id = job.id;
    if let Err(message) = state.file_stores.borrow_mut().submit(job) {
        state.deliver(Pending::Data(DataReply {
            request: id,
            part: DataPart::Error { kind: DataErrorKind::Unsupported, message },
        }));
    }
}

fn take_store_replies(state: &ViewState) {
    let replies = state.file_stores.borrow_mut().take();
    fn references(value: &mut ReplyValue, files: &mut Files) {
        match value {
            ReplyValue::File(file) => *file = files.content(file),
            ReplyValue::Record(fields) => fields.iter_mut().for_each(|(_, value)| references(value, files)),
            ReplyValue::List(items) => items.iter_mut().for_each(|value| references(value, files)),
            _ => {}
        }
    }
    for mut reply in replies {
        if let DataPart::End { value } = &mut reply.part {
            references(value, &mut state.files.borrow_mut());
        }
        state.deliver(Pending::Data(reply));
    }
}

/// Opens one panel after the tick released the session. Its modal loop
/// may reenter the view, so the busy flag never keeps a RefCell borrowed.
fn open_files(state: &ViewState, id: u64, directory: bool, multiple: bool, accept: &[String]) {
    let fail = |kind, message| DataPart::Error { kind, message };
    if state.picking.replace(true) {
        state.deliver(Pending::Data(DataReply {
            request: id,
            part: fail(DataErrorKind::Denied, "a file picker is already open".into()),
        }));
        return;
    }
    let selected = picker::open(directory, multiple, accept);
    state.picking.set(false);
    let part = match selected {
        Ok(None) => DataPart::Cancelled,
        Err(error) => fail(DataErrorKind::Unsupported, error.to_string()),
        Ok(Some(paths)) if directory => {
            let records = paths
                .first()
                .ok_or_else(|| crate::runtime::Problem("no directory was selected".into()))
                .and_then(|root| Directory::open(root))
                .and_then(|directory| {
                    let paths = directory.paths()?;
                    // MIME queries send Objective-C messages while the
                    // file registry is free of borrows.
                    let typed = paths
                        .into_iter()
                        .map(|(relative, path)| {
                            let mime = super::pasteboard::mime_type(&path);
                            (relative, path, mime)
                        })
                        .collect::<Vec<_>>();
                    state.files.borrow_mut().directory_records(&directory, &typed)
                });
            match records {
                Ok(records) => DataPart::End {
                    value: ReplyValue::Record(
                        records.into_iter().map(|(path, file)| (path, ReplyValue::File(file))).collect(),
                    ),
                },
                Err(error) => fail(DataErrorKind::Network, error.0),
            }
        }
        Ok(Some(paths)) => {
            let typed = paths
                .into_iter()
                .map(|path| {
                    let mime = super::pasteboard::mime_type(&path);
                    (path, mime)
                })
                .collect::<Vec<_>>();
            let records = {
                let mut files = state.files.borrow_mut();
                typed
                    .into_iter()
                    .map(|(path, mime)| files.record(&path, mime).map(ReplyValue::File))
                    .collect::<Result<Vec<_>, _>>()
            };
            match records {
                Ok(records) => DataPart::End { value: ReplyValue::List(records) },
                Err(error) => fail(DataErrorKind::Network, error.0),
            }
        }
    };
    state.deliver(Pending::Data(DataReply { request: id, part }));
    after_messages(state);
}

/// Shows the cursor the core asks for (09 §5.8): AppKit's own, the core's
/// image, or the arrow. It is set at once while the pointer is over the
/// view of the key window; otherwise `cursorUpdate:` sets it when the
/// pointer comes in.
fn show_cursor(state: &ViewState, kind: Cursor, image: Option<&CursorBitmap>) {
    let shown = cursors::shown(kind, image.is_some(), state.macos15);
    let made = match (shown, image) {
        (Shown::Image, Some(image)) => {
            let density = state.with_session(|s| s.environment().map(|e| e.density)).flatten().unwrap_or(1.0);
            cursor::image_cursor(image, density)
        }
        (Shown::Native(native), _) => cursor::native_cursor(native),
        (Shown::Image | Shown::Arrow, _) => cursor::native_cursor(Native::Arrow),
    };
    let made = match made {
        Ok(made) => made,
        Err(e) => {
            report(&format!("cannot make the {kind:?} cursor: {e}"));
            return;
        }
    };
    if let Some(trace) = &state.trace {
        trace.cursors.borrow_mut().push((kind, shown));
    }
    let inside = {
        let mut pointer = state.cursor.borrow_mut();
        pointer.current = Some(made.clone());
        pointer.inside
    };
    // SAFETY: the state's view is live; main thread.
    let key = unsafe { appkit::view_window(state.view) }.is_some_and(|w| w.is_key());
    if inside && key {
        cursor::set(&made);
    }
}

/// Secure event input is on while a secure input has focus in the key
/// window.
fn secure_input_follows(state: &ViewState) {
    // SAFETY: the state's view is live; main thread.
    let key = unsafe { appkit::view_window(state.view) }.is_some_and(|w| w.is_key());
    let secure = state.text.borrow().secure();
    text::secure_input(state, secure && key);
}

/// Arms the display link or the timer for the next owed tick (07 §2.3).
fn schedule(state: &ViewState) {
    let now = state.now();
    let Some(mut wake) = state.with_session(|s| s.wake(now)) else {
        // Borrowed further up the stack: that caller schedules; closed:
        // nothing ticks any more.
        return;
    };
    if state.file_stores.borrow().pending()
        || state.file_saves.borrow().pending()
        || state.downloads.borrow().pending()
        || state.http.borrow().pending()
    {
        let poll = now + 8.0;
        wake = match wake {
            Wake::Idle => Wake::At(poll),
            Wake::At(due) => Wake::At(due.min(poll)),
            other => other,
        };
    }
    let link = state.link.borrow().clone();
    let timer = state.timer.borrow().clone();
    if let Some(link) = link {
        // SAFETY: `-setPaused:` takes BOOL.
        unsafe { send::<_, ()>(link.as_ptr(), sel!(c"setPaused:"), (to_bool(wake != Wake::Vsync),)) };
    }
    if let Some(timer) = timer {
        let date = match wake {
            Wake::At(t) => NSDate::from_now(((t - now) / 1000.0).max(0.0)),
            Wake::Vsync | Wake::Idle => NSDate::distant_future(),
        };
        match date {
            Ok(date) => timer.set_fire_date(&date),
            Err(e) => report(&format!("cannot arm the tick timer: {e}")),
        }
    }
}

/// Ticks when the planner says so: at a vsync that a tick is owed at, or
/// from the timer for a message while the app is suspended (otherwise the
/// timer only restarts the display link).
fn tick_if_owed(state: &ViewState, vsync: bool) {
    take_store_replies(state);
    take_save_replies(state);
    take_http_replies(state);
    let now = state.now();
    if state.with_session(|s| s.ticks(now, vsync)) == Some(true) {
        tick_now(state);
    }
    schedule(state);
}

fn record(state: &ViewState, callback: Callback) {
    if let Some(trace) = &state.trace {
        trace.callbacks.borrow_mut().push((callback, MainThread::get().is_ok()));
    }
}

extern "C" fn yes(_this: Id_, _cmd: Sel) -> BOOL {
    YES
}

/// A mouse event handler: the event's fields, the tracker, the inputs.
fn mouse(this: Id_, event: Id_, kind: MouseKind, cmd: Sel) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        // SAFETY: AppKit passes a live NSEvent for the handler's duration.
        let Some(event) = (unsafe { NSEvent::from_ptr(event) }) else { return };
        // SAFETY: `this` is a live view; main thread.
        let Some(window) = (unsafe { appkit::view_window(this) }) else { return };
        // SAFETY: as above.
        let (position, bounds) = unsafe { (event.location_in(this, &window), appkit::view_bounds(this)) };
        let inside = position.x >= 0.0
            && position.y >= 0.0
            && position.x < bounds.size.width
            && position.y < bounds.size.height;
        let button_event = matches!(kind, MouseKind::Down | MouseKind::Up);
        let tracking = matches!(kind, MouseKind::Entered | MouseKind::Exited);
        let fields = MouseFields {
            kind,
            button: if button_event { handler(cmd).button(event.button_number()) } else { 0 },
            position: Point { x: position.x as f32, y: position.y as f32 },
            inside,
            modifier_flags: event.modifier_flags(),
            pressure: if button_event || kind == MouseKind::Dragged { event.pressure() } else { 0.0 },
            pen: !tracking && event.is_tablet_point(),
        };
        let inputs = state.pointer.borrow_mut().mouse(&fields);
        state.cursor.borrow_mut().inside = match kind {
            MouseKind::Entered => true,
            MouseKind::Exited => false,
            _ => inside,
        };
        for input in inputs {
            state.deliver(Pending::Input(InputKind::Pointer(input)));
        }
        after_messages(state);
    })
}

/// The handler family a mouse handler's selector belongs to.
fn handler(cmd: Sel) -> ButtonHandler {
    if cmd == sel!(c"mouseDown:") || cmd == sel!(c"mouseUp:") {
        ButtonHandler::Left
    } else if cmd == sel!(c"rightMouseDown:") || cmd == sel!(c"rightMouseUp:") {
        ButtonHandler::Right
    } else {
        ButtonHandler::Other
    }
}

extern "C" fn mouse_down(this: Id_, _cmd: Sel, event: Id_) {
    mouse(this, event, MouseKind::Down, _cmd);
}

extern "C" fn mouse_up(this: Id_, _cmd: Sel, event: Id_) {
    mouse(this, event, MouseKind::Up, _cmd);
}

extern "C" fn mouse_dragged(this: Id_, _cmd: Sel, event: Id_) {
    mouse(this, event, MouseKind::Dragged, _cmd);
}

extern "C" fn mouse_moved(this: Id_, _cmd: Sel, event: Id_) {
    mouse(this, event, MouseKind::Moved, _cmd);
}

extern "C" fn mouse_entered(this: Id_, _cmd: Sel, event: Id_) {
    mouse(this, event, MouseKind::Entered, _cmd);
}

extern "C" fn mouse_exited(this: Id_, _cmd: Sel, event: Id_) {
    mouse(this, event, MouseKind::Exited, _cmd);
}

extern "C" fn scroll_wheel(this: Id_, _cmd: Sel, event: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        // SAFETY: AppKit passes a live NSEvent for the handler's duration.
        let Some(event) = (unsafe { NSEvent::from_ptr(event) }) else { return };
        // SAFETY: `this` is a live view; main thread.
        let Some(window) = (unsafe { appkit::view_window(this) }) else { return };
        // SAFETY: as above.
        let position = unsafe { event.location_in(this, &window) };
        let fields = ScrollFields {
            position: Point { x: position.x as f32, y: position.y as f32 },
            delta: event.scrolling_delta(),
            precise: event.has_precise_deltas(),
            phase: event.phase(),
            momentum_phase: event.momentum_phase(),
            modifier_flags: event.modifier_flags(),
        };
        let input = state.wheel.borrow_mut().wheel(&fields);
        if let Some(input) = input {
            state.deliver(Pending::Input(InputKind::Wheel(input)));
        }
        after_messages(state);
    })
}

extern "C" fn magnify_with_event(this: Id_, _cmd: Sel, event: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        // SAFETY: AppKit passes a live NSEvent for the handler's duration.
        let Some(event) = (unsafe { NSEvent::from_ptr(event) }) else { return };
        // SAFETY: `this` is a live view; main thread.
        let Some(window) = (unsafe { appkit::view_window(this) }) else { return };
        // SAFETY: as above.
        let position = unsafe { event.location_in(this, &window) };
        let fields = MagnifyFields {
            position: Point { x: position.x as f32, y: position.y as f32 },
            magnification: event.magnification(),
            phase: event.phase(),
        };
        let gesture = state.magnify.borrow_mut().magnify(&fields);
        if let Some(gesture) = gesture {
            state.deliver(Pending::Input(InputKind::Gesture(gesture)));
        }
        after_messages(state);
    })
}

/// The pointer came over the view: it shows the core's cursor.
extern "C" fn cursor_update(this: Id_, _cmd: Sel, event: Id_) {
    autoreleasepool(|| {
        let current = state_of(this).and_then(ViewState::cursor);
        match current {
            Some(current) => cursor::set(&current),
            None => {
                if let Ok(superclass) = ClassRef::get(c"NSView") {
                    // SAFETY: `-[NSView cursorUpdate:]` takes an NSEvent;
                    // NSView is our direct superclass.
                    unsafe { send_super::<_, ()>(this, superclass, sel!(c"cursorUpdate:"), (event,)) }
                }
            }
        }
    })
}

/// Installs the view's hover and cursor tracking areas. InVisibleRect
/// keeps both aligned with the view without replacing them on each resize.
extern "C" fn update_tracking_areas(this: Id_, _cmd: Sel) {
    autoreleasepool(|| {
        let state = state_of(this);
        let missing = state.is_some_and(|s| s.follows_pointer && s.tracking.borrow().is_none());
        if let Some(state) = state
            && missing
            && let Ok(cls) = ClassRef::get(c"NSTrackingArea")
        {
            // SAFETY: `-initWithRect:options:owner:userInfo:` takes (NSRect,
            // NSTrackingAreaOptions, id, NSDictionary nullable) and returns
            // +1; with InVisibleRect the rect is ignored and follows the
            // view. `-addTrackingArea:` takes it (retained by the view).
            let make = |options| {
                // SAFETY: the initializer signature and ownership are as above.
                unsafe {
                    let raw: Id_ = send(cls.as_object(), sel!(c"alloc"), ());
                    let area: Id_ = send(
                        raw,
                        sel!(c"initWithRect:options:owner:userInfo:"),
                        (NSRect::default(), options, this, nil()),
                    );
                    Id::from_owned(area)
                }
            };
            if let (Some(hover), Some(cursor)) = (make(HOVER_TRACKING_OPTIONS), make(CURSOR_TRACKING_OPTIONS))
            {
                for area in [&hover, &cursor] {
                    // SAFETY: the view and both tracking areas are live.
                    unsafe { send::<_, ()>(this, sel!(c"addTrackingArea:"), (area.as_ptr(),)) };
                }
                *state.tracking.borrow_mut() = Some((hover, cursor));
            }
        }
        if let Ok(superclass) = ClassRef::get(c"NSView") {
            // SAFETY: `-[NSView updateTrackingAreas]` takes nothing; NSView
            // is our direct superclass.
            unsafe { send_super::<_, ()>(this, superclass, sel!(c"updateTrackingAreas"), ()) }
        }
    })
}

/// A new size: the viewport goes to the core and the frame at that size
/// is made at once, so a live resize commits it in the same Core Animation
/// transaction and nothing is shown stretched.
extern "C" fn set_frame_size(this: Id_, _cmd: Sel, size: NSSize) {
    if let Ok(superclass) = ClassRef::get(c"NSView") {
        // SAFETY: `-[NSView setFrameSize:]` takes NSSize; NSView is our
        // direct superclass.
        unsafe { send_super::<_, ()>(this, superclass, sel!(c"setFrameSize:"), (size,)) }
    }
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        let viewport = viewport_of(this);
        state.update_readings(|r| r.viewport = viewport);
        if state.with_session(|s| s.launched()) == Some(true) {
            tick_now(state);
        }
        schedule(state);
    })
}

extern "C" fn backing_changed(this: Id_, _cmd: Sel) {
    if let Ok(superclass) = ClassRef::get(c"NSView") {
        // SAFETY: `-[NSView viewDidChangeBackingProperties]` takes nothing.
        unsafe { send_super::<_, ()>(this, superclass, sel!(c"viewDidChangeBackingProperties"), ()) }
    }
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        // SAFETY: `this` is a live view; main thread.
        let Some(window) = (unsafe { appkit::view_window(this) }) else { return };
        let density = window.backing_scale();
        // The flip of a hosted layer can change with its window.
        if let Some(layer) = &state.layer {
            // SAFETY: the layer is the view's own, retained by the state.
            unsafe { quartz::orient(layer.as_ptr()) };
        }
        state.update_readings(|r| r.density = density);
        after_messages(state);
    })
}

extern "C" fn desen_frame(this: Id_, _cmd: Sel, _link: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        record(state, Callback::DisplayLink);
        tick_if_owed(state, true);
    })
}

extern "C" fn desen_timer(this: Id_, _cmd: Sel, _timer: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        record(state, Callback::Timer);
        tick_if_owed(state, false);
    })
}

extern "C" fn window_will_close(this: Id_, _cmd: Sel, _notification: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        // The link and the timer retain the view: invalidating them lets
        // it go. Then the engine goes.
        let link = state.link.borrow_mut().take();
        let timer = state.timer.borrow_mut().take();
        if let Some(link) = link {
            // SAFETY: `-[CADisplayLink invalidate]` takes nothing.
            unsafe { send::<_, ()>(link.as_ptr(), sel!(c"invalidate"), ()) };
        }
        if let Some(timer) = timer {
            timer.invalidate();
        }
        text::secure_input(state, false);
        edit::close(state);
        // SAFETY: `this` is live.
        unsafe { settings::stop_observing(this) };
        let session = state.session.try_borrow_mut().ok().and_then(|mut slot| slot.take());
        drop(session);
        state.pending.borrow_mut().clear();
        // The window was the app's only one: `run` returns and the app
        // exits.
        if let Ok(mt) = MainThread::get()
            && let Ok(app) = NSApplication::shared(mt)
        {
            app.stop_and_wake();
        }
    })
}

/// A setting or the locale, the time zone, the accessibility options
/// changed, or the app became active (and the user may have changed a
/// setting macOS tells nothing of): everything the view reads outside its
/// window is read again, and what changed goes to the core (09 §4.5).
extern "C" fn settings_changed(this: Id_, _cmd: Sel, _notification: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        settings::reset_time_zone();
        let Ok(mt) = MainThread::get() else { return };
        let Ok(app) = NSApplication::shared(mt) else { return };
        let (reduced_motion, reduced_transparency, contrast) = appkit::accessibility();
        let locale = current_locale().and_then(|codes| codes.tag());
        let time_zone = time_zone_name();
        let direction = app.layout_direction();
        state.update_readings(|r| {
            if let Some(locale) = locale {
                r.locale = locale;
            }
            if let Some(time_zone) = time_zone {
                r.time_zone = time_zone;
            }
            r.direction = direction;
            r.reduced_motion = reduced_motion;
            r.reduced_transparency = reduced_transparency;
            r.contrast = contrast;
        });
        state.deliver(Pending::Settings(settings::platform_settings()));
        after_messages(state);
    })
}

/// The app is about to end, with `exit`: every stored value still queued
/// goes to disk now (04 §3.4), since no destructor runs.
extern "C" fn will_terminate(this: Id_, _cmd: Sel, _notification: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        let Some((flushed, problems)) = state.with_session(|s| (s.flush_storage(), s.take_problems())) else {
            return;
        };
        for problem in problems {
            report(&problem.0);
        }
        // A smoke run checks that its writer thread was flushed.
        if flushed && state.trace.is_some() {
            report("smoke: quit: the stored values are on disk");
        }
    })
}

/// Light or dark changed for the view.
extern "C" fn appearance_changed(this: Id_, _cmd: Sel) {
    if let Ok(superclass) = ClassRef::get(c"NSView") {
        // SAFETY: `-[NSView viewDidChangeEffectiveAppearance]` takes
        // nothing; NSView is our direct superclass.
        unsafe { send_super::<_, ()>(this, superclass, sel!(c"viewDidChangeEffectiveAppearance"), ()) }
    }
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        // SAFETY: `this` is a live view; main thread.
        let scheme = unsafe { appkit::color_scheme_of(this) };
        state.update_readings(|r| r.color_scheme = scheme);
        after_messages(state);
    })
}

extern "C" fn window_did_become_key(this: Id_, _cmd: Sel, _notification: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        secure_input_follows(state);
        state.update_readings(|r| r.window_focused = true);
        after_messages(state);
    })
}

/// The window lost key status: a held press is cancelled (the core also
/// ends captures when the window loses focus, 06 §5.11 item 2).
extern "C" fn window_did_resign_key(this: Id_, _cmd: Sel, _notification: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        // The core lets go of every held key (06 §5.11 item 2); their
        // releases, if they come, belong to no sent press.
        state.keys.borrow_mut().clear();
        text::secure_input(state, false);
        let cancel = state.pointer.borrow_mut().resign_key();
        if let Some(cancel) = cancel {
            state.deliver(Pending::Input(InputKind::Pointer(cancel)));
        }
        state.update_readings(|r| r.window_focused = false);
        after_messages(state);
    })
}

extern "C" fn window_full_screen_changed(this: Id_, _cmd: Sel, _notification: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        // SAFETY: `this` is a live view; main thread.
        let Some(window) = (unsafe { appkit::view_window(this) }) else { return };
        let fullscreen = window.is_full_screen();
        let viewport = viewport_of(this);
        state.update_readings(|r| {
            r.fullscreen = fullscreen;
            r.viewport = viewport;
        });
        after_messages(state);
    })
}

/// The window was minimized, ordered out, covered or moved to another
/// Space, or came back: a window that cannot be seen suspends the app
/// (09 §4.5 item 5), as a hidden page does in the web shell.
extern "C" fn window_occlusion_changed(this: Id_, _cmd: Sel, _notification: Id_) {
    autoreleasepool(|| {
        let Some(state) = state_of(this) else { return };
        // SAFETY: `this` is a live view; main thread.
        let Some(window) = (unsafe { appkit::view_window(this) }) else { return };
        let suspended = !window.shows_frames();
        state.update_readings(|r| r.suspended = suspended);
        after_messages(state);
    })
}

extern "C" fn dealloc(this: Id_, _cmd: Sel) {
    if let Some(Ok((_, offset))) = CLASS.get() {
        // SAFETY: as in `state_of`; this is the last message the instance
        // receives, so no other access to the box can follow.
        unsafe {
            let slot = this.cast::<u8>().offset(*offset).cast::<*mut ViewState>();
            let state = slot.read();
            slot.write(std::ptr::null_mut());
            if !state.is_null() {
                // Secure event input never outlives the view, and no
                // notification comes to it once it is gone.
                text::secure_input(&*state, false);
                settings::stop_observing(this);
                drop(Box::from_raw(state));
            }
        }
    }
    if let Ok(superclass) = ClassRef::get(c"NSView") {
        // SAFETY: `-[NSView dealloc]` takes nothing; NSView is our direct
        // superclass.
        unsafe { send_super::<_, ()>(this, superclass, sel!(c"dealloc"), ()) }
    }
}
