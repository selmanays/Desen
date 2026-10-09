//! `--smoke`: the app checks its own window and ends by itself.
//!
//! The run is an app that is never activated (its activation policy is
//! "prohibited": no Dock icon, no menu bar, no focus): its window comes to
//! the front without taking focus from the user. A timer walks a list of
//! steps; a step waits, passes or fails. A failure, or a step still
//! waiting [`DEADLINE_S`] after it started, reports on stderr and exits
//! with 1. The last step closes the window (or quits), and `main` then
//! checks that the view's state was freed. The checks expect the smoke
//! package, `app/tests/fixtures/smoke.desen`: an editor with a toolbar, a canvas, Pages
//! and Layers panels and a Properties panel of text inputs, which stores
//! what it makes.
//!
//! In order: the first frame is shown without activating the app; launch
//! carried the window's environment and the user's settings; the layer
//! shows the frame exactly and upright; the display link and the timer
//! follow the tick planner; a window that cannot be seen suspends the app;
//! the pointer clicks and drops a thing; text is typed into a field,
//! marked text composed and committed, and the field's text copied and
//! pasted; the cursor follows the pointer; a secondary click shows the
//! field's edit menu, and focus leaving the field closes it; the
//! environment follows the settings and the appearance; the pointer
//! captures; keys go down and up, ⌘ included; scroll events made the
//! system's way pan the canvas; presenting a frame is measured; a resize
//! shows the new size at once; the window closes (or the app quits).

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_void};
use std::rc::Rc;
use std::sync::OnceLock;

use desen_frame::{
    ClipboardCommand, EditCommand, GesturePhase, InputKind, KeyPhase, Modifiers, Os, Point, PointerInput,
    PointerPhase, PointerType, ShellKind, TextEvent, TextInputSession, TextRange, WheelInput, WheelSource,
    WheelUnit,
};

use super::appkit::{self, NSApplication, NSEvent, NSWindow};
use super::edit::MenuEvent;
use super::ffi::BOOL;
use super::foundation::{NSDate, NSRunLoop, NSString, NSTimer};
use super::objc::{
    ClassBuilder, ClassRef, Error, Id, MainThread, Message, NSPoint, Sel, autoreleasepool, ivar_offset,
    method, object_type, sel, send, send_super,
};
use super::objc::{NSRange, NSRect, bool_of};
use super::quartz;
use super::view::{Callback, DesenView, Trace};
use crate::args::SmokeEnd;
use crate::cursors::{Native, Shown};
use crate::events::{EVENT_FLAGS_CHANGED, EVENT_KEY_DOWN, EVENT_KEY_UP, FLAG_COMMAND};
use crate::keys::key_name;
use crate::runtime::clock::Clock;
use crate::runtime::report;
use desen_shell::host::ShellRequest;

object_type!(DesenSmoke);

const STATE_IVAR: &CStr = c"desenSmoke";
const STEP_INTERVAL_S: f64 = 0.016;
/// How long one step may wait. Steps take up to about 1.5 s; the margin
/// keeps a loaded machine from failing a run that works.
pub const DEADLINE_S: f64 = 15.0;

/// What a step says after one look.
enum Progress {
    /// Not yet; look again at the next step interval.
    Wait,
    Done,
}

type Step = fn(&Smoke) -> Result<Progress, String>;

/// The run being checked.
pub struct Smoke {
    app: Id<NSApplication>,
    window: Id<NSWindow>,
    view: Id<DesenView>,
    trace: Rc<Trace>,
    end: SmokeEnd,
    steps: Vec<(&'static str, Step)>,
    index: Cell<usize>,
    clock: RefCell<Clock>,
    /// When the current step started, epoch ms.
    since: Cell<f64>,
    /// A step's own progress, reset between steps.
    stage: Cell<u32>,
    mark: Cell<usize>,
    value: Cell<f64>,
    flag: Cell<bool>,
    /// A frame's bytes to compare with a later one.
    before: RefCell<Vec<u8>>,
    /// The step timer and the deadline timer, until the run ends.
    timers: RefCell<Option<(Id<NSTimer>, Id<NSTimer>)>>,
}

impl Smoke {
    fn now(&self) -> f64 {
        self.clock.borrow_mut().now()
    }

    fn step_name(&self) -> &'static str {
        self.steps.get(self.index.get()).map_or("end", |(name, _)| name)
    }

    fn stop_timers(&self) {
        if let Some((step, deadline)) = self.timers.borrow_mut().take() {
            step.invalidate();
            deadline.invalidate();
        }
    }

    /// Gives the next step its own [`DEADLINE_S`].
    fn restart_deadline(&self) {
        let date = match NSDate::from_now(DEADLINE_S) {
            Ok(date) => date,
            Err(e) => return report(&format!("smoke: cannot move the deadline: {e}")),
        };
        if let Some((_, deadline)) = &*self.timers.borrow() {
            deadline.set_fire_date(&date);
        }
    }
}

/// Places a smoke window at the top-left corner of the screen's visible
/// frame, where nothing else of the app's is.
pub fn place(window: &NSWindow) {
    if let Some(visible) = window.visible_screen_frame() {
        let frame = window.frame();
        let y = visible.origin.y + visible.size.height - frame.size.height;
        window.set_frame_origin(NSPoint { x: visible.origin.x, y: y.max(visible.origin.y) });
    }
}

static CLASS: OnceLock<Result<(ClassRef, isize), Error>> = OnceLock::new();

fn smoke_class() -> Result<(ClassRef, isize), Error> {
    CLASS.get_or_init(register).clone()
}

type Id_ = *mut super::ffi::Object;

fn register() -> Result<(ClassRef, isize), Error> {
    let mut builder = ClassBuilder::new(c"DesenSmoke", ClassRef::get(c"NSObject")?)?;
    builder.add_ivar::<*mut c_void>(STATE_IVAR)?;
    let methods = [
        method(c"desenSmokeStep:", smoke_step as extern "C" fn(Id_, Sel, Id_)),
        method(c"desenSmokeDeadline:", smoke_deadline as extern "C" fn(Id_, Sel, Id_)),
        method(c"dealloc", dealloc as extern "C" fn(Id_, Sel)),
    ];
    for m in &methods {
        // SAFETY: the timers send the two actions with one object argument;
        // `dealloc` is NSObject's signature.
        unsafe { builder.add_method(m)? };
    }
    let cls = builder.register();
    Ok((cls, ivar_offset(cls, STATE_IVAR)?))
}

/// The state behind a `DesenSmoke`; as for the view, only `dealloc` frees
/// it and all access is on the main thread.
fn state_of<'a>(this: Id_) -> Option<&'a Smoke> {
    let Some(Ok((_, offset))) = CLASS.get() else { return None };
    // SAFETY: `this` is a live instance of our class; `offset` is our
    // pointer-sized ivar; the slot is NULL or the box `start` leaked.
    unsafe { this.cast::<u8>().offset(*offset).cast::<*const Smoke>().read().as_ref() }
}

/// Starts the checks on a shown window. The returned object owns them; the
/// app keeps it until `run` returns.
pub fn start(
    _mt: MainThread,
    app: &NSApplication,
    window: &Id<NSWindow>,
    view: &Id<DesenView>,
    trace: Rc<Trace>,
    end: SmokeEnd,
) -> Result<Id<DesenSmoke>, Error> {
    let (cls, offset) = smoke_class()?;
    // SAFETY: `+new` returns +1 or nil.
    let object: Option<Id<DesenSmoke>> =
        unsafe { Id::from_owned(send::<_, Id_>(cls.as_object(), sel!(c"new"), ()).cast()) };
    let object = object.ok_or(Error::Nil("+[DesenSmoke new]"))?;
    // SAFETY: `app` is the live shared application.
    let app = unsafe { Id::retain(app.as_object().cast::<NSApplication>()) }.ok_or(Error::Nil("NSApp"))?;
    let mut clock = Clock::new();
    let since = clock.now();
    let smoke = Smoke {
        app,
        window: window.clone(),
        view: view.clone(),
        trace,
        end,
        steps: steps(),
        index: Cell::new(0),
        clock: RefCell::new(clock),
        since: Cell::new(since),
        stage: Cell::new(0),
        mark: Cell::new(0),
        value: Cell::new(0.0),
        flag: Cell::new(false),
        before: RefCell::new(Vec::new()),
        timers: RefCell::new(None),
    };
    let boxed = Box::into_raw(Box::new(smoke));
    // SAFETY: `offset` is the pointer-sized ivar of our class; the instance
    // is live and nothing else has written it.
    unsafe { object.as_object().cast::<u8>().offset(offset).cast::<*mut Smoke>().write(boxed) };
    let this = object.as_object();
    // SAFETY: both actions take one object; the timers retain `this` until
    // they are invalidated.
    let step = unsafe { NSTimer::repeating(STEP_INTERVAL_S, this, sel!(c"desenSmokeStep:"))? };
    // SAFETY: as above.
    let deadline = unsafe { NSTimer::repeating(DEADLINE_S, this, sel!(c"desenSmokeDeadline:"))? };
    deadline.set_fire_date(&*NSDate::from_now(DEADLINE_S)?);
    let main = NSRunLoop::main()?;
    main.add_common(&step);
    main.add_common(&deadline);
    if let Some(smoke) = state_of(this) {
        *smoke.timers.borrow_mut() = Some((step, deadline));
    }
    Ok(object)
}

