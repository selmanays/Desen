//! One window's engine as its view drives it from the platform's
//! callbacks: the [`Session`], the clock its messages read and the queue
//! of what arrives while the session is busy.
//!
//! Reentrancy: the platform may call back into the view while the view
//! is inside a call into the platform. No borrow of the session is held
//! across such a call; a message that finds the session borrowed is
//! queued and delivered when it is free, never a panic.
//!
//! Close is final from its first call. From then on nothing is queued,
//! delivered or run, and nothing computed meanwhile is handed out. The
//! session ends exactly once, through the first close's `end`: at once
//! when it is free, otherwise as soon as the borrow further up the stack
//! is released, and at the latest when the driver is dropped. `end` runs
//! with no borrow of the driver held.

#![forbid(unsafe_code)]

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;

use desen_frame::{DataReply, InputKind, Response};

use crate::clock::Clock;
use crate::environment::{PlatformSettings, Readings};
use crate::session::Session;

/// What arrives while the session is borrowed further up the stack.
#[derive(Debug, Clone, PartialEq)]
pub enum Pending {
    Input(InputKind),
    Readings(Readings),
    Settings(PlatformSettings),
    Data(DataReply),
    Response(Response),
}

/// How the session ends: the shell's flush, problem report and drop.
pub type End = Box<dyn FnOnce(Session)>;

pub struct Driver {
    /// `None` once the session has ended.
    session: RefCell<Option<Session>>,
    clock: RefCell<Clock>,
    pending: RefCell<VecDeque<Pending>>,
    /// Set by the first close, never cleared.
    closing: Cell<bool>,
    /// The first close's end, kept until the session is free.
    end: RefCell<Option<End>>,
}

impl Driver {
    /// The driver of a `session` opened at a time `clock` read, so the
    /// messages that follow never go back from it.
    pub fn new(session: Session, clock: Clock) -> Driver {
        Driver {
            session: RefCell::new(Some(session)),
            clock: RefCell::new(clock),
            pending: Default::default(),
            closing: Cell::new(false),
            end: RefCell::new(None),
        }
    }

    /// The message time now.
    pub fn now(&self) -> f64 {
        self.clock.borrow_mut().now()
    }

    /// Runs `f` with the session unless it is borrowed further up the
    /// stack, gone or closing. What `f` computed while a close came in is
    /// dropped, never handed out, and the session then ends.
    pub fn with_session<R>(&self, f: impl FnOnce(&mut Session) -> R) -> Option<R> {
        if self.closing.get() {
            return None;
        }
        let result = {
            let mut slot = self.session.try_borrow_mut().ok()?;
            f(slot.as_mut()?)
        };
        if self.closing.get() {
            drop(result);
            self.finish();
            return None;
        }
        Some(result)
    }

    /// Whether the engine is still there and not closing; a session
    /// borrowed further up the stack is.
    pub fn has_engine(&self) -> bool {
        !self.closing.get() && self.session.try_borrow().map(|slot| slot.is_some()).unwrap_or(true)
    }

    /// Whether a close came in: the engine is ending or gone.
    pub fn is_closing(&self) -> bool {
        self.closing.get()
    }

    /// Carries out `requests` in order while the driver is open. A close,
    /// also one that a request's own platform call brings in, leaves the
    /// rest unapplied.
    pub fn apply<T>(&self, requests: impl IntoIterator<Item = T>, mut f: impl FnMut(T)) {
        for request in requests {
            if self.closing.get() {
                return;
            }
            f(request);
        }
    }

    /// Queues a message behind any queued before it; [`Driver::drain`]
    /// delivers it. After a close nothing is queued.
    pub fn push(&self, pending: Pending) {
        if self.closing.get() {
            return;
        }
        self.pending.borrow_mut().push_back(pending);
    }

    /// Delivers what was queued, in order, while the session is free;
    /// `seen` is told of each with its time and, for an input, its id.
    /// After a close nothing more is delivered, the queue empties and the
    /// session ends.
    pub fn drain(&self, mut seen: impl FnMut(f64, &Pending, Option<u64>)) {
        loop {
            if self.closing.get() {
                let dropped = std::mem::take(&mut *self.pending.borrow_mut());
                drop(dropped);
                self.finish();
                return;
            }
            let Ok(mut slot) = self.session.try_borrow_mut() else { return };
            let Some(pending) = self.pending.borrow_mut().pop_front() else { return };
            let now = self.now();
            let Some(session) = slot.as_mut() else { continue };
            let id = match &pending {
                Pending::Input(kind) => session.input(now, kind.clone()),
                Pending::Readings(readings) => {
                    session.set_readings(now, readings.clone());
                    None
                }
                Pending::Settings(settings) => {
                    session.set_settings(now, *settings);
                    None
                }
                Pending::Data(reply) => {
                    session.reply(now, reply.clone());
                    None
                }
                Pending::Response(response) => {
                    session.response(now, response.clone());
                    None
                }
            };
            drop(slot);
            if self.closing.get() {
                continue;
            }
            seen(now, &pending, id);
        }
    }

