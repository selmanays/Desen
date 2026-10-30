//! One real UIKit item query upgrades data metadata into its current preview.
use super::*;
use desen_frame::DragPreparationMode;

pub(super) type Key = (u64, u64, u64, u64);
pub(super) struct Preparation {
    pub mode: DragPreparationMode,
    pub offer: Offer,
    pub source_epoch: u64,
}
impl Preparation {
    fn key(&self) -> Key {
        (self.offer.id, self.offer.input, self.offer.pointer, self.source_epoch)
    }
}
#[derive(Clone, Copy)]
pub(super) struct Query {
    pub key: Key,
}

pub(super) fn prepare(state: &ViewState, preparation: Preparation) {
    let key = preparation.key();
    let current = {
        let outgoing = state.outgoing_drag.borrow();
        outgoing.active.is_none()
            && outgoing.press == Some((key.1, key.2))
            && (preparation.mode != DragPreparationMode::Query
                || outgoing.querying == Some((key, outgoing.epoch)))
    };
    if preparation.mode == DragPreparationMode::Press {
        refused(state, key.0, "UIKit cannot consume a Web press reservation");
        return;
    }
    if !supports(preparation.offer.effect) {
        refused(state, key.0, "UIKit cannot remap authored Move/Link to Copy");
        return;
    }
    if !current || state.driver.is_closing() || state.touches.borrow().sole_pointer() != Some(key.2) {
        refused(state, key.0, "UIKit preparation is not the current sole primary press");
        return;
    }
    if preparation.mode == DragPreparationMode::Data && preparation.offer.image.is_some() {
        refused(state, key.0, "data-only UIKit preparation cannot freeze a preview");
        return;
    }
    if preparation.mode == DragPreparationMode::Query
        && preparation.offer.image_required
        && preparation.offer.image.is_none()
    {
        refused(state, key.0, "the current UIKit query preview is unavailable");
        return;
    }
    if preparation.offer.text.is_none() && preparation.offer.files.is_empty() {
        refused(state, key.0, "no actual UIKit-exportable data");
        return;
    }
    let previous = state.outgoing_drag.borrow_mut().candidate.replace(preparation);
    if let Some(previous) = previous
        && previous.offer.id != key.0
    {
        refused(state, previous.offer.id, "UIKit preparation was superseded");
    }
}

fn position(state: &ViewState, this: Id_, session: Id_) -> Option<(f64, f64)> {
    if session.is_null() {
        return None;
    }
    let density = state.driver.with_session(|s| s.frame_density()).filter(|d| d.is_finite() && *d > 0.0)?;
    // SAFETY: only an actual UIDragInteractionDelegate callback supplies this
    // session. UIKit's point is converted once to the current device window.
    let point: NSPoint = unsafe { send(session, sel!(c"locationInView:"), (this,)) };
    // Native phase receipts stay in device-window pixels. The owning Core
    // maps its current physical context when it consumes each actual phase.
    let point = (point.x * density, point.y * density);
    (point.0.is_finite() && point.1.is_finite()).then_some(point)
}
fn update(state: &ViewState, key: Key, kind: &str, position: (f64, f64)) {
    reply(
        state,
        key.0,
        DataPart::Update {
            value: ReplyValue::Record(vec![
                ("kind".into(), ReplyValue::Text(kind.into())),
                ("input".into(), ReplyValue::Text(key.1.to_string())),
                ("pointer".into(), ReplyValue::Text(key.2.to_string())),
                ("source-epoch".into(), ReplyValue::Text(key.3.to_string())),
                (
                    "position".into(),
                    ReplyValue::Record(vec![
                        ("x".into(), ReplyValue::Number(position.0)),
                        ("y".into(), ReplyValue::Number(position.1)),
                    ]),
                ),
            ]),
        },
    );
    tick_now(state);
}

