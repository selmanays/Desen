//! Frozen authored clock trajectory, with the actual first-frame origin.
use crate::eval::{EvalError, EvalResult};
#[derive(Clone, Copy)]
pub(crate) struct Clock {
    pub origin: f64,
    pub duration: f64,
    pub repeat: f64,
    pub alternate: bool,
}
pub(crate) struct Position {
    pub u: f64,
    pub rate: f64,
}
impl Clock {
    pub(crate) fn position(self, now: f64) -> EvalResult<Option<Position>> {
        let elapsed = now - self.origin;
        if elapsed < 0.0 {
            return Ok(None);
        }
        if self.duration <= 0.0 || self.repeat <= 0.0 {
            return Ok(None);
        }
        let cycles = elapsed / self.duration;
        if !cycles.is_finite() {
            return Err(EvalError::new("R7004", "Animation clock position is not finite."));
        }
        let finished = cycles >= self.repeat;
        let (iteration, local) = if finished {
            let iteration = (self.repeat.ceil() - 1.0).max(0.0);
            (iteration, self.repeat - iteration)
        } else {
            let iteration = cycles.floor();
            (iteration, cycles - iteration)
        };
        let reverse = self.alternate && iteration % 2.0 >= 1.0;
        let u = if reverse { 1.0 - local } else { local };
        let rate = if finished { 0.0 } else { (if reverse { -1000.0 } else { 1000.0 }) / self.duration };
        if !u.is_finite() || !rate.is_finite() {
            return Err(EvalError::new("R7004", "Animation clock velocity is not finite."));
        }
        Ok(Some(Position { u: u.clamp(0.0, 1.0), rate }))
    }
}