    /// Closes for good, from the first call on: nothing more is queued,
    /// delivered or run, and the session ends through `end`, now if it is
    /// free. A later close keeps the first `end`.
    pub fn close(&self, end: impl FnOnce(Session) + 'static) {
        if self.closing.replace(true) {
            return;
        }
        *self.end.borrow_mut() = Some(Box::new(end));
        let dropped = std::mem::take(&mut *self.pending.borrow_mut());
        drop(dropped);
        self.finish();
    }

    /// After a close, once the session is free: takes it and the end and
    /// runs the end, exactly once, with no borrow held.
    fn finish(&self) {
        if !self.closing.get() {
            return;
        }
        let Ok(mut slot) = self.session.try_borrow_mut() else { return };
        let session = slot.take();
        drop(slot);
        let end = self.end.borrow_mut().take();
        if let (Some(session), Some(end)) = (session, end) {
            end(session);
        }
    }
}

impl Drop for Driver {
    /// A close whose session was never free before the driver goes still
    /// ends it here; a driver never closed lets its session drop.
    fn drop(&mut self) {
        self.finish();
    }
}

#[cfg(test)]
mod tests {
    use std::rc::Rc;

    use super::*;
    use crate::load::Archives;
    use crate::storage::DataDir;
    use crate::storage::tests::TempDir;

    fn driver(dir: &TempDir) -> Driver {
        let archives = Archives { given: None, bundled: None, build: None, app: None };
        Driver::new(Session::open(0.0, archives, DataDir::new(dir.0.clone())), Clock::new())
    }

    /// An end that counts its runs.
    fn counted() -> (Rc<Cell<u32>>, impl FnOnce(Session) + 'static) {
        let runs = Rc::new(Cell::new(0));
        let count = runs.clone();
        (runs, move |_session| count.set(count.get() + 1))
    }

    #[test]
    fn a_free_session_ends_at_the_close_and_nothing_runs_after() {
        let dir = TempDir::new("driver-close-free");
        let driver = driver(&dir);
        driver.push(Pending::Input(InputKind::SelectAll { token: None }));
        let (runs, end) = counted();
        driver.close(end);
        assert_eq!(runs.get(), 1, "the session ended at once");
        assert!(driver.is_closing() && !driver.has_engine());
        assert!(driver.with_session(|_| ()).is_none());
        driver.push(Pending::Input(InputKind::SelectAll { token: None }));
        let mut delivered = 0;
        driver.drain(|_, _, _| delivered += 1);
        assert_eq!(delivered, 0, "nothing queued before or after the close is delivered");
        let (again, end) = counted();
        driver.close(end);
        assert_eq!((runs.get(), again.get()), (1, 0), "a second close keeps the first end and runs nothing");
    }

    #[test]
    fn a_close_while_the_session_is_borrowed_ends_it_once_the_borrow_ends() {
        let dir = TempDir::new("driver-close-borrowed");
        let driver = driver(&dir);
        let (runs, end) = counted();
        let (second, other) = counted();
        let inner = driver.with_session(|_| {
            driver.close(end);
            driver.close(other);
            assert_eq!(runs.get(), 0, "not under the borrow");
            assert!(driver.with_session(|_| ()).is_none(), "a nested call is refused");
            driver.push(Pending::Input(InputKind::SelectAll { token: None }));
            assert!(!driver.has_engine());
            "computed during the close"
        });
        assert_eq!(inner, None, "what was computed while the close came in is not handed out");
        assert_eq!((runs.get(), second.get()), (1, 0), "the first end ran exactly once, after the borrow");
        let mut delivered = 0;
        driver.drain(|_, _, _| delivered += 1);
        assert_eq!(delivered, 0);
        assert!(driver.with_session(|_| ()).is_none());
    }

    #[test]
    fn a_close_during_a_delivery_stops_the_queue() {
        let dir = TempDir::new("driver-close-drain");
        let driver = driver(&dir);
        driver.push(Pending::Input(InputKind::SelectAll { token: None }));
        driver.push(Pending::Input(InputKind::SelectAll { token: None }));
        let (runs, end) = counted();
        let mut end = Some(end);
        let mut seen = 0;
        driver.drain(|_, _, _| {
            seen += 1;
            if let Some(end) = end.take() {
                driver.close(end);
            }
        });
        assert_eq!(seen, 1, "the second message is not delivered");
        assert_eq!(runs.get(), 1);
    }

    #[test]
    fn requests_after_a_close_are_not_applied() {
        let dir = TempDir::new("driver-close-requests");
        let driver = driver(&dir);
        let mut applied = Vec::new();
        driver.apply(["open", "close", "http", "url"], |request| {
            applied.push(request);
            if request == "close" {
                driver.close(drop);
            }
        });
        assert_eq!(applied, ["open", "close"], "what the tick computed before the close stays unapplied");
        driver.apply(["later"], |request| applied.push(request));
        assert_eq!(applied.len(), 2);
    }

    #[test]
    fn a_close_that_never_found_the_session_free_ends_it_at_drop() {
        let dir = TempDir::new("driver-close-drop");
        let driver = driver(&dir);
        let (runs, end) = counted();
        let held = driver.session.borrow_mut();
        driver.close(end);
        assert_eq!(runs.get(), 0, "the session was borrowed");
        drop(held);
        drop(driver);
        assert_eq!(runs.get(), 1, "the end ran when the driver went");
    }
}
