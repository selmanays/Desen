//! Message times: epoch milliseconds that never go back (09 §4.1 item 2).
//! The wall clock can step backwards (a time sync); the stream cannot.

#![forbid(unsafe_code)]

use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Debug, Clone, Default)]
pub struct Clock {
    last: f64,
}

impl Clock {
    pub fn new() -> Clock {
        Clock { last: 0.0 }
    }

    /// Now, in epoch ms.
    pub fn now(&mut self) -> f64 {
        let wall = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0.0, |d| d.as_secs_f64() * 1000.0);
        self.at(wall)
    }

    /// `t` clamped to the last time read: never smaller, and a value that
    /// is not finite repeats the last one.
    pub fn at(&mut self, t: f64) -> f64 {
        if t.is_finite() && t > self.last {
            self.last = t;
        }
        self.last
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_never_go_back() {
        let mut clock = Clock::new();
        let seen: Vec<f64> =
            [5.0, 3.0, f64::NAN, f64::INFINITY, 8.0].into_iter().map(|t| clock.at(t)).collect();
        assert_eq!(seen, [5.0, 5.0, 5.0, 5.0, 8.0]);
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