extern "C" fn smoke_step(this: Id_, _cmd: Sel, _timer: Id_) {
    autoreleasepool(|| {
        let Some(smoke) = state_of(this) else { return };
        let index = smoke.index.get();
        let Some(&(name, step)) = smoke.steps.get(index) else { return };
        match step(smoke) {
            Ok(Progress::Wait) => {}
            Ok(Progress::Done) => {
                let now = smoke.now();
                report(&format!("smoke: {name}: ok ({:.0} ms)", now - smoke.since.get()));
                smoke.index.set(index + 1);
                smoke.since.set(now);
                smoke.stage.set(0);
                smoke.mark.set(0);
                smoke.value.set(0.0);
                smoke.flag.set(false);
                smoke.restart_deadline();
            }
            Err(message) => {
                report(&format!("smoke: {name}: {message}"));
                std::process::exit(1);
            }
        }
    })
}

extern "C" fn smoke_deadline(this: Id_, _cmd: Sel, _timer: Id_) {
    let (name, stage) = state_of(this).map_or(("start", 0), |s| (s.step_name(), s.stage.get()));
    report(&format!("smoke: {name}: still waiting after {DEADLINE_S} s, at stage {stage}"));
    std::process::exit(1);
}

extern "C" fn dealloc(this: Id_, _cmd: Sel) {
    if let Some(Ok((_, offset))) = CLASS.get() {
        // SAFETY: as in `state_of`; this is the last message the instance
        // receives.
        unsafe {
            let slot = this.cast::<u8>().offset(*offset).cast::<*mut Smoke>();
            let smoke = slot.read();
            slot.write(std::ptr::null_mut());
            if !smoke.is_null() {
                drop(Box::from_raw(smoke));
            }
        }
    }
    if let Ok(superclass) = ClassRef::get(c"NSObject") {
        // SAFETY: `-[NSObject dealloc]` takes nothing; NSObject is our
        // direct superclass.
        unsafe { send_super::<_, ()>(this, superclass, sel!(c"dealloc"), ()) }
    }
}

/// The checks, in order.
fn steps() -> Vec<(&'static str, Step)> {
    vec![
        ("shown", shown),
        ("launched", launched),
        ("presented", presented),
        ("idle", idle),
        ("wake", wake),
        ("fade", fade),
        ("suspend", suspend),
        ("click", click),
        ("drop", drop_thing),
        ("type", type_text),
        ("compose", compose),
        ("clipboard", clipboard),
        ("cursor", cursor),
        ("menu", menu),
        ("settings", settings),
        ("capture", capture),
        ("keys", keys),
        ("scroll", scroll),
        ("present", present),
        ("resize", resize),
        ("end", end),
    ]
}

/// The window is on screen, never activated, and its layer already shows
/// the first frame, made before the window was shown.
fn shown(smoke: &Smoke) -> Result<Progress, String> {
    if !smoke.window.shows_frames() {
        return Ok(Progress::Wait);
    }
    if smoke.trace.frames.borrow().is_empty() {
        return Err("no frame was made before the window showed".into());
    }
    // SAFETY: the view's layer is live and its contents are our CGImage.
    if unsafe { quartz::shown(smoke.view.layer()) }.is_none() {
        return Err("the layer shows no image".into());
    }
    if smoke.app.is_active() {
        return Err("the smoke run activated the app".into());
    }
    Ok(Progress::Done)
}

/// The launch carried the window's real environment (09 §4.3, §4.5), and
/// the data folder holds the archive that loaded and the stored values'
/// folder.
fn launched(smoke: &Smoke) -> Result<Progress, String> {
    let environment = smoke.view.with_state(|s| s.environment()).flatten().ok_or("no launch")?;
    let scale = smoke.window.backing_scale();
    if environment.density != scale {
        return Err(format!("density {} but backingScaleFactor {scale}", environment.density));
    }
    // SAFETY: the view is live; main thread.
    let bounds = unsafe { appkit::view_bounds(smoke.view.as_object()) };
    let viewport = (environment.viewport.width, environment.viewport.height);
    if viewport != (bounds.size.width, bounds.size.height) {
        return Err(format!("viewport {viewport:?} but content {:?}", bounds.size));
    }
    if (environment.os, environment.shell) != (Os::Macos, ShellKind::Native) {
        return Err(format!("platform {:?} {:?}", environment.os, environment.shell));
    }
    // A smoke run never takes focus: its window is not key, and the launch
    // said so from the first frame on.
    if environment.window_focused || smoke.window.is_key() {
        return Err(format!(
            "window_focused {} but the window is key: {}",
            environment.window_focused,
            smoke.window.is_key()
        ));
    }
    // The user's settings as macOS has them (07 §17 item 4).
    let settings = super::settings::platform_settings();
    let launched = (environment.multi_click, environment.key_repeat, environment.caret_blink);
    if launched != (settings.multi_click, settings.key_repeat, settings.caret_blink)
        || settings.multi_click.is_none()
    {
        return Err(format!("the launch had the settings {launched:?}, macOS {settings:?}"));
    }
    let data =
        smoke.view.with_state(|s| s.with_session(|s| s.data().clone())).flatten().ok_or("no session")?;
    if !data.last_good().is_file() {
        return Err(format!("no {}", data.last_good().display()));
    }
    if !data.storage().is_dir() {
        return Err(format!("no {}", data.storage().display()));
    }
    Ok(Progress::Done)
}

/// The layer shows the last frame exactly, at the window's scale, and the
/// window server's composition shows it upright: the frame view's layer
/// tree, flips of every ancestor included, rendered into an sRGB bitmap
/// matches the frame's pixels within ±1 across its rows, the top-left and
/// bottom-left corners included (09 §3.2 item 2: origin top left).
fn presented(smoke: &Smoke) -> Result<Progress, String> {
    // SAFETY: the view's layer is live and its contents are our CGImage.
    let shown = unsafe { quartz::shown(smoke.view.layer()) }.ok_or("the layer shows no image")?;
    let scale = smoke.window.backing_scale();
    // SAFETY: the view is live; main thread.
    let bounds = unsafe { appkit::view_bounds(smoke.view.as_object()) };
    let size = ((bounds.size.width * scale).round() as usize, (bounds.size.height * scale).round() as usize);
    if (shown.width, shown.height) != size {
        return Err(format!("the image is {}x{}, the view {size:?} px", shown.width, shown.height));
    }
    // The frame is on screen in a reused IOSurface: BGRA, tagged sRGB.
    let bgra = quartz::Format::Surface { pixel_format: super::surface::PIXEL_FORMAT_BGRA };
    if shown.format != bgra || !shown.srgb {
        return Err(format!("the layer shows {:?}, sRGB {}", shown.format, shown.srgb));
    }
    if shown.contents_scale != scale {
        return Err(format!("contentsScale {} but backingScaleFactor {scale}", shown.contents_scale));
    }
    let expected = smoke.view.with_state(|s| s.frame_image()).flatten().ok_or("no frame")?;
    if shown.bytes[..] != expected.bytes[..] {
        return Err("the image's bytes are not the frame's".into());
    }
    upright(smoke, &shown.bytes, shown.width, shown.height, scale)
}

