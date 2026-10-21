//! Message times: epoch milliseconds that never go back (09 §4.1 item 2).
//!
//! The wall clock can step either way (a time sync, the user setting it)
//! and a monotonic clock may stop while the Mac sleeps. A [`Clock`]
//! advances from its last reading by the monotonic clock's progress and
//! jumps forward to the wall clock whenever that is ahead. Its time then
//! never decreases, keeps running after the wall clock steps back, and
//! follows the wall clock's forward steps and the time spent asleep.

#![forbid(unsafe_code)]

use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The two clocks a [`Clock`] reads.
pub trait Clocks {
    /// The wall clock, in epoch ms.
    fn wall(&self) -> f64;
    /// A monotonic clock, in ms from any origin: it never goes back.
    fn monotonic(&self) -> f64;
}

/// The system's clocks. `Instant` does not count the time the Mac sleeps;
/// the wall clock does, and the jump forward to it covers the sleep.
#[derive(Debug, Clone, Copy)]
pub struct SystemClocks {
    origin: Instant,
}

impl SystemClocks {
    pub fn new() -> SystemClocks {
        SystemClocks { origin: Instant::now() }
    }
}

impl Default for SystemClocks {
    fn default() -> Self {
        SystemClocks::new()
    }
}

impl Clocks for SystemClocks {
    fn wall(&self) -> f64 {
        SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0)
    }

    fn monotonic(&self) -> f64 {
        self.origin.elapsed().as_secs_f64() * 1000.0
    }
}

#[derive(Debug, Clone, Default)]
pub struct Clock<C: Clocks = SystemClocks> {
    clocks: C,
    /// The last time read and the monotonic reading it was made at.
    last: Option<(f64, f64)>,
}

impl Clock {
    /// A clock on the system's clocks.
    pub fn new() -> Clock {
        Clock::with(SystemClocks::new())
    }
}

impl<C: Clocks> Clock<C> {
    pub fn with(clocks: C) -> Clock<C> {
        Clock { clocks, last: None }
    }

    /// Now, in epoch ms: the last time read plus the monotonic time since,
    /// or the wall clock when it is further on. The first reading is the
    /// wall clock. A reading that is not finite counts as no progress.
    pub fn now(&mut self) -> f64 {
        let wall = Some(self.clocks.wall()).filter(|w| w.is_finite());
        let monotonic = Some(self.clocks.monotonic()).filter(|m| m.is_finite());
        let t = match self.last {
            None => wall.unwrap_or(0.0),
            Some((last, at)) => {
                let elapsed = monotonic.map_or(0.0, |m| (m - at).max(0.0));
                let advanced = last + elapsed;
                wall.map_or(advanced, |w| advanced.max(w))
            }
        };
        // Without a monotonic reading the next one measures from the last.
        let at = match (monotonic, self.last) {
            (Some(m), _) => m,
            (None, Some((_, at))) => at,
            (None, None) => 0.0,
        };
        self.last = Some((t, at));
        t
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    /// Clocks the test sets: (wall, monotonic).
    #[derive(Clone, Default)]
    struct Manual(Rc<Cell<(f64, f64)>>);

    impl Manual {
        fn set(&self, wall: f64, monotonic: f64) {
            self.0.set((wall, monotonic));
        }
    }

    impl Clocks for Manual {
        fn wall(&self) -> f64 {
            self.0.get().0
        }

        fn monotonic(&self) -> f64 {
            self.0.get().1
        }
    }

    /// Reads a clock after each setting.
    fn readings(settings: &[(f64, f64)]) -> Vec<f64> {
        let manual = Manual::default();
        let mut clock = Clock::with(manual.clone());
        settings
            .iter()
            .map(|&(wall, monotonic)| {
                manual.set(wall, monotonic);
                clock.now()
            })
            .collect()
    }

    const HOUR: f64 = 3_600_000.0;

    #[test]
    fn it_starts_at_the_wall_clock_and_follows_both() {
        assert_eq!(readings(&[(1000.0, 5.0), (1016.0, 21.0), (1032.0, 37.0)]), [1000.0, 1016.0, 1032.0]);
    }

    #[test]
    fn it_keeps_running_after_the_wall_clock_steps_back() {
        // The wall clock goes back an hour: time goes on by the monotonic
        // clock, not stopping until the wall clock catches up.
        let seen = readings(&[
            (HOUR, 0.0),
            (16.0, 16.0),
            (32.0, 32.0),
            (48.0, 48.0),
            // The wall clock steps forward past the clock's time: it follows.
            (HOUR + 5000.0, 64.0),
            (HOUR + 5016.0, 80.0),
        ]);
        assert_eq!(seen, [HOUR, HOUR + 16.0, HOUR + 32.0, HOUR + 48.0, HOUR + 5000.0, HOUR + 5016.0]);
    }

    #[test]
    fn it_follows_forward_steps_and_sleep() {
        let seen = readings(&[
            (1000.0, 0.0),
            // A time sync steps the wall clock forward a minute.
            (61_016.0, 16.0),
            // The Mac sleeps half an hour: the monotonic clock stops.
            (61_016.0 + HOUR / 2.0, 17.0),
            (61_032.0 + HOUR / 2.0, 33.0),
        ]);
        assert_eq!(seen, [1000.0, 61_016.0, 61_016.0 + HOUR / 2.0, 61_032.0 + HOUR / 2.0]);
    }

    #[test]
    fn it_never_goes_back() {
        let seen = readings(&[
            (1000.0, 100.0),
            // A monotonic reading that went back counts as no progress.
            (900.0, 50.0),
            (f64::NAN, 60.0),
            (f64::INFINITY, f64::NAN),
            (1000.0, 70.0),
            (2000.0, 80.0),
        ]);
        assert_eq!(seen, [1000.0, 1000.0, 1010.0, 1010.0, 1020.0, 2000.0]);
        assert!(seen.windows(2).all(|w| w[1] >= w[0]));
    }

    #[test]
    fn now_is_epoch_milliseconds() {
        let mut clock = Clock::new();
        let a = clock.now();
        let b = clock.now();
        // 2020-01-01 in epoch ms: a sanity bound, not a date check.
        assert!(a > 1.577e12 && b >= a, "{a} {b}");
    }
}
