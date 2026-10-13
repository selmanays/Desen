//! Reactive stepped clocks (05 §15.6, 07 §3.5 and §5.6).

use super::scope::Cx;
use super::world::G;
use super::{Host, Runtime, TaskKind, TaskResult, transaction};
use crate::eval::env::stepped_time;
use crate::eval::{EvalError, EvalResult};
use crate::reactive::NodeId;
use crate::value::Value;

/// A live step's next epoch boundary. The engine snapshots these before
/// the frame's tasks; new readers wait until the following frame.
#[derive(Debug, Clone, Copy)]
pub struct ClockTimer {
    pub step: f64,
    pub due: f64,
    pub(crate) cell: NodeId,
    pub(crate) order: u64,
}

pub(crate) fn next_boundary(time: f64, step: f64) -> f64 {
    let next = ((time / step).floor() + 1.0) * step;
    if next > time { next } else { ((time / step).floor() + 2.0) * step }
}

pub(crate) fn read(cx: &mut Cx<'_>, g: &mut G, step: f64) -> EvalResult<f64> {
    let key = step.to_bits();
    let timer = if let Some(timer) = cx.w.clocks.get(&key) {
        *timer
    } else {
        let time = stepped_time(cx.w.now(), step);
        let cell = g.cell(Value::Time(time.floor()));
        cx.w.clock_seq += 1;
        let timer = ClockTimer { step, due: next_boundary(time, step), cell, order: cx.w.clock_seq };
        cx.w.clocks.insert(key, timer);
        timer
    };
    match cx.read(g, timer.cell)? {
        Value::Time(time) => Ok(time),
        _ => Err(EvalError::new("R7005", "The clock has no time value.")),
    }
}

impl Runtime {
    fn prune_clocks(&mut self) {
        // A new read is linked only when its computation finishes.
        // All callers are outside graph computations.
        self.w.clocks.retain(|_, timer| {
            if self.g.has_readers(timer.cell) {
                true
            } else {
                self.g.remove(timer.cell);
                false
            }
        });
    }

    /// Frame-start timers, proportional to distinct live intervals.
    pub fn clock_timers(&mut self) -> Vec<ClockTimer> {
        self.prune_clocks();
        self.w.clocks.values().copied().collect()
    }

    /// Advances due snapshot sources atomically before settling their
    /// consumers as a task outside the gesture chain.
    pub fn clock_task(&mut self, host: &mut dyn Host, timers: &[ClockTimer], time: f64) -> TaskResult {
        self.prune_clocks();
        let live: Vec<_> = timers
            .iter()
            .filter_map(|timer| {
                let current = self.w.clocks.get_mut(&timer.step.to_bits())?;
                if current.cell != timer.cell || !self.g.has_readers(current.cell) {
                    return None;
                }
                let value = stepped_time(time, timer.step).floor();
                current.due = next_boundary(time, timer.step);
                Some((timer.cell, value))
            })
            .collect();
        if live.is_empty() {
            return TaskResult::default();
        }
        self.begin_task(host, TaskKind::Clock, time);
        for (cell, value) in live {
            transaction::write_kept(&mut self.w, &mut self.g, cell, Value::Time(value));
        }
        self.end_task(host)
    }

    /// The earliest live clock wake; cancelled sources release their
    /// cells and interval records together.
    pub fn clock_due(&mut self) -> Option<f64> {
        self.prune_clocks();
        self.w.clocks.values().map(|timer| timer.due).filter(|due| due.is_finite()).min_by(f64::total_cmp)
    }
}
