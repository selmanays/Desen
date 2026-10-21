//! A view's ticks and frames as every Apple shell runs them (07 §2.3,
//! 09 §4.8): a display link for a tick owed at a vsync, a timer for one
//! owed at a time, and the frames shown in the view's layer through
//! reused IOSurfaces ([`super::surface`]). Only how the display link is
//! made differs between AppKit and UIKit.

use std::cell::RefCell;

use desen_shell::pixels::PixelRect;
use desen_shell_native::driver::Driver;
use desen_shell_native::session::Ticked;
use desen_shell_native::ticks::Wake;

use super::ffi::{self, Object};
use super::foundation::{NSDate, NSRunLoop, NSTimer};
use super::objc::{Error, Id, Message, Sel, sel, send, to_bool};
use super::surface::{self, Presenter};

/// A repeating timer whose fire date the view sets; the interval only
/// matters if nothing resets it.
const TIMER_INTERVAL_S: f64 = 3600.0;

/// While replies that arrive off the main thread are outstanding, the
/// view takes them in at least this often (ms).
pub const POLL_MS: f64 = 8.0;

/// The display link, the timer and the buffers of one view.
pub struct Frames {
    presenter: RefCell<Presenter>,
    link: RefCell<Option<Id<Object>>>,
    timer: RefCell<Option<Id<NSTimer>>>,
}

impl Default for Frames {
    fn default() -> Self {
        Frames::new()
    }
}

impl Frames {
    pub fn new() -> Frames {
        Frames {
            presenter: RefCell::new(Presenter::new()),
            link: RefCell::new(None),
            timer: RefCell::new(None),
        }
    }

    /// Ticks from `link`, a display link the platform made for the view,
    /// paused until a tick is owed at a vsync, and from a timer that sends
    /// `timer` to `target`. Both run in the main run loop's common modes.
    ///
    /// # Safety
    /// `link` is a `CADisplayLink`; `target` is live and its `timer`
    /// method takes one object. Main thread.
    pub unsafe fn start(&self, link: Id<Object>, target: *mut Object, timer: Sel) -> Result<(), Error> {
        let main = NSRunLoop::main()?;
        // SAFETY: `-setPaused:` takes BOOL; `-addToRunLoop:forMode:` takes
        // (NSRunLoop *, NSRunLoopMode), the mode an immutable global.
        unsafe {
            send::<_, ()>(link.as_ptr(), sel!(c"setPaused:"), (to_bool(true),));
            send::<_, ()>(
                link.as_ptr(),
                sel!(c"addToRunLoop:forMode:"),
                (main.as_object(), ffi::NSRunLoopCommonModes),
            );
        }
        // SAFETY: the caller vouches for `target` and its method.
        let repeating = unsafe { NSTimer::repeating(TIMER_INTERVAL_S, target, timer)? };
        repeating.set_fire_date(&*NSDate::distant_future()?);
        main.add_common(&repeating);
        *self.link.borrow_mut() = Some(link);
        *self.timer.borrow_mut() = Some(repeating);
        Ok(())
    }

    /// Stops both: the display link lets go of its target.
    pub fn stop(&self) {
        let link = self.link.borrow_mut().take();
        let timer = self.timer.borrow_mut().take();
        if let Some(link) = link {
            // SAFETY: `-[CADisplayLink invalidate]` takes nothing.
            unsafe { send::<_, ()>(link.as_ptr(), sel!(c"invalidate"), ()) };
        }
        if let Some(timer) = timer {
            timer.invalidate();
        }
    }

    /// Whether the display link and the timer are there.
    pub fn running(&self) -> (bool, bool) {
        (self.link.borrow().is_some(), self.timer.borrow().is_some())
    }

    /// The display link, while there is one.
    pub fn link(&self) -> Option<Id<Object>> {
        self.link.borrow().clone()
    }

    /// Sends `tick` now and shows its frame in `layer`; returns the tick
    /// for the platform to act on, `None` while the session is borrowed
    /// further up the stack or gone. The damage goes into a buffer while
    /// the session's pixels are at hand; Quartz sees it once the session
    /// is free. `report` tells of the session's problems and of a frame
    /// that could not be shown.
    ///
    /// # Safety
    /// `layer` is the view's own live CALayer, or NULL to show nothing;
    /// main thread.
    pub unsafe fn tick(&self, driver: &Driver, layer: *mut Object, report: &dyn Fn(&str)) -> Option<Ticked> {
        let now = driver.now();
        let (ticked, buffer, problems) = driver.with_session(|session| {
            let ticked = session.tick(now);
            let buffer = ticked.frame.as_ref().filter(|f| !f.damage.is_empty()).map(|f| {
                self.presenter.borrow_mut().prepare(session.pixels(), session.frame_size(), &f.damage)
            });
            (ticked, buffer, session.take_problems())
        })?;
        for problem in problems {
            report(&problem.0);
        }
        match buffer {
            // SAFETY: the caller vouches for the layer.
            Some(Ok(index)) => unsafe { self.show(layer, index, ticked.density, report) },
            Some(Err(e)) => report(&format!("cannot show the frame: {e}")),
            None => {}
        }
        Some(ticked)
    }

    /// Presents the last frame again as a frame with `damage`; `None` when
    /// nothing could be presented. The layer keeps showing the same frame.
    ///
    /// # Safety
    /// As for [`Frames::tick`].
    pub unsafe fn present_again(
        &self,
        driver: &Driver,
        layer: *mut Object,
        damage: &[PixelRect],
        report: &dyn Fn(&str),
    ) -> Option<()> {
        let (prepared, density) = driver.with_session(|session| {
            let prepared =
                self.presenter.borrow_mut().prepare(session.pixels(), session.frame_size(), damage);
            (prepared, session.frame_density())
        })?;
        // SAFETY: the caller vouches for the layer.
        unsafe { self.show(layer, prepared.ok()?, density, report) };
        Some(())
    }

    /// Shows a prepared buffer in the layer. No borrow is held across
    /// Quartz.
    ///
    /// # Safety
    /// As for [`Frames::tick`].
    unsafe fn show(&self, layer: *mut Object, index: usize, density: f64, report: &dyn Fn(&str)) {
        let Some(shown) = self.presenter.borrow_mut().take_shown(index) else { return };
        if layer.is_null() {
            return;
        }
        // SAFETY: the caller vouches for the live layer and the main
        // thread; the surface is retained for the call.
        if let Err(e) = unsafe { surface::show(layer, &shown, density) } {
            report(&format!("cannot show the frame: {e}"));
        }
    }

    /// Arms the display link and the timer for the next tick the session
    /// owes; while `busy` (replies arriving off the main thread), within
    /// [`POLL_MS`]. A session borrowed further up the stack is scheduled by
    /// that caller; a closed one ticks no more.
    pub fn schedule(&self, driver: &Driver, busy: bool, report: &dyn Fn(&str)) {
        let now = driver.now();
        let Some(mut wake) = driver.with_session(|s| s.wake(now)) else { return };
        if busy {
            let poll = now + POLL_MS;
            wake = match wake {
                Wake::Idle => Wake::At(poll),
                Wake::At(due) => Wake::At(due.min(poll)),
                other => other,
            };
        }
        let link = self.link.borrow().clone();
        let timer = self.timer.borrow().clone();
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
}
