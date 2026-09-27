//! When the shell ticks (07 §2.3, 09 §4.8): at the first vsync after any
//! other message, at every due time the core reports or the first vsync
//! after it, and at every vsync while the core asks for one.
//!
//! While the app is suspended (its window cannot be seen, 09 §4.5 item 5)
//! the shell sends no tick for continuous work or due times (07 §2.3 item
//! 5, §12 item 4): no vsync comes for a hidden window, and rendering it
//! would only spend the battery. A message still ticks, at once, so its
//! task runs, `lifecycle.suspend` among them. This is what the web shell
//! does for a hidden page. After the return the first tick runs the late
//! timers.

#![forbid(unsafe_code)]

use desen_frame::Schedule;

/// What the shell arms next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wake {
    /// Run the display link: a tick is owed at the next vsync.
    Vsync,
    /// A timer at this time (epoch ms). While the window shows it only
    /// restarts the display link, whose next vsync then ticks; while the
    /// app is suspended it ticks.
    At(f64),
    /// Nothing is owed until another message.
    Idle,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TickPlanner {
    /// A message went to the core since the last tick.
    dirty: bool,
    /// The core asked for a tick at the next vsync.
    vsync: bool,
    due: Option<f64>,
    /// The app is suspended: its window cannot be seen.
    suspended: bool,
}

impl Default for TickPlanner {
    fn default() -> Self {
        TickPlanner::new()
    }
}

impl TickPlanner {
    pub fn new() -> Self {
        TickPlanner { dirty: false, vsync: false, due: None, suspended: false }
    }

    /// A message other than a tick went to the core.
    pub fn message(&mut self) {
        self.dirty = true;
    }

    /// A tick answered with `schedule`.
    pub fn ticked(&mut self, schedule: Schedule) {
        self.dirty = false;
        self.vsync = schedule.vsync;
        self.due = schedule.due.filter(|d| d.is_finite());
    }

    pub fn set_suspended(&mut self, suspended: bool) {
        self.suspended = suspended;
    }

    pub fn suspended(&self) -> bool {
        self.suspended
    }

    /// Whether a tick is owed at `now` by the rules of 07 §2.3 item 1,
    /// suspended or not.
    pub fn owed(&self, now: f64) -> bool {
        self.dirty || self.vsync || self.due.is_some_and(|d| d <= now)
    }

    /// Whether a callback at `now` ticks: a display-link callback
    /// (`vsync`) or the timer's. While the window shows, a vsync ticks
    /// when a tick is owed and the timer only restarts the display link.
    /// While suspended either ticks for a message and nothing else does.
    pub fn ticks(&self, now: f64, vsync: bool) -> bool {
        if self.suspended { self.dirty } else { vsync && self.owed(now) }
    }

    /// The core's earliest pending timer.
    pub fn due(&self) -> Option<f64> {
        self.due
    }

    /// What to arm at `now`.
    pub fn wake(&self, now: f64) -> Wake {
        if self.suspended {
            return if self.dirty { Wake::At(now) } else { Wake::Idle };
        }
        if self.owed(now) { Wake::Vsync } else { self.due.map_or(Wake::Idle, Wake::At) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schedule(due: Option<f64>, vsync: bool) -> Schedule {
        Schedule { due, vsync }
    }

    /// A planner after one tick with `due` and `vsync`, then `message` or
    /// not, `suspended` or not.
    fn planner(due: Option<f64>, vsync: bool, message: bool, suspended: bool) -> TickPlanner {
        let mut p = TickPlanner::new();
        p.ticked(schedule(due, vsync));
        if message {
            p.message();
        }
        p.set_suspended(suspended);
        p
    }

    #[test]
    fn a_new_planner_waits_for_a_message() {
        let mut p = TickPlanner::new();
        assert!(!p.owed(0.0) && !p.suspended());
        assert_eq!(p.wake(0.0), Wake::Idle);
        p.message();
        assert!(p.owed(0.0) && p.ticks(0.0, true) && !p.ticks(0.0, false));
        assert_eq!(p.wake(0.0), Wake::Vsync);
    }

    #[test]
    fn wakes_with_vsync() {
        // (due, vsync, message) at now = 150 → wake, owed.
        let cases = [
            (None, false, false, Wake::Idle, false),
            (None, false, true, Wake::Vsync, true),
            (None, true, false, Wake::Vsync, true),
            (Some(200.0), false, false, Wake::At(200.0), false),
            (Some(150.0), false, false, Wake::Vsync, true),
            (Some(120.0), false, false, Wake::Vsync, true),
            (Some(200.0), false, true, Wake::Vsync, true),
            (Some(f64::NAN), false, false, Wake::Idle, false),
        ];
        for (due, vsync, message, wake, owed) in cases {
            let p = planner(due, vsync, message, false);
            assert_eq!((p.wake(150.0), p.owed(150.0)), (wake, owed), "{due:?} {vsync} {message}");
            assert_eq!(p.ticks(150.0, true), owed, "a vsync ticks when one is owed");
            assert!(!p.ticks(150.0, false), "the timer only restarts the display link");
        }
    }

    #[test]
    fn a_suspended_app_ticks_only_for_messages() {
        // No vsync comes for a hidden window: a message ticks at once by
        // the timer; continuous work and due times wait for the return.
        let cases = [
            (None, false, false, Wake::Idle, false),
            (None, false, true, Wake::At(150.0), true),
            (None, true, false, Wake::Idle, false),
            (Some(200.0), false, false, Wake::Idle, false),
            (Some(120.0), false, false, Wake::Idle, false),
            (Some(120.0), true, true, Wake::At(150.0), true),
        ];
        for (due, vsync, message, wake, ticks) in cases {
            let p = planner(due, vsync, message, true);
            assert_eq!(p.wake(150.0), wake, "{due:?} {vsync} {message}");
            assert_eq!((p.ticks(150.0, false), p.ticks(150.0, true)), (ticks, ticks), "{due:?} {vsync}");
        }
    }

    #[test]
    fn the_return_ticks_what_waited() {
        // Suspended with continuous work and a due time that passed: the
        // return owes a tick at the next vsync, which runs the late timer.
        let mut p = planner(Some(120.0), true, false, true);
        assert_eq!(p.wake(500.0), Wake::Idle);
        p.set_suspended(false);
        p.message();
        assert_eq!(p.wake(500.0), Wake::Vsync);
        assert!(p.ticks(500.0, true));
        p.ticked(schedule(Some(900.0), false));
        assert_eq!(p.wake(500.0), Wake::At(900.0));
    }

    #[test]
    fn a_tick_clears_what_it_answered() {
        let mut p = planner(None, false, true, false);
        p.ticked(schedule(Some(900.0), false));
        assert!(!p.owed(160.0));
        assert_eq!(p.due(), Some(900.0));
        assert_eq!(p.wake(160.0), Wake::At(900.0));
        assert!(p.owed(900.0));
        let mut p = planner(None, false, true, true);
        p.ticked(schedule(Some(900.0), true));
        assert!(!p.ticks(160.0, false), "suspended, the tick answered the message");
    }
}