pub(super) fn query(state: &ViewState, this: Id_, session: Id_) -> Option<(Offer, Query)> {
    let (data, epoch) = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        if outgoing.active.is_some() || outgoing.querying.is_some() {
            return None;
        }
        let data = outgoing.candidate.take()?;
        if data.mode != DragPreparationMode::Data
            || outgoing.press != Some((data.offer.input, data.offer.pointer))
        {
            return None;
        }
        let epoch = outgoing.epoch;
        outgoing.querying = Some((data.key(), epoch));
        (data, epoch)
    };
    let key = data.key();
    let at = position(state, this, session);
    // Data owns no pressed bitmap. It is released before the real current
    // Frame query, and can never serve as a stale preview fallback.
    drop(data);
    if let Some(at) = at {
        let current = state.outgoing_drag.borrow().querying == Some((key, epoch));
        if current && !state.driver.is_closing() {
            update(state, key, "native-drag-query", at);
        }
    }
    let fresh = {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        let current = outgoing.querying == Some((key, epoch))
            && outgoing.epoch == epoch
            && outgoing.press == Some((key.1, key.2))
            && outgoing.active.is_none();
        let fresh = if current
            && outgoing
                .candidate
                .as_ref()
                .is_some_and(|p| p.mode == DragPreparationMode::Query && p.key() == key)
        {
            outgoing.candidate.take()
        } else {
            None
        };
        if outgoing.querying == Some((key, epoch)) {
            outgoing.querying = None;
        }
        (fresh, current)
    };
    if fresh.1
        && !state.driver.is_closing()
        && state.touches.borrow().sole_pointer() == Some(key.2)
        && let Some(fresh) = fresh.0
    {
        return Some((fresh.offer, Query { key }));
    }
    if fresh.1 && !state.driver.is_closing() {
        refused(state, key.0, "the actual item query has no synchronous current Frame response");
    }
    None
}

pub(super) fn custody(state: &ViewState, this: Id_, session: Id_) -> bool {
    let Some((query, epoch)) = ({
        let outgoing = state.outgoing_drag.borrow();
        outgoing
            .active
            .as_ref()
            .filter(|active| {
                active.session.as_object() == session && active.epoch == outgoing.epoch && !active.terminal
            })
            .and_then(|active| active.native.map(|query| (query, active.epoch)))
    }) else {
        return false;
    };
    let Some(at) = position(state, this, session) else { return false };
    {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        if outgoing.epoch != epoch {
            return false;
        }
        let Some(active) = outgoing.active.as_mut().filter(|active| {
            active.id == query.key.0 && active.session.as_object() == session && !active.terminal
        }) else {
            return false;
        };
        if active.custody {
            return true;
        }
        active.custody = true;
    }
    // The actual items and retained UIKit session now exist. This is only
    // custody across UIKit's contact cancellation, never Core ClaimStart.
    update(state, query.key, "native-drag-custody", at);
    let outgoing = state.outgoing_drag.borrow();
    outgoing.epoch == epoch
        && outgoing.active.as_ref().is_some_and(|active| {
            active.id == query.key.0 && active.session.as_object() == session && !active.terminal
        })
        && !state.driver.is_closing()
}

pub(super) fn begin(state: &ViewState, this: Id_, session: Id_) {
    let Some((query, epoch)) = ({
        let outgoing = state.outgoing_drag.borrow();
        outgoing
            .active
            .as_ref()
            .filter(|active| {
                active.session.as_object() == session
                    && active.epoch == outgoing.epoch
                    && active.platform_started
                    && active.custody
                    && !active.started
                    && !active.begin_pending
                    && !active.terminal
            })
            .and_then(|active| active.native.map(|query| (query, active.epoch)))
    }) else {
        return;
    };
    let Some(at) = position(state, this, session) else { return };
    {
        let mut outgoing = state.outgoing_drag.borrow_mut();
        if outgoing.epoch != epoch {
            return;
        }
        let Some(active) = outgoing.active.as_mut().filter(|active| {
            active.id == query.key.0
                && active.session.as_object() == session
                && !active.started
                && !active.begin_pending
                && !active.terminal
        }) else {
            return;
        };
        active.begin_pending = true;
    }
    // A real callback position is evidence only. Core alone checks its
    // actual lift/SLOP owner and returns an explicit started acknowledgment.
    update(state, query.key, "native-drag-begin", at);
}

pub(super) fn admitted(state: &ViewState, id: u64, started: bool) {
    let mut outgoing = state.outgoing_drag.borrow_mut();
    let epoch = outgoing.epoch;
    let Some(active) = outgoing.active.as_mut().filter(|active| {
        active.id == id
            && active.epoch == epoch
            && active.native.is_some()
            && active.platform_started
            && active.custody
            && active.begin_pending
            && !active.terminal
    }) else {
        return;
    };
    active.begin_pending = false;
    if started && !active.started {
        active.started = true;
        active.phase.store(1, Ordering::Release);
    }
    // false retains phase0; only a later real sessionDidMove may retry.
}
