//! A real single-contact pan's velocity and its latched, elapsed-time fling.

use super::*;
use crate::base::math;
use crate::interaction::constants::{
    MOMENTUM_DECAY_PER_MS, MOMENTUM_STOP_PX_PER_SECOND, SWIPE_DISTANCE_SCREEN_PX, SWIPE_DOMINANCE,
    SWIPE_SPEED_SCREEN_PX_PER_SECOND,
};

#[derive(Debug, Clone, Copy)]
pub(super) struct Contact {
    pointer: u64,
    origin: Point,
    target: Option<ThingId>,
    last: Point,
    at: f64,
    interval: f64,
    velocity: layout::Point,
    pan: Option<ThingId>,
    eligible: bool,
}

impl Contact {
    fn release_velocity(&self, t: f64) -> layout::Point {
        let elapsed = self.interval + (t - self.at).max(0.0);
        let ratio = if elapsed > 0.0 { self.interval / elapsed } else { 0.0 };
        layout::Point::new(self.velocity.x * ratio, self.velocity.y * ratio)
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Fling {
    owner: ThingId,
    source_epoch: u64,
    offset: layout::Point,
    velocity: layout::Point,
    pub(super) at: f64,
}

#[derive(Debug, Default)]
pub(super) struct ScrollMotion {
    pub(super) contact: Option<Contact>,
    pub(super) fling: Option<Fling>,
}

impl ScrollMotion {
    pub(super) fn owner(&self) -> Option<ThingId> {
        self.fling.map(|fling| fling.owner)
    }
}

impl InputState {
    pub(super) fn observe_scroll_contact(
        &mut self,
        cx: &Cx<'_, '_>,
        input: &PointerInput,
        hit: Option<ThingId>,
    ) {
        if input.kind == PointerPhase::Down {
            self.scroll_motion.fling = None;
        }
        if input.pointer_type != PointerType::Touch {
            return;
        }
        if self.touches.len() > 1 {
            self.scroll_motion.contact = None;
            return;
        }
        match input.kind {
            PointerPhase::Down => {
                self.scroll_motion.contact = Some(Contact {
                    pointer: input.pointer,
                    origin: input.position,
                    target: hit.and_then(|h| cx.tree().chain(h).find(|&t| cx.tree().active(t))),
                    last: input.position,
                    at: cx.t,
                    interval: 0.0,
                    velocity: layout::Point::new(0.0, 0.0),
                    pan: None,
                    eligible: true,
                });
            }
            PointerPhase::Move | PointerPhase::Up => {
                if let Some(contact) =
                    self.scroll_motion.contact.as_mut().filter(|c| c.pointer == input.pointer)
                {
                    let dt = cx.t - contact.at;
                    if dt > 0.0 && input.position != contact.last {
                        contact.interval = dt;
                        contact.velocity = layout::Point::new(
                            f64::from(input.position.x - contact.last.x) / dt,
                            f64::from(input.position.y - contact.last.y) / dt,
                        );
                        contact.last = input.position;
                        contact.at = cx.t;
                    }
                }
            }
            PointerPhase::Cancel | PointerPhase::Leave => {}
        }
    }

    pub(super) fn start_scroll_claim(&mut self, kind: ClaimKind, thing: ThingId) {
        if let Some(contact) = &mut self.scroll_motion.contact {
            if kind == ClaimKind::ScrollPan {
                contact.pan = Some(thing);
            } else {
                contact.eligible = false;
            }
        }
    }

    pub(super) fn end_scroll_pan(&mut self, cx: &Cx<'_, '_>, thing: ThingId, cancelled: bool) {
        self.scroll_motion.fling = None;
        if cancelled {
            self.scroll_motion.contact = None;
            return;
        }
        let Some(contact) = self.scroll_motion.contact.filter(|c| c.pan == Some(thing)) else { return };
        let Some(scroller) = cx.tree().scroller(thing).filter(|s| !s.offset_one_way) else { return };
        let speed = contact.release_velocity(cx.t);
        let velocity = layout::Point::new(
            if scroller.axis.horizontal() { -speed.x } else { 0.0 },
            if scroller.axis.vertical() { -speed.y } else { 0.0 },
        );
        if velocity.x.hypot(velocity.y) * 1000.0 < MOMENTUM_STOP_PX_PER_SECOND {
            return;
        }
        let offset = cx.out.scrolls.iter().rev().find(|scroll| scroll.thing == thing).map_or_else(
            || cx.pipeline.effective_scroll(thing).map_or(scroller.offset, |(offset, _)| offset),
            |scroll| scroll.offset,
        );
        let Some(source_epoch) = cx.pipeline.scroll_source_epoch(thing) else { return };
        self.scroll_motion.fling = Some(Fling { owner: thing, source_epoch, offset, velocity, at: cx.t });
    }

    pub(super) fn release_scroll_contact(&mut self, cx: &mut Cx<'_, '_>, input: &PointerInput) {
        if !matches!(input.kind, PointerPhase::Up | PointerPhase::Cancel) {
            return;
        }
        let Some(contact) = self.scroll_motion.contact.filter(|c| c.pointer == input.pointer) else { return };
        self.scroll_motion.contact = None;
        if input.kind == PointerPhase::Cancel || !contact.eligible {
            return;
        }
        let velocity = contact.release_velocity(cx.t);
        let dx = f64::from(input.position.x - contact.origin.x);
        let dy = f64::from(input.position.y - contact.origin.y);
        let (distance, across, speed, direction) = if dx.abs() >= dy.abs() {
            (dx.abs(), dy.abs(), velocity.x.abs(), if dx >= 0.0 { "right" } else { "left" })
        } else {
            (dy.abs(), dx.abs(), velocity.y.abs(), if dy >= 0.0 { "down" } else { "up" })
        };
        let density = if cx.env.density.is_finite() && cx.env.density > 0.0 { cx.env.density } else { 1.0 };
        if distance * density < SWIPE_DISTANCE_SCREEN_PX
            || distance < SWIPE_DOMINANCE * across
            || speed * density * 1000.0 < SWIPE_SPEED_SCREEN_PX_PER_SECOND
        {
            return;
        }
        let Some(target) = contact
            .target
            .filter(|&t| cx.tree().can_receive(t) && cx.program.navigation_target(Some(t)) == Some(t))
        else {
            return;
        };
        cx.begin(TaskKind::Input { activation: false });
        let payload = Payload::default()
            .call("position", point_call(contact.origin))
            .field("direction", sym(direction));
        cx.dispatch(target, &Event::new("interaction.gesture.swipe"), &payload);
        self.end_task(cx);
        self.follow_ups(cx);
    }

    pub(in crate::engine) fn scroll_motion_vsync(&self) -> bool {
        self.scroll_motion.fling.is_some()
    }

    pub(super) fn advance_scroll_motion(&mut self, cx: &mut Cx<'_, '_>) {
        let Some(mut fling) = self.scroll_motion.fling.take() else { return };
        let Some(scroller) =
            cx.tree().scroller(fling.owner).filter(|s| !s.offset_one_way && cx.tree().active(fling.owner))
        else {
            return;
        };
        let offset_source = cx.leaf(fling.owner, leaf!("scroll.offset"));
        let zoom_source = cx.leaf(fling.owner, leaf!("scroll.zoom.value"));
        if cx.pipeline.scroll_source_epoch(fling.owner) != Some(fling.source_epoch)
            || cx.pipeline.scroll_source_changed(fling.owner, &offset_source, &zoom_source)
        {
            return;
        }
        // Engine corrections such as anchoring preserve momentum and move its
        // origin. They never count as a new authored camera owner (S13).
        if let Some((offset, _)) = cx.pipeline.effective_scroll(fling.owner) {
            fling.offset = offset;
        }
        let dt = (cx.t - fling.at).max(0.0);
        if dt == 0.0 {
            self.scroll_motion.fling = Some(fling);
            return;
        }
        let rate = math::ln(MOMENTUM_DECAY_PER_MS);
        let lifetime =
            math::ln((MOMENTUM_STOP_PX_PER_SECOND / 1000.0) / fling.velocity.x.hypot(fling.velocity.y))
                / rate;
        let elapsed = dt;
        let dt = dt.min(lifetime.max(0.0));
        let decay = math::exp(rate * dt);
        let distance = math::expm1(rate * dt) / rate;
        let zoom = scroller.effective_zoom();
        let proposed = layout::Point::new(
            fling.offset.x + fling.velocity.x * distance / zoom,
            fling.offset.y + fling.velocity.y * distance / zoom,
        );
        let offset = scroller.clamp_offset(proposed);
        fling.velocity = layout::Point::new(
            if offset.x == proposed.x { fling.velocity.x * decay } else { 0.0 },
            if offset.y == proposed.y { fling.velocity.y * decay } else { 0.0 },
        );
        fling.offset = offset;
        fling.at = cx.t;
        self.scroll_to(cx, fling.owner, offset, None);
        if elapsed < lifetime
            && fling.velocity.x.hypot(fling.velocity.y) * 1000.0 >= MOMENTUM_STOP_PX_PER_SECOND
        {
            self.scroll_motion.fling = Some(fling);
        }
    }
}