/// Renders the window's layer tree and compares the view's part of it
/// with `frame`: every 8th row from just under the titlebar, every column
/// but those in the window's rounded bottom corners.
fn upright(smoke: &Smoke, frame: &[u8], width: usize, height: usize, scale: f64) -> Result<Progress, String> {
    let frame_view = smoke.window.frame_view();
    // SAFETY: `-layer` returns the frame view's +0 CALayer, or nil until
    // the window's first display.
    let root: *mut super::ffi::Object = unsafe { send(frame_view, sel!(c"layer"), ()) };
    if frame_view.is_null() || root.is_null() {
        return Ok(Progress::Wait);
    }
    let window = smoke.window.frame();
    let (total_w, total_h) =
        ((window.size.width * scale).round() as usize, (window.size.height * scale).round() as usize);
    // SAFETY: the frame view's layer is live; main thread.
    let rendered =
        unsafe { quartz::render(root, total_w, total_h, scale) }.ok_or("cannot render the window")?;
    // SAFETY: the view is live and in the window.
    let placed: NSRect = unsafe {
        appkit::view_rect_to_window(smoke.view.as_object(), appkit::view_bounds(smoke.view.as_object()))
    };
    // Window coordinates grow upward; bitmap rows go down from the top.
    let left = (placed.origin.x * scale).round() as usize;
    let top = total_h.saturating_sub(((placed.origin.y + placed.size.height) * scale).round() as usize);
    // The titlebar's separator line covers the content's top edge, and the
    // window's bottom corners are rounded.
    let under_titlebar = (4.0 * scale) as usize;
    let margin = (32.0 * scale) as usize;
    let mut rows: Vec<usize> = (under_titlebar..height).step_by(8).collect();
    rows.push(height - 1);
    let mut asymmetric = false;
    for &y in &rows {
        let mirror = height - 1 - y;
        let row = |r: usize| &frame[r * width * 4..(r + 1) * width * 4];
        asymmetric |= row(y) != row(mirror);
        let x_range = if y + margin >= height { margin..width - margin } else { 0..width };
        for x in x_range {
            let f = &frame[(y * width + x) * 4..][..4];
            let r = rendered
                .get(((top + y) * total_w + left + x) * 4..)
                .and_then(|p| p.get(..4))
                .ok_or("outside")?;
            if f.iter().zip(r).any(|(a, b)| a.abs_diff(*b) > 1) {
                return Err(format!("at frame ({x}, {y}) the window shows {r:?}, the frame {f:?}"));
            }
        }
    }
    if !asymmetric {
        return Err("the frame reads the same upside down: the check would not see a flip".into());
    }
    Ok(Progress::Done)
}

/// Over the canvas, clear of the toolbar and the panels.
const CANVAS: Point = Point { x: 600.0, y: 400.0 };

fn pointer_move(at: Point) -> InputKind {
    InputKind::Pointer(PointerInput {
        kind: PointerPhase::Move,
        pointer: 1,
        pointer_type: PointerType::Mouse,
        button: None,
        buttons: Vec::new(),
        position: at,
        pressure: 0.0,
        modifiers: Modifiers::default(),
    })
}

/// The app launched as the shown window has it, not suspended, and with
/// nothing owed the display link is paused.
fn idle(smoke: &Smoke) -> Result<Progress, String> {
    if suspended(smoke) != Some(false) {
        return Err("the shown window launched suspended".into());
    }
    Ok(if smoke.view.link_paused() == Some(true) { Progress::Done } else { Progress::Wait })
}

/// Whether the core has the app suspended.
fn suspended(smoke: &Smoke) -> Option<bool> {
    smoke.view.with_state(|s| s.environment()).flatten().map(|e| e.suspended)
}

/// A message restarts the display link at once, and a tick follows at its
/// next vsync (07 §2.3 item 1).
fn wake(smoke: &Smoke) -> Result<Progress, String> {
    if smoke.stage.get() == 0 {
        smoke.mark.set(smoke.trace.ticks.borrow().len());
        smoke.view.send_input(pointer_move(CANVAS));
        if smoke.view.link_paused() != Some(false) {
            return Err("a message left the display link paused".into());
        }
        smoke.stage.set(1);
        return Ok(Progress::Wait);
    }
    Ok(if smoke.trace.ticks.borrow().len() > smoke.mark.get() { Progress::Done } else { Progress::Wait })
}

/// A mouse wheel's scroll over the canvas.
fn wheel_down() -> InputKind {
    InputKind::Wheel(WheelInput {
        position: CANVAS,
        delta: Point { x: 0.0, y: 40.0 },
        unit: WheelUnit::Px,
        modifiers: Modifiers::default(),
        source: WheelSource::Mouse,
        phase: None,
        momentum: false,
    })
}

/// A scroll shows the canvas's scrollbar, which fades later: the core
/// reports that as a due time, and the shell ticks at it or after it
/// (07 §2.3 items 1 and 3), with the link paused in between.
fn fade(smoke: &Smoke) -> Result<Progress, String> {
    match smoke.stage.get() {
        0 => {
            smoke.mark.set(smoke.trace.ticks.borrow().len());
            smoke.view.send_input(wheel_down());
            smoke.stage.set(1);
            Ok(Progress::Wait)
        }
        1 => {
            let ticks = smoke.trace.ticks.borrow();
            let Some(due) = ticks.get(smoke.mark.get()..).into_iter().flatten().find_map(|&(_, due)| due)
            else {
                return Ok(Progress::Wait);
            };
            smoke.value.set(due);
            smoke.mark.set(ticks.len());
            smoke.stage.set(2);
            Ok(Progress::Wait)
        }
        _ => {
            let due = smoke.value.get();
            if smoke.now() < due && smoke.view.link_paused() == Some(true) {
                smoke.flag.set(true);
            }
            let ticks = smoke.trace.ticks.borrow();
            if !ticks.get(smoke.mark.get()..).into_iter().flatten().any(|&(t, _)| t >= due) {
                return Ok(Progress::Wait);
            }
            if !smoke.flag.get() {
                return Err("the display link never paused while only a due time was owed".into());
            }
            let callbacks = smoke.trace.callbacks.borrow();
            if callbacks.iter().any(|&(_, main)| !main) {
                return Err("a display-link or timer callback ran off the main thread".into());
            }
            if !callbacks.iter().any(|&(c, _)| c == Callback::DisplayLink) {
                return Err("the display link never fired".into());
            }
            Ok(Progress::Done)
        }
    }
}

/// How long past the fade's due time the suspended app is watched.
const PAST_DUE_MS: f64 = 150.0;

/// A window that cannot be seen suspends the app (09 §4.5 item 5), as a
/// hidden page does in the web shell. Ordered out, the core hears
/// `suspended`; a scroll still ticks at once, by the timer, but the fade
/// it schedules waits past its due time with the display link paused.
/// Ordered in again, the core hears the return and the next tick runs the
/// late fade (07 §12 item 4).
fn suspend(smoke: &Smoke) -> Result<Progress, String> {
    match smoke.stage.get() {
        0 => {
            smoke.window.order_out();
            smoke.stage.set(1);
            Ok(Progress::Wait)
        }
        1 => {
            if suspended(smoke) != Some(true) {
                return Ok(Progress::Wait);
            }
            if smoke.view.link_paused() != Some(true) {
                return Err("the display link runs while the app is suspended".into());
            }
            smoke.mark.set(smoke.trace.ticks.borrow().len());
            smoke.view.send_input(wheel_down());
            smoke.stage.set(2);
            Ok(Progress::Wait)
        }
        2 => {
            let ticks = smoke.trace.ticks.borrow();
            let Some(&(_, due)) = ticks.get(smoke.mark.get()..).and_then(<[_]>::first) else {
                return Ok(Progress::Wait);
            };
            smoke.value.set(due.ok_or("the suspended scroll's tick left no due time")?);
            smoke.mark.set(ticks.len());
            smoke.stage.set(3);
            Ok(Progress::Wait)
        }
        3 => {
            // Each tick needs a message since the one before. The user's
            // own pointer may still reach the window as it goes (a tracking
            // area's exit): its input ticks, as every message does.
            let counts = smoke.trace.messages_at_tick.borrow();
            let since = counts.get(smoke.mark.get().saturating_sub(1)..).unwrap_or_default();
            if since.windows(2).any(|pair| pair[1] == pair[0]) {
                return Err("the suspended app ticked with no message".into());
            }
            if smoke.view.link_paused() != Some(true) {
                return Err("the display link runs while the app is suspended".into());
            }
            if smoke.now() < smoke.value.get() + PAST_DUE_MS {
                return Ok(Progress::Wait);
            }
            smoke.window.order_front_regardless();
            smoke.stage.set(4);
            Ok(Progress::Wait)
        }
        _ => {
            if suspended(smoke) != Some(false) {
                return Ok(Progress::Wait);
            }
            let due = smoke.value.get();
            let ticks = smoke.trace.ticks.borrow();
            let late = ticks.get(smoke.mark.get()..).into_iter().flatten().any(|&(t, _)| t >= due);
            Ok(if late { Progress::Done } else { Progress::Wait })
        }
    }
}

