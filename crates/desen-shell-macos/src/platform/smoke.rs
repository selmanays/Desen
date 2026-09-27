//! `--smoke`: the app checks its own window and ends by itself.
//!
//! The run is an app that is never activated (its activation policy is
//! "prohibited": no Dock icon, no menu bar, no focus): its window comes to
//! the front without taking focus from the user. A timer walks a list
//! of steps; a step waits, passes or fails. A failure, or a step still
//! waiting at the deadline, reports on stderr and exits with 1. The last
//! step closes the window (or quits), and `main` then checks that the
//! view's state was freed. The checks expect the repository's playground
//! package.

use std::cell::{Cell, RefCell};
use std::ffi::{CStr, c_void};
use std::rc::Rc;
use std::sync::OnceLock;

use desen_frame::{Os, ShellKind};

use super::appkit::{self, NSApplication, NSWindow};
use super::foundation::{NSDate, NSRunLoop, NSTimer};
use super::objc::NSRect;
use super::objc::{
    ClassBuilder, ClassRef, Error, Id, MainThread, Message, NSPoint, Sel, autoreleasepool, ivar_offset,
    method, object_type, sel, send, send_super,
};
use super::quartz;
use super::view::{DesenView, Trace};
use crate::args::SmokeEnd;
use crate::frame_bytes::{BITMAP_INFO, BITS_PER_COMPONENT, BITS_PER_PIXEL};
use crate::runtime::clock::Clock;
use crate::runtime::report;

object_type!(DesenSmoke);

const STATE_IVAR: &CStr = c"desenSmoke";
const STEP_INTERVAL_S: f64 = 0.016;
const DEADLINE_S: f64 = 15.0;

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
    timers: RefCell<Vec<Id<NSTimer>>>,
}

impl Smoke {
    fn now(&self) -> f64 {
        self.clock.borrow_mut().now()
    }

    fn step_name(&self) -> &'static str {
        self.steps.get(self.index.get()).map_or("end", |(name, _)| name)
    }

    fn stop_timers(&self) {
        for timer in self.timers.borrow_mut().drain(..) {
            timer.invalidate();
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
        timers: RefCell::new(Vec::new()),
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
        smoke.timers.borrow_mut().extend([step, deadline]);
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
            }
            Err(message) => {
                report(&format!("smoke: {name}: {message}"));
                std::process::exit(1);
            }
        }
    })
}

extern "C" fn smoke_deadline(this: Id_, _cmd: Sel, _timer: Id_) {
    let name = state_of(this).map_or("start", Smoke::step_name);
    report(&format!("smoke: {name}: still waiting after {DEADLINE_S} s"));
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
    vec![("shown", shown), ("launched", launched), ("presented", presented), ("end", end)]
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
    let format = (shown.bits_per_component, shown.bits_per_pixel, shown.bytes_per_row, shown.bitmap_info);
    if format != (BITS_PER_COMPONENT, BITS_PER_PIXEL, shown.width * 4, BITMAP_INFO) || !shown.srgb {
        return Err(format!("the image format is {format:?}, sRGB {}", shown.srgb));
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

/// Closes the window (the view stops the app and `main` checks that the
/// state was freed), or quits through `terminate:`.
fn end(smoke: &Smoke) -> Result<Progress, String> {
    smoke.stop_timers();
    match smoke.end {
        SmokeEnd::Close => smoke.window.perform_close(),
        SmokeEnd::Quit => smoke.app.terminate(),
    }
    Ok(Progress::Done)
}
