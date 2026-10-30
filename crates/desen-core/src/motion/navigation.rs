//! A destination's committed native presentation, separate from source/layout.
use crate::value::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Fade,
    End,
    Bottom,
}
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Config {
    pub kind: Kind,
    pub duration: f64,
    pub easing: Value,
    pub bounce: f64,
}
impl Config {
    pub fn sample(&self, elapsed: f64) -> (f64, bool) {
        if matches!(&self.easing, Value::Symbol(name) if &**name == "spring") {
            let sample =
                super::easing::spring(elapsed.max(0.0) / 1000.0, self.duration / 1000.0, self.bounce, 0.0);
            (sample.position, sample.settled)
        } else {
            let u = (elapsed / self.duration).clamp(0.0, 1.0);
            (super::easing::sample(&self.easing, u, self.bounce), elapsed >= self.duration)
        }
    }
    pub fn schedule(&self, start: Option<f64>, now: f64) -> (bool, Option<f64>) {
        let Some(start) = start else { return (true, None) };
        if matches!(&self.easing, Value::Symbol(name) if &**name == "step-start" || &**name == "step-end") {
            (false, Some((start + self.duration).max(now)))
        } else {
            (true, None)
        }
    }
}
#[derive(Debug, Clone)]
pub(crate) struct Entering {
    pub config: Config,
    pub start: Option<f64>,
    pub now: f64,
    pub outgoing: Option<crate::value::ThingRef>,
    pub extent: Option<(f64, f64, bool)>,
}
