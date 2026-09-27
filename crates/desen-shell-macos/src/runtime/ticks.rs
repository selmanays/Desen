//! When the shell ticks (07 §2.3, 09 §4.8): at the first vsync after any
//! other message, at every due time the core reports or the first vsync
//! after it, and at every vsync while the core asks for one. A window that
//! cannot show frames gets no vsync; then timers stand in, TEST_FRAME apart
//! for continuous work (07 §2.3 item 4).

#![forbid(unsafe_code)]

use desen_frame::Schedule;

/// TEST_FRAME (07 §17): the tick interval of a host without vsync.
pub const TEST_FRAME_MS: f64 = 16.0;

/// What the shell arms next.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Wake {
    /// Run the display link: a tick is owed at the next vsync.
    Vsync,
    /// A timer at this time (epoch ms). With vsync available it only
    /// restarts the display link, whose next vsync then ticks.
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
    last_tick: Option<f64>,
    /// Whether vsyncs arrive: false while the window cannot show frames.
    vsync_available: bool,
}

impl Default for TickPlanner {
    fn default() -> Self {
        TickPlanner::new()
    }
}

impl TickPlanner {
    pub fn new() -> Self {
        TickPlanner { dirty: false, vsync: false, due: None, last_tick: None, vsync_available: true }
    }

    /// A message other than a tick went to the core.
    pub fn message(&mut self) {
        self.dirty = true;
    }

    /// A tick at `t` answered with `schedule`.
    pub fn ticked(&mut self, t: f64, schedule: Schedule) {
        self.dirty = false;
        self.vsync = schedule.vsync;
        self.due = schedule.due.filter(|d| d.is_finite());
        self.last_tick = Some(t);
    }

    /// Whether vsyncs arrive. Without them [`TickPlanner::wake`] plans
    /// timers only.
    pub fn set_vsync_available(&mut self, available: bool) {
        self.vsync_available = available;
    }

    pub fn vsync_available(&self) -> bool {
        self.vsync_available
    }

    /// Whether a tick is owed at `now`.
    pub fn owed(&self, now: f64) -> bool {
        self.dirty || self.vsync || self.due.is_some_and(|d| d <= now)
    }

    /// Whether the display link should run at `now`.
    pub fn wants_vsync(&self, now: f64) -> bool {
        self.vsync_available && self.owed(now)
    }

    /// The core's earliest pending timer.
    pub fn due(&self) -> Option<f64> {
        self.due
    }

    /// What to arm at `now`.
    pub fn wake(&self, now: f64) -> Wake {
        if self.vsync_available {
            return if self.owed(now) { Wake::Vsync } else { self.due.map_or(Wake::Idle, Wake::At) };
        }
        if self.dirty || self.due.is_some_and(|d| d <= now) {
            Wake::At(now)
        } else if self.vsync {
            Wake::At(self.last_tick.map_or(now, |t| t + TEST_FRAME_MS).max(now))
        } else {
            self.due.map_or(Wake::Idle, Wake::At)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn schedule(due: Option<f64>, vsync: bool) -> Schedule {
        Schedule { due, vsync }
    }

    /// A planner after one tick at t = 100 with `due` and `vsync`, then
    /// `message` or not.
    fn planner(due: Option<f64>, vsync: bool, message: bool, available: bool) -> TickPlanner {
        let mut p = TickPlanner::new();
        p.ticked(100.0, schedule(due, vsync));
        if message {
            p.message();
        }
        p.set_vsync_available(available);
        p
    }

    #[test]
    fn a_new_planner_waits_for_a_message() {
        let mut p = TickPlanner::new();
        assert!(!p.owed(0.0));
        assert_eq!(p.wake(0.0), Wake::Idle);
        p.message();
        assert!(p.owed(0.0) && p.wants_vsync(0.0));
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
            let p = planner(due, vsync, message, true);
            assert_eq!((p.wake(150.0), p.owed(150.0)), (wake, owed), "{due:?} {vsync} {message}");
            assert_eq!(p.wants_vsync(150.0), owed);
        }
    }

    #[test]
    fn wakes_by_timer_without_vsync() {
        // No vsync can fire: a message or a due time that has come ticks at
        // once, continuous work every TEST_FRAME.
        let cases = [
            (None, false, false, Wake::Idle),
            (None, false, true, Wake::At(150.0)),
            (None, true, false, Wake::At(150.0)),
            (Some(200.0), false, false, Wake::At(200.0)),
            (Some(120.0), false, false, Wake::At(150.0)),
            (Some(200.0), true, false, Wake::At(150.0)),
        ];
        for (due, vsync, message, wake) in cases {
            let p = planner(due, vsync, message, false);
            assert_eq!(p.wake(150.0), wake, "{due:?} {vsync} {message}");
            assert!(!p.wants_vsync(150.0));
        }
        let p = planner(None, true, false, false);
        assert_eq!(p.wake(105.0), Wake::At(116.0), "TEST_FRAME after the last tick");
    }

    #[test]
    fn a_tick_clears_what_it_answered() {
        let mut p = planner(None, false, true, true);
        p.ticked(160.0, schedule(Some(900.0), false));
        assert!(!p.owed(160.0));
        assert_eq!(p.due(), Some(900.0));
        assert_eq!(p.wake(160.0), Wake::At(900.0));
        assert!(p.owed(900.0));
    }
}