/// `NSEventType`s.
const LEFT_MOUSE_DOWN: usize = 1;
const LEFT_MOUSE_UP: usize = 2;
const MOUSE_MOVED: usize = 5;
const LEFT_MOUSE_DRAGGED: usize = 6;
const MOUSE_EXITED: usize = 9;

/// The Add tool's centre and box in the smoke package at 1280 × 800 points
/// (its toolbar sits at the bottom of the canvas).
const ADD_TOOL: Point = Point { x: 728.0, y: 764.0 };
const ADD_TOOL_BOX: (f64, f64, f64, f64) = (703.7, 748.0, 48.3, 32.0);

/// Sends a mouse event of `kind` at `at` (view points) to the view's
/// `handler`, as AppKit or the tracking area calls it. A press cannot go
/// through `-[NSWindow sendEvent:]`: AppKit does not pass a press to a
/// window of an app that is not active when the view does not take the
/// first mouse (the native behaviour, which the view keeps), and a smoke
/// run is never active. Moves, enters and exits come from the tracking
/// area, which synthesized events cannot drive.
fn mouse(smoke: &Smoke, handler: &'static CStr, kind: usize, at: Point) -> Result<(), String> {
    let view = smoke.view.as_object();
    let point = NSPoint { x: f64::from(at.x), y: f64::from(at.y) };
    // SAFETY: the view is live and in the window; main thread.
    let location = unsafe { appkit::view_point_to_window(view, point) };
    let event = if kind == MOUSE_EXITED {
        NSEvent::enter_exit(kind, location, &smoke.window)
    } else {
        let pressure = if matches!(kind, LEFT_MOUSE_DOWN | LEFT_MOUSE_DRAGGED) { 1.0 } else { 0.0 };
        NSEvent::mouse(kind, location, 0, &smoke.window, 1, pressure)
    }
    .map_err(|e| e.to_string())?;
    // SAFETY: the view's mouse handlers take one NSEvent.
    unsafe { send::<_, ()>(view, super::objc::Sel::register(handler), (event.as_object(),)) };
    Ok(())
}

/// The ids sent since `mark` and whether each came back consumed; `None`
/// until every one came back.
fn answered(smoke: &Smoke, mark: usize) -> Option<Vec<(u64, InputKind, bool)>> {
    let sent = smoke.trace.sent.borrow();
    let results = smoke.trace.results.borrow();
    sent.get(mark..)?
        .iter()
        .map(|(id, kind)| results.iter().find(|r| r.id == *id).map(|r| (*id, kind.clone(), r.consumed)))
        .collect()
}

fn phases(inputs: &[(u64, InputKind, bool)]) -> Vec<(PointerPhase, bool)> {
    inputs
        .iter()
        .filter_map(|(_, kind, consumed)| match kind {
            InputKind::Pointer(p) => Some((p.kind, *consumed)),
            _ => None,
        })
        .collect()
}

/// The pointer inputs sent since `mark`, once all came back.
fn pointer_answers(smoke: &Smoke) -> Option<Vec<(PointerPhase, bool)>> {
    answered(smoke, smoke.mark.get()).map(|inputs| phases(&inputs))
}

/// Waits for a frame after `smoke.value` frames whose damage covers the
/// box (x, y, width, height in points).
fn repainted(smoke: &Smoke, (x, y, w, h): (f64, f64, f64, f64)) -> bool {
    let frames = smoke.trace.frames.borrow();
    frames.get(smoke.value.get() as usize..).into_iter().flatten().any(|f| {
        let s = f.density;
        let (x0, y0, x1, y1) = (x * s, y * s, (x + w) * s, (y + h) * s);
        f.damage.iter().any(|d| {
            let (dx0, dy0) = (f64::from(d.x), f64::from(d.y));
            let (dx1, dy1) = (dx0 + f64::from(d.width), dy0 + f64::from(d.height));
            dx0 < x1 && x0 < dx1 && dy0 < y1 && y0 < dy1
        })
    })
}

/// The frame's pixel at a point, premultiplied RGBA.
fn pixel(smoke: &Smoke, at: Point) -> Option<[u8; 4]> {
    let image = smoke.view.with_state(|s| s.frame_image()).flatten()?;
    let x = (f64::from(at.x) * image.scale) as usize;
    let y = (f64::from(at.y) * image.scale) as usize;
    let p = image.bytes.get((y * image.width + x) * 4..)?.get(..4)?;
    Some([p[0], p[1], p[2], p[3]])
}

