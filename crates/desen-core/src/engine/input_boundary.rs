//! A borrowed native input boundary: the host stays in its actual task,
//! while the child's own input state machine and dispatcher run normally.

use super::program::{Event, Outcome, Payload, TaskKind};
use crate::runtime::DispatchPhase;

pub(super) trait InputBoundary {
    fn begin_task(&mut self, kind: TaskKind, time: f64);
    fn end_task(&mut self);
    fn phase(
        &mut self,
        phase: DispatchPhase,
        event: &Event,
        payload: &Payload,
        typing: Option<bool>,
    ) -> Outcome;
}

pub(super) fn merge(a: Outcome, b: Outcome) -> Outcome {
    Outcome {
        prevented: a.prevented || b.prevented,
        stopped: a.stopped || b.stopped,
        consumed: a.consumed || b.consumed,
    }
}