/// Starts a pointer step: marks what is there and sends `events`.
fn send_mice(smoke: &Smoke, events: &[(&'static CStr, usize, Point)]) -> Result<Progress, String> {
    smoke.mark.set(smoke.trace.sent.borrow().len());
    smoke.value.set(smoke.trace.frames.borrow().len() as f64);
    for &(handler, kind, at) in events {
        mouse(smoke, handler, kind, at)?;
    }
    smoke.stage.set(1);
    Ok(Progress::Wait)
}

/// A click on the Add tool: the release comes back consumed (the tool's
/// click handler) and the next frame repaints the tool, now active.
fn click(smoke: &Smoke) -> Result<Progress, String> {
    if smoke.stage.get() == 0 {
        return send_mice(
            smoke,
            &[
                (c"mouseMoved:", MOUSE_MOVED, ADD_TOOL),
                (c"mouseDown:", LEFT_MOUSE_DOWN, ADD_TOOL),
                (c"mouseUp:", LEFT_MOUSE_UP, ADD_TOOL),
            ],
        );
    }
    let Some(answers) = pointer_answers(smoke) else { return Ok(Progress::Wait) };
    use PointerPhase::{Down, Move, Up};
    if answers.iter().map(|a| a.0).collect::<Vec<_>>() != [Move, Down, Up]
        || answers.get(2) != Some(&(Up, true))
    {
        return Err(format!("the click came back as {answers:?}"));
    }
    if !repainted(smoke, ADD_TOOL_BOX) {
        return Ok(Progress::Wait);
    }
    // Inside the tool, left of its label.
    let fill = pixel(smoke, Point { x: 712.0, y: 752.0 }).ok_or("no frame")?;
    if fill != [0x0D, 0x99, 0xFF, 0xFF] {
        return Err(format!("the Add tool shows {fill:?}, not the active blue"));
    }
    Ok(Progress::Done)
}

/// Where a click drops a new thing: on the canvas, clear of the panels.
const DROP: Point = Point { x: 500.0, y: 300.0 };
const DROP_BOX: (f64, f64, f64, f64) = (490.0, 290.0, 20.0, 20.0);

/// A click on the canvas with the Add tool drops a new thing there: the
/// release comes back consumed, the next frame marks the thing, and the
/// document is stored.
fn drop_thing(smoke: &Smoke) -> Result<Progress, String> {
    if smoke.stage.get() == 0 {
        return send_mice(
            smoke,
            &[
                (c"mouseMoved:", MOUSE_MOVED, DROP),
                (c"mouseDown:", LEFT_MOUSE_DOWN, DROP),
                (c"mouseUp:", LEFT_MOUSE_UP, DROP),
            ],
        );
    }
    let Some(answers) = pointer_answers(smoke) else { return Ok(Progress::Wait) };
    if answers.last() != Some(&(PointerPhase::Up, true)) {
        return Err(format!("the canvas click came back as {answers:?}"));
    }
    if !repainted(smoke, DROP_BOX) {
        return Ok(Progress::Wait);
    }
    // Stored values go to disk on a thread of their own: the file comes
    // soon after the frame.
    let data =
        smoke.view.with_state(|s| s.with_session(|s| s.data().clone())).flatten().ok_or("no session")?;
    let stored = std::fs::read_dir(data.storage()).map(|d| d.count()).unwrap_or(0);
    if stored == 0 {
        return Ok(Progress::Wait);
    }
    Ok(Progress::Done)
}

/// A press captures the pointer: dragged out of the view and released
/// there, it sends moves and the release but no `leave` until after the
/// release (09 §4.4; 06 §5.11 item 1).
fn capture(smoke: &Smoke) -> Result<Progress, String> {
    let outside = Point { x: -20.0, y: 300.0 };
    if smoke.stage.get() == 0 {
        return send_mice(
            smoke,
            &[
                (c"mouseDown:", LEFT_MOUSE_DOWN, CANVAS),
                (c"mouseDragged:", LEFT_MOUSE_DRAGGED, Point { x: 300.0, y: 300.0 }),
                (c"mouseExited:", MOUSE_EXITED, outside),
                (c"mouseDragged:", LEFT_MOUSE_DRAGGED, outside),
                (c"mouseUp:", LEFT_MOUSE_UP, outside),
            ],
        );
    }
    let Some(answers) = pointer_answers(smoke) else { return Ok(Progress::Wait) };
    use PointerPhase::{Down, Leave, Move, Up};
    let order: Vec<PointerPhase> = answers.iter().map(|a| a.0).collect();
    if order != [Down, Move, Move, Up, Leave] {
        return Err(format!("the capture came back as {answers:?}"));
    }
    Ok(Progress::Done)
}

/// A key event of `kind` for the window, typing `characters`.
fn key_event(
    smoke: &Smoke,
    kind: usize,
    flags: u64,
    characters: &str,
    key_code: u16,
) -> Result<Id<NSEvent>, String> {
    NSEvent::key(kind, flags as usize, &smoke.window, characters, characters, false, key_code)
        .map_err(|e| e.to_string())
}

/// Sends `event` to the view's `handler`, as AppKit does for the first
/// responder of the key window (a smoke run's window is never key).
fn to_view(smoke: &Smoke, handler: &'static CStr, event: &NSEvent) {
    // SAFETY: the view's key handlers take one NSEvent.
    unsafe {
        send::<_, ()>(smoke.view.as_object(), super::objc::Sel::register(handler), (event.as_object(),))
    };
}

/// The key inputs sent since `mark`, once all came back: kind, key,
/// physical, text and whether Command was held.
type KeySummary = (KeyPhase, String, String, Option<String>, bool);

fn key_answers(smoke: &Smoke) -> Option<Vec<KeySummary>> {
    let inputs = answered(smoke, smoke.mark.get())?;
    Some(
        inputs
            .into_iter()
            .filter_map(|(_, kind, _)| match kind {
                InputKind::Key(k) => Some((k.kind, k.key, k.physical, k.text, k.modifiers.cmd)),
                _ => None,
            })
            .collect(),
    )
}

/// Key presses reach the core as the spec names them (06 §6.2), Command
/// and its release included. The release of ⌘K goes through the
/// application's `sendEvent:`, as a real one does: AppKit's own drops a
/// release while Command is held, and the shell's delivers it. The key's
/// name is what the user's layout makes of it, so it is read back from the
/// event.
fn keys(smoke: &Smoke) -> Result<Progress, String> {
    const K: u16 = 0x28;
    const COMMAND: u16 = 0x37;
    // `NSEventModifierFlagCommand` with the left Command key's device bit.
    let cmd = FLAG_COMMAND | 0x108;
    let down = key_event(smoke, EVENT_KEY_DOWN, cmd, "k", K)?;
    let name = key_name(&down.key_fields()).ok_or("the K key has no name")?;
    if smoke.stage.get() == 0 {
        smoke.mark.set(smoke.trace.sent.borrow().len());
        to_view(smoke, c"flagsChanged:", &*key_event(smoke, EVENT_FLAGS_CHANGED, cmd, "", COMMAND)?);
        to_view(smoke, c"keyDown:", &down);
        smoke.app.send_event(&*key_event(smoke, EVENT_KEY_UP, cmd, "k", K)?);
        to_view(smoke, c"flagsChanged:", &*key_event(smoke, EVENT_FLAGS_CHANGED, 0x100, "", COMMAND)?);
        smoke.stage.set(1);
        return Ok(Progress::Wait);
    }
    let Some(answers) = key_answers(smoke) else { return Ok(Progress::Wait) };
    let s = |kind, key: &str, physical: &str, cmd| (kind, key.to_string(), physical.to_string(), None, cmd);
    let expected = [
        s(KeyPhase::Down, "Cmd", "Cmd", true),
        s(KeyPhase::Down, &name, "k", true),
        s(KeyPhase::Up, &name, "k", true),
        s(KeyPhase::Up, "Cmd", "Cmd", false),
    ];
    if answers != expected {
        return Err(format!("the keys came back as {answers:?}"));
    }
    Ok(Progress::Done)
}

/// The field of the dropped thing's `identity.role` row in the Properties
/// panel, at 1280 × 800 points.
const FIELD: Point = Point { x: 1120.0, y: 114.0 };

/// The text-input session the shell has from the core.
fn text_session(smoke: &Smoke) -> Option<TextInputSession> {
    smoke.view.with_state(|s| s.text_session()).flatten()
}

/// Typing into a text input: a click opens the session (09 §6.1), and the
/// presses of H, I and X reach the core as key inputs with their text
/// through the input method's path (09 §6.3 item 1), then Backspace as a
/// key without text; the core's session comes back with the value.
fn type_text(smoke: &Smoke) -> Result<Progress, String> {
    const H: u16 = 0x04;
    const I: u16 = 0x22;
    const X: u16 = 0x07;
    const DELETE: u16 = 0x33;
    match smoke.stage.get() {
        0 => send_mice(
            smoke,
            &[
                (c"mouseMoved:", MOUSE_MOVED, FIELD),
                (c"mouseDown:", LEFT_MOUSE_DOWN, FIELD),
                (c"mouseUp:", LEFT_MOUSE_UP, FIELD),
            ],
        ),
        1 => {
            let Some(session) = text_session(smoke) else { return Ok(Progress::Wait) };
            if !session.value.is_empty() || !session.editable || session.readonly {
                return Err(format!("the field opened as {session:?}"));
            }
            if !smoke.view.with_state(|s| s.uses_input_method()).unwrap_or(false) {
                return Err("the field's session gives the view no input context".into());
            }
            smoke.mark.set(smoke.trace.sent.borrow().len());
            for (text, code) in [("h", H), ("i", I), ("x", X), ("\u{7f}", DELETE)] {
                to_view(smoke, c"keyDown:", &*key_event(smoke, EVENT_KEY_DOWN, 0, text, code)?);
                to_view(smoke, c"keyUp:", &*key_event(smoke, EVENT_KEY_UP, 0, text, code)?);
            }
            smoke.stage.set(2);
            Ok(Progress::Wait)
        }
        _ => {
            let Some(answers) = key_answers(smoke) else { return Ok(Progress::Wait) };
            let texts: Vec<(KeyPhase, Option<&str>)> =
                answers.iter().map(|a| (a.0, a.3.as_deref())).collect();
            use KeyPhase::{Down, Up};
            let expected = [
                (Down, Some("h")),
                (Up, None),
                (Down, Some("i")),
                (Up, None),
                (Down, Some("x")),
                (Up, None),
                (Down, None),
                (Up, None),
            ];
            if texts != expected || answers[6].1 != "Backspace" {
                return Err(format!("the presses came back as {answers:?}"));
            }
            let session = text_session(smoke).ok_or("the session closed")?;
            if session.value != "hi" {
                return Ok(Progress::Wait);
            }
            if session.selection != (TextRange { start: 2, end: 2 }) {
                return Err(format!("the caret is at {:?}", session.selection));
            }
            Ok(Progress::Done)
        }
    }
}

/// Marked text as an input method makes it, through the view's
/// `NSTextInputClient` methods (a smoke run's app is never active, so no
/// real input method runs for it): the preedit shows in the core's
/// session, the ranges are UTF-16 ranges, the candidate window's rect is
/// the caret's on screen, and inserting commits it (09 §6.2).
fn compose(smoke: &Smoke) -> Result<Progress, String> {
    let view = smoke.view.as_object();
    let not_found = NSRange { location: super::text::NOT_FOUND, length: 0 };
    let has_marked = || {
        // SAFETY: `hasMarkedText` returns BOOL.
        bool_of(unsafe { send::<_, BOOL>(view, sel!(c"hasMarkedText"), ()) })
    };
    let ranges = || {
        // SAFETY: `markedRange` and `selectedRange` return NSRange.
        unsafe {
            (
                send::<_, NSRange>(view, sel!(c"markedRange"), ()),
                send::<_, NSRange>(view, sel!(c"selectedRange"), ()),
            )
        }
    };
    match smoke.stage.get() {
        0 => {
            smoke.mark.set(smoke.trace.sent.borrow().len());
            let marked = NSString::new("😀か").map_err(|e| e.to_string())?;
            // SAFETY: `setMarkedText:selectedRange:replacementRange:` takes
            // (id, NSRange, NSRange).
            unsafe {
                send::<_, ()>(
                    view,
                    sel!(c"setMarkedText:selectedRange:replacementRange:"),
                    (marked.as_object(), NSRange { location: 3, length: 0 }, not_found),
                )
            };
            let (marked, selected) = ranges();
            if !has_marked() || marked != (NSRange { location: 2, length: 3 }) || selected.location != 5 {
                return Err(format!("marked {marked:?}, selected {selected:?}"));
            }
            smoke.stage.set(1);
            Ok(Progress::Wait)
        }
        1 => {
            let session = text_session(smoke).ok_or("the session closed")?;
            if session.preedit.is_none() {
                return Ok(Progress::Wait);
            }
            let preedit = TextRange { start: 2, end: 4 };
            if session.value != "hi😀か" || session.preedit != Some(preedit) {
                return Err(format!(
                    "the core shows {:?} with the preedit {:?}",
                    session.value, session.preedit
                ));
            }
            // The candidate window goes by the caret, on screen.
            // SAFETY: `firstRectForCharacterRange:actualRange:` takes
            // (NSRange, NSRangePointer nullable) and returns NSRect.
            let rect: NSRect = unsafe {
                send(
                    view,
                    sel!(c"firstRectForCharacterRange:actualRange:"),
                    (NSRange { location: 2, length: 3 }, std::ptr::null_mut::<NSRange>()),
                )
            };
            let frame = smoke.window.frame();
            let inside = rect.origin.x >= frame.origin.x
                && rect.origin.y >= frame.origin.y
                && rect.origin.x + rect.size.width <= frame.origin.x + frame.size.width
                && rect.origin.y + rect.size.height <= frame.origin.y + frame.size.height;
            if !inside || rect.size.height < 1.0 {
                return Err(format!("the caret's rect {rect:?} is not in the window's {frame:?}"));
            }
            let committed = NSString::new("書").map_err(|e| e.to_string())?;
            // SAFETY: `insertText:replacementRange:` takes (id, NSRange).
            unsafe {
                send::<_, ()>(view, sel!(c"insertText:replacementRange:"), (committed.as_object(), not_found))
            };
            if has_marked() {
                return Err("inserting left marked text".into());
            }
            smoke.stage.set(2);
            Ok(Progress::Wait)
        }
        _ => {
            let session = text_session(smoke).ok_or("the session closed")?;
            if session.preedit.is_some() || session.value != "hi書" {
                return Ok(Progress::Wait);
            }
            let Some(inputs) = answered(smoke, smoke.mark.get()) else { return Ok(Progress::Wait) };
            let events: Vec<TextEvent> = inputs
                .into_iter()
                .filter_map(|(_, kind, _)| match kind {
                    InputKind::Text(e) => Some(e),
                    _ => None,
                })
                .collect();
            let expected = [
                TextEvent::Compose { text: "😀か".into(), cursor: 2 },
                TextEvent::ComposeEnd { text: "書".into() },
            ];
            if events != expected {
                return Err(format!("the text events were {events:?}"));
            }
            Ok(Progress::Done)
        }
    }
}

/// The key code that types `name` without modifiers in the user's layout,
/// else the one at that US-QWERTY place.
fn key_code_for(smoke: &Smoke, name: &str, us_qwerty: u16) -> Result<u16, String> {
    for code in 0..=0x32u16 {
        let event = key_event(smoke, EVENT_KEY_DOWN, 0, name, code)?;
        if event.key_fields().unmodified == name {
            return Ok(code);
        }
    }
    Ok(us_qwerty)
}

/// Sends a standard action to the view, as an Edit menu item does.
fn action(smoke: &Smoke, name: &'static CStr) {
    // SAFETY: the view's Edit actions take one sender object.
    unsafe { send::<_, ()>(smoke.view.as_object(), super::objc::Sel::register(name), (super::objc::nil(),)) };
}

/// The clipboard (09 §4.4 items 6–7, schema/03 M4, C13): the Edit menu's
/// Select All and Copy select the field's text and copy it; the core's
/// `clipboard-write` lands on the shell's pasteboard (the smoke run's
/// own, never the user's). ⌘V's press carries that text to the core, and
/// the Edit menu's Paste pastes it again.
fn clipboard(smoke: &Smoke) -> Result<Progress, String> {
    const RIGHT: u16 = 0x7C;
    const COMMAND: u16 = 0x37;
    let cmd = FLAG_COMMAND | 0x108;
    let value = || text_session(smoke).map(|s| s.value);
    match smoke.stage.get() {
        0 => {
            smoke.mark.set(smoke.trace.sent.borrow().len());
            action(smoke, c"selectAll:");
            action(smoke, c"copy:");
            smoke.stage.set(1);
            Ok(Progress::Wait)
        }
        1 => {
            let copied = smoke.view.with_state(|s| s.clipboard_text()).flatten();
            if copied.as_deref() != Some("hi書") {
                return Ok(Progress::Wait);
            }
            let v = key_code_for(smoke, "v", 0x09)?;
            smoke.mark.set(smoke.trace.sent.borrow().len());
            to_view(smoke, c"keyDown:", &*key_event(smoke, EVENT_KEY_DOWN, 0, "\u{F703}", RIGHT)?);
            to_view(smoke, c"keyUp:", &*key_event(smoke, EVENT_KEY_UP, 0, "\u{F703}", RIGHT)?);
            to_view(smoke, c"flagsChanged:", &*key_event(smoke, EVENT_FLAGS_CHANGED, cmd, "", COMMAND)?);
            to_view(smoke, c"keyDown:", &*key_event(smoke, EVENT_KEY_DOWN, cmd, "v", v)?);
            smoke.app.send_event(&*key_event(smoke, EVENT_KEY_UP, cmd, "v", v)?);
            to_view(smoke, c"flagsChanged:", &*key_event(smoke, EVENT_FLAGS_CHANGED, 0x100, "", COMMAND)?);
            smoke.stage.set(2);
            Ok(Progress::Wait)
        }
        2 => {
            let Some(inputs) = answered(smoke, smoke.mark.get()) else { return Ok(Progress::Wait) };
            let pasted: Vec<Option<String>> = inputs
                .iter()
                .filter_map(|(_, kind, _)| match kind {
                    InputKind::Key(k) => Some(k.clipboard.as_ref().and_then(|c| c.text.clone())),
                    _ => None,
                })
                .collect();
            let v = Some("hi書".to_string());
            if pasted != [None, None, None, v, None, None] {
                return Err(format!("the keys carried {pasted:?}"));
            }
            if value().as_deref() != Some("hi書hi書") {
                return Ok(Progress::Wait);
            }
            smoke.mark.set(smoke.trace.sent.borrow().len());
            action(smoke, c"paste:");
            smoke.stage.set(3);
            Ok(Progress::Wait)
        }
        _ => {
            if value().as_deref() != Some("hi書hi書hi書") {
                return Ok(Progress::Wait);
            }
            let sent = smoke.trace.sent.borrow();
            let paste = sent.get(smoke.mark.get()..).and_then(<[_]>::first).map(|(_, kind)| kind);
            match paste {
                Some(InputKind::Clipboard(c))
                    if c.command == ClipboardCommand::Paste && c.text.as_deref() == Some("hi書") =>
                {
                    Ok(Progress::Done)
                }
                other => Err(format!("the Edit menu's Paste sent {other:?}")),
            }
        }
    }
}

/// The cursor requests since `mark`: each kind and what the view shows.
fn cursors_since(smoke: &Smoke) -> Vec<(desen_frame::Cursor, Shown)> {
    smoke.trace.cursors.borrow().get(smoke.mark.get()..).map(<[_]>::to_vec).unwrap_or_default()
}

/// The Pages panel's page, at 1280 × 800 points.
const PAGE: Point = Point { x: 120.0, y: 43.0 };

/// The cursor follows the pointer (09 §5.8, schema/03 P3–P5): over the
/// page item the core asks for `pointer` and over the text field for
/// `i-beam`, and the view shows AppKit's own pointing hand and I-beam for
/// them.
fn cursor(smoke: &Smoke) -> Result<Progress, String> {
    use desen_frame::Cursor;
    match smoke.stage.get() {
        0 => {
            smoke.mark.set(smoke.trace.cursors.borrow().len());
            mouse(smoke, c"mouseMoved:", MOUSE_MOVED, PAGE)?;
            smoke.stage.set(1);
            Ok(Progress::Wait)
        }
        1 => {
            let seen = cursors_since(smoke);
            if seen.is_empty() {
                return Ok(Progress::Wait);
            }
            if seen != [(Cursor::Pointer, Shown::Native(Native::PointingHand))] {
                return Err(format!("over the page the cursors were {seen:?}"));
            }
            mouse(smoke, c"mouseMoved:", MOUSE_MOVED, FIELD)?;
            smoke.stage.set(2);
            Ok(Progress::Wait)
        }
        _ => {
            let seen = cursors_since(smoke);
            if seen.len() < 2 {
                return Ok(Progress::Wait);
            }
            if seen[1..] != [(Cursor::IBeam, Shown::Native(Native::IBeam))] {
                return Err(format!("over the field the cursors were {seen:?}"));
            }
            let shown = smoke.view.with_state(|s| s.cursor()).flatten().ok_or("the view shows no cursor")?;
            let ibeam = super::cursor::native_cursor(Native::IBeam).map_err(|e| e.to_string())?;
            if shown.as_ptr() != ibeam.as_ptr() {
                return Err("the view does not show AppKit's I-beam".into());
            }
            // A platform cursor update must restore the cached cursor even
            // when the core has not sent another request of the same kind.
            let cls = ClassRef::get(c"NSCursor").map_err(|e| e.to_string())?;
            // SAFETY: +currentCursor returns the current +0 NSCursor.
            let before: Id_ = unsafe { send(cls.as_object(), sel!(c"currentCursor"), ()) };
            // SAFETY: retain the live +0 cursor across the next cursor change.
            let before = unsafe { Id::retain(before) };
            let arrow = super::cursor::native_cursor(Native::Arrow).map_err(|e| e.to_string())?;
            super::cursor::set(&arrow);
            // SAFETY: our cursorUpdate: handler accepts a nullable NSEvent.
            unsafe {
                send::<_, ()>(
                    smoke.view.as_object(),
                    sel!(c"cursorUpdate:"),
                    (std::ptr::null_mut::<super::ffi::Object>(),),
                )
            };
            // SAFETY: as above.
            let current: Id_ = unsafe { send(cls.as_object(), sel!(c"currentCursor"), ()) };
            if let Some(before) = before {
                super::cursor::set(&before);
            }
            if current != ibeam.as_ptr() {
                return Err("cursorUpdate did not restore the cached I-beam".into());
            }
            Ok(Progress::Done)
        }
    }
}

/// The Properties panel's heading: a press there takes the focus from
/// the field and leaves the panel as it is.
const PANEL: Point = Point { x: 1120.0, y: 16.0 };

/// `NSEventType`s of the secondary button.
const RIGHT_MOUSE_DOWN: usize = 3;
const RIGHT_MOUSE_UP: usize = 4;

/// The edit menu (09 §5.10 item 4, schema/03 P7): a secondary click in the
/// focused field asks for it with the commands the field can run now (its
/// selection is empty: no Cut or Copy), and the view shows AppKit's menu
/// there without taking focus. A click elsewhere takes the focus from the
/// field; the core sends `edit-menu-close` and the menu closes.
fn menu(smoke: &Smoke) -> Result<Progress, String> {
    let menus = || smoke.trace.menus.borrow().get(smoke.mark.get()..).map(<[_]>::to_vec).unwrap_or_default();
    match smoke.stage.get() {
        0 => {
            smoke.mark.set(smoke.trace.menus.borrow().len());
            smoke.value.set(smoke.trace.requests.borrow().len() as f64);
            let at = FIELD;
            // The secondary button: `buttonNumber` 1.
            mouse(smoke, c"rightMouseDown:", RIGHT_MOUSE_DOWN, at)?;
            mouse(smoke, c"rightMouseUp:", RIGHT_MOUSE_UP, at)?;
            smoke.stage.set(1);
            Ok(Progress::Wait)
        }
        1 => {
            let seen = menus();
            if seen.is_empty() {
                return Ok(Progress::Wait);
            }
            let open = smoke.view.with_state(|s| s.edit_menu_open()).unwrap_or(false);
            if seen != [MenuEvent::Shown(vec![EditCommand::Paste, EditCommand::SelectAll])] || !open {
                return Err(format!("the edit menu went {seen:?}, open {open}"));
            }
            if smoke.app.is_active() {
                return Err("showing the edit menu activated the app".into());
            }
            mouse(smoke, c"mouseDown:", LEFT_MOUSE_DOWN, PANEL)?;
            mouse(smoke, c"mouseUp:", LEFT_MOUSE_UP, PANEL)?;
            smoke.stage.set(2);
            Ok(Progress::Wait)
        }
        _ => {
            let seen = menus();
            if seen.len() < 2 {
                return Ok(Progress::Wait);
            }
            if seen[1] != MenuEvent::Closed(false)
                || smoke.view.with_state(|s| s.edit_menu_open()) != Some(false)
            {
                return Err(format!("the edit menu went {seen:?}"));
            }
            let requests = smoke.trace.requests.borrow();
            let since = requests.get(smoke.value.get() as usize..).unwrap_or_default();
            if !since.iter().any(|r| matches!(r, ShellRequest::EditMenuClose)) {
                return Err("the menu closed without edit-menu-close".into());
            }
            Ok(Progress::Done)
        }
    }
}

/// How many times each kind of present is measured.
const PRESENTS: usize = 20;

/// The median and the largest of some times.
fn median_max(mut times: Vec<f64>) -> (f64, f64) {
    times.sort_by(f64::total_cmp);
    (times[times.len() / 2], times[times.len() - 1])
}

/// The frames so far added up to the last one in the layer's buffer, and
/// what presenting a frame costs the main thread, the Core Animation
/// commit included: the last frame presented again with full damage and
/// with a 64 × 64 px damage, each [`PRESENTS`] times. The layer then still
/// shows the frame exactly.
fn present(smoke: &Smoke) -> Result<Progress, String> {
    let image = smoke.view.with_state(|s| s.frame_image()).flatten().ok_or("no frame")?;
    // After frames that each copied only their damage into one buffer or
    // another, the layer still shows the last frame exactly.
    // SAFETY: the view's layer is live and its contents are our frame.
    let shown = unsafe { quartz::shown(smoke.view.layer()) }.ok_or("the layer shows no image")?;
    if shown.bytes[..] != image.bytes[..] {
        return Err("the buffers' damage did not add up to the frame".into());
    }
    let (width, height) = (image.width as u32, image.height as u32);
    let full = desen_shell::pixels::PixelRect { x: 0, y: 0, width, height };
    let small = desen_shell::pixels::PixelRect { x: width / 2, y: height / 2, width: 64, height: 64 };
    let measure = |damage| -> Result<String, String> {
        let times: Vec<(f64, f64)> = (0..PRESENTS)
            .map(|_| smoke.view.present_again(&[damage]).ok_or_else(|| "cannot present".to_string()))
            .collect::<Result<_, _>>()?;
        let (presented, _) = median_max(times.iter().map(|t| t.0).collect());
        let (committed, most) = median_max(times.iter().map(|t| t.1).collect());
        Ok(format!("median {presented:.2} ms, {committed:.2} ms committed (max {most:.2} ms)"))
    };
    let full_times = measure(full)?;
    let small_times = measure(small)?;
    report(&format!(
        "smoke: present: {width}x{height} px, full damage: {full_times}; 64x64 px damage: {small_times}"
    ));
    // SAFETY: the view's layer is live and its contents are our frame.
    let shown = unsafe { quartz::shown(smoke.view.layer()) }.ok_or("the layer shows no image")?;
    if shown.bytes[..] != image.bytes[..] {
        return Err("after presenting again the layer does not show the frame".into());
    }
    Ok(Progress::Done)
}

/// The environment follows the platform (09 §4.5): a change the view
/// hears of has it read everything again (a locale change, posted here as
/// the system posts it), and a new appearance of the window goes to the
/// core as the color scheme, then back.
fn settings(smoke: &Smoke) -> Result<Progress, String> {
    use desen_frame::ColorScheme;
    let scheme = || smoke.view.with_state(|s| s.environment()).flatten().map(|e| e.color_scheme);
    match smoke.stage.get() {
        0 => {
            let read = smoke.trace.readings.borrow().len();
            super::settings::post_locale_change();
            if smoke.trace.readings.borrow().len() == read {
                return Err("a locale change was not read".into());
            }
            let before = scheme().ok_or("no launch")?;
            smoke.flag.set(before == ColorScheme::Dark);
            smoke.window.set_appearance(Some(before != ColorScheme::Dark));
            smoke.stage.set(1);
            Ok(Progress::Wait)
        }
        1 => {
            let flipped = if smoke.flag.get() { ColorScheme::Light } else { ColorScheme::Dark };
            if scheme() != Some(flipped) {
                return Ok(Progress::Wait);
            }
            smoke.window.set_appearance(None);
            smoke.stage.set(2);
            Ok(Progress::Wait)
        }
        _ => {
            let back = if smoke.flag.get() { ColorScheme::Dark } else { ColorScheme::Light };
            Ok(if scheme() == Some(back) { Progress::Done } else { Progress::Wait })
        }
    }
}

/// One scroll event: a mouse-wheel notch of `dy` lines, or a trackpad
/// movement of `dy` px with Quartz's gesture and momentum phases.
struct Scroll {
    dy: i32,
    trackpad: bool,
    phase: i64,
    momentum: i64,
}

/// Scroll events made the way the system makes them (a Quartz event with
/// its continuous, phase and momentum fields, then `eventWithCGEvent:`)
/// pan the canvas: a wheel notch, then a trackpad gesture with its end
/// and inertia. They reach the view's `scrollWheel:`: an event made from a
/// Quartz event belongs to no window, and AppKit's window dispatch would
/// hit-test its screen position as a window position.
fn scroll(smoke: &Smoke) -> Result<Progress, String> {
    use quartz::{
        CG_MOMENTUM_BEGIN, CG_MOMENTUM_CONTINUE, CG_MOMENTUM_END, CG_SCROLL_BEGAN, CG_SCROLL_CHANGED,
        CG_SCROLL_ENDED,
    };
    if smoke.stage.get() == 0 {
        smoke.mark.set(smoke.trace.sent.borrow().len());
        smoke.value.set(smoke.trace.frames.borrow().len() as f64);
        let before = smoke.view.with_state(|s| s.frame_image()).flatten().ok_or("no frame")?;
        *smoke.before.borrow_mut() = before.bytes.to_vec();
        let pad = |dy, phase, momentum| Scroll { dy, trackpad: true, phase, momentum };
        let events = [
            Scroll { dy: -1, trackpad: false, phase: 0, momentum: 0 },
            pad(-4, CG_SCROLL_BEGAN, 0),
            pad(-6, CG_SCROLL_CHANGED, 0),
            pad(-6, CG_SCROLL_CHANGED, 0),
            pad(-6, CG_SCROLL_CHANGED, 0),
            pad(0, CG_SCROLL_ENDED, 0),
            pad(-8, 0, CG_MOMENTUM_BEGIN),
            pad(-4, 0, CG_MOMENTUM_CONTINUE),
            pad(0, 0, CG_MOMENTUM_END),
        ];
        let view = smoke.view.as_object();
        let point = NSPoint { x: f64::from(CANVAS.x), y: f64::from(CANVAS.y) };
        // SAFETY: the view is live and in the window; main thread.
        let location = unsafe { appkit::view_point_to_window(view, point) };
        let global = smoke.window.point_to_display(location).ok_or("no screen")?;
        for e in events {
            let cg = quartz::scroll_event(global, e.dy, e.trackpad, e.phase, e.momentum)
                .ok_or("no scroll event")?;
            // SAFETY: `cg` is a live CGEvent.
            let event = unsafe { NSEvent::from_cg(cg.as_ptr()) }.map_err(|e| e.to_string())?;
            // SAFETY: `scrollWheel:` takes one NSEvent.
            unsafe { send::<_, ()>(view, sel!(c"scrollWheel:"), (event.as_object(),)) };
        }
        smoke.stage.set(1);
        return Ok(Progress::Wait);
    }
    let Some(inputs) = answered(smoke, smoke.mark.get()) else { return Ok(Progress::Wait) };
    let wheels: Vec<(Option<GesturePhase>, bool, f32, WheelSource, WheelUnit, bool)> = inputs
        .iter()
        .filter_map(|(_, kind, consumed)| match kind {
            InputKind::Wheel(w) => Some((w.phase, w.momentum, w.delta.y, w.source, w.unit, *consumed)),
            _ => None,
        })
        .collect();
    use GesturePhase::{Begin, Change, End};
    let shape: Vec<(Option<GesturePhase>, bool)> = wheels.iter().map(|w| (w.0, w.1)).collect();
    let expected = [
        (None, false),
        (Some(Begin), false),
        (Some(Change), false),
        (Some(Change), false),
        (Some(Change), false),
        (Some(End), false),
        (None, true),
        (None, true),
    ];
    if shape != expected {
        return Err(format!("the wheel inputs were {wheels:?}"));
    }
    if (wheels[0].3, wheels[0].4) != (WheelSource::Mouse, WheelUnit::Line) || wheels[0].2 <= 0.0 {
        return Err(format!("the notch came as {:?}", wheels[0]));
    }
    if wheels[1..].iter().any(|w| (w.3, w.4) != (WheelSource::Trackpad, WheelUnit::Px)) {
        return Err(format!("the trackpad came as {wheels:?}"));
    }
    if wheels[5].2 != 0.0 {
        return Err(format!("the end moved: {:?}", wheels[5]));
    }
    if let Some(w) = wheels.iter().find(|w| !w.5) {
        return Err(format!("the canvas did not take {w:?}"));
    }
    // A window-less event's screen position lands where it was aimed.
    let misplaced = inputs.iter().find_map(|(_, kind, _)| match kind {
        InputKind::Wheel(w)
            if (w.position.x - CANVAS.x).abs() > 0.5 || (w.position.y - CANVAS.y).abs() > 0.5 =>
        {
            Some(w.position)
        }
        _ => None,
    });
    if let Some(at) = misplaced {
        return Err(format!("a scroll aimed at {CANVAS:?} arrived at {at:?}"));
    }
    let frames = smoke.trace.frames.borrow();
    if frames.len() <= smoke.value.get() as usize {
        return Ok(Progress::Wait);
    }
    drop(frames);
    let after = smoke.view.with_state(|s| s.frame_image()).flatten().ok_or("no frame")?;
    if after.bytes[..] == smoke.before.borrow()[..] {
        return Err("the canvas did not move".into());
    }
    Ok(Progress::Done)
}

/// A new content size is shown at once: when `setContentSize:` returns,
/// the layer already holds a frame of the new size in device pixels, made
/// with full damage, and the core has the new viewport; nothing was shown
/// stretched in between. Reports how long the synchronous tick took.
fn resize(smoke: &Smoke) -> Result<Progress, String> {
    let (width, height) = (900.0, 560.0);
    let frames = smoke.trace.frames.borrow().len();
    let started = smoke.now();
    smoke.window.set_content_size(super::objc::NSSize { width, height });
    let took = smoke.now() - started;
    let scale = smoke.window.backing_scale();
    let size = ((width * scale).round() as usize, (height * scale).round() as usize);
    // SAFETY: the view's layer is live and its contents are our CGImage.
    let shown = unsafe { quartz::shown(smoke.view.layer()) }.ok_or("the layer shows no image")?;
    if (shown.width, shown.height) != size {
        return Err(format!(
            "after the resize the layer shows {}x{}, not {size:?}",
            shown.width, shown.height
        ));
    }
    let records = smoke.trace.frames.borrow();
    let last = records.get(frames..).and_then(<[_]>::last).ok_or("the resize made no frame")?;
    let full = desen_shell::pixels::PixelRect { x: 0, y: 0, width: size.0 as u32, height: size.1 as u32 };
    if (last.width as usize, last.height as usize) != size || last.damage != [full] {
        return Err(format!(
            "the resize's frame is {}x{} with damage {:?}",
            last.width, last.height, last.damage
        ));
    }
    let environment = smoke.view.with_state(|s| s.environment()).flatten().ok_or("no launch")?;
    if (environment.viewport.width, environment.viewport.height) != (width, height) {
        return Err(format!("the core has the viewport {:?}", environment.viewport));
    }
    report(&format!("smoke: resize: the tick at {}x{} px took {took:.1} ms", size.0, size.1));
    Ok(Progress::Done)
}

/// Closes the window as its Close item does: the view has invalidated its
/// display link and timer and released the engine by the time
/// `performClose:` returns, the run stops, and `main` checks that the
/// view's state was freed. With `quit`, quits through `terminate:`
/// instead, which exits at once (stored values are already on disk).
fn end(smoke: &Smoke) -> Result<Progress, String> {
    smoke.stop_timers();
    match smoke.end {
        SmokeEnd::Close => {
            smoke.window.perform_close();
            let (link, timer, engine) = smoke.view.alive_parts();
            if link || timer || engine {
                return Err(format!("after the close: link {link}, timer {timer}, engine {engine}"));
            }
        }
        SmokeEnd::Quit => smoke.app.terminate(),
    }
    Ok(Progress::Done)
}
