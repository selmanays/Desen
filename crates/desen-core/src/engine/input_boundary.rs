//! A borrowed native input boundary: the host stays in its actual task,
//! while the child's own input state machine and dispatcher run normally.

use super::program::{Event, Outcome, Payload, TaskKind};
use crate::runtime::DispatchPhase;

pub(crate) trait InputBoundary {
    fn active(&self) -> bool {
        true
    }
    fn modality(&mut self, modality: desen_frame::Modality, time: f64);
    fn effects(&mut self, requests: Vec<desen_frame::Request>) -> Vec<desen_frame::DataReply>;
    fn begin_task(&mut self, kind: TaskKind, time: f64);
    fn end_task(&mut self, outcome: Outcome, builtins: bool);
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

use super::input::{Cx, InputState, TaskOut};
use super::pipeline::Pipeline;
use super::program::{Field, PayloadCall, Program};
use super::scene::{Space, ThingId};
use crate::layout::{Point, Rect};

pub(super) struct HostBoundary<'a, 'scope> {
    pub program: &'a mut dyn Program,
    pub pipeline: &'a Pipeline,
    pub input: &'a mut InputState,
    pub environment: &'a desen_frame::EnvironmentValues,
    pub raw: &'a desen_frame::InputKind,
    pub input_id: u64,
    pub thing: ThingId,
    pub owner: crate::runtime::library_live::SourceOwner,
    pub content: Rect,
    pub time: f64,
    pub out: &'a mut TaskOut,
    pub outer: Option<&'a mut (dyn InputBoundary + 'scope)>,
    pub events: Vec<(Event, Payload)>,
    pub bubbles: Vec<(Event, Payload, Option<bool>)>,
    pub capture: Outcome,
    pub kind: Option<TaskKind>,
    pub started: bool,
    pub native_completed: bool,
}
impl HostBoundary<'_, '_> {
    fn payload(&self, source: &Payload) -> Option<Payload> {
        let mut payload = source.clone().thing("target", Some(self.thing));
        if let Some(fields) = &mut payload.fields {
            for (_, field) in fields {
                if let Field::Thing(thing) = field {
                    *thing = thing.map(|_| self.thing);
                }
            }
        }
        let geometry = self.pipeline.geometry();
        for (_, call) in &mut payload.calls {
            let point = |x, y| {
                geometry
                    .painted_point(
                        self.thing,
                        Point::new(x + self.content.x, y + self.content.y),
                        Space::Local,
                        Space::Viewport,
                    )
                    .ok()
            };
            *call = match *call {
                PayloadCall::Point { x, y } => {
                    let p = point(x, y)?;
                    PayloadCall::Point { x: p.x, y: p.y }
                }
                PayloadCall::Delta { from, to } => {
                    let p = point(from.0, from.1)?;
                    let delta = geometry
                        .painted_vector(
                            self.thing,
                            Point::new(to.0 - from.0, to.1 - from.1),
                            Space::Local,
                            Space::Viewport,
                        )
                        .ok()?;
                    PayloadCall::Delta { from: (p.x, p.y), to: (p.x + delta.x, p.y + delta.y) }
                }
            };
        }
        if let Some(point) = payload.calls.iter().find_map(|(name, call)| match (&**name, call) {
            ("position", PayloadCall::Point { x, y }) => Some(Point::new(*x, *y)),
            _ => None,
        }) {
            let over = self.pipeline.hit(point);
            if let Some(fields) = &mut payload.fields {
                for (name, field) in fields {
                    if &**name == "over" {
                        *field = Field::Thing(over);
                    }
                }
            }
        }
        Some(payload)
    }
    fn parent_effects(&mut self, requests: Vec<desen_frame::Request>) {
        if let Some(outer) = self.outer.as_mut() {
            self.out.deferred_data.extend(outer.effects(requests));
        } else {
            self.out.requests.extend(requests);
        }
    }
    fn start(&mut self) -> bool {
        if self.started {
            return true;
        }
        let Some(kind) = self.kind else {
            self.out.diagnostics.push(crate::diag::Diagnostic::new(
                "R7011",
                "The embedded input dispatched without a native task kind.",
            ));
            self.capture.stopped = true;
            return false;
        };
        if let Some(outer) = self.outer.as_mut() {
            outer.begin_task(kind, self.time);
        }
        self.program.begin_task(&self.pipeline.geometry(), kind, self.time);
        self.started = true;
        self.out.kind = Some(kind);
        if matches!(self.raw, desen_frame::InputKind::Drop(_)) {
            let mut cx = Cx {
                program: &mut *self.program,
                pipeline: self.pipeline,
                env: self.environment,
                t: self.time,
                out: self.out,
                boundary: self.outer.as_deref_mut(),
            };
            self.input.clear_drop_preview(&mut cx);
        }
        if let desen_frame::InputKind::Pointer(raw) = self.raw
            && raw.kind == desen_frame::PointerPhase::Down
            && raw.pointer_type != desen_frame::PointerType::Touch
            && raw.button.unwrap_or(desen_frame::PointerButton::Primary)
                == desen_frame::PointerButton::Primary
        {
            let mut cx = Cx {
                program: &mut *self.program,
                pipeline: self.pipeline,
                env: self.environment,
                t: self.time,
                out: self.out,
                boundary: self.outer.as_deref_mut(),
            };
            self.input.commit_window_departure(&mut cx);
        }
        true
    }
}
impl InputBoundary for HostBoundary<'_, '_> {
    fn active(&self) -> bool {
        self.program.identity(self.thing).is_some()
            && self.program.navigation_target(Some(self.thing)) == Some(self.thing)
            && super::input::source_can_receive(self.pipeline, self.thing)
            && self.outer.as_ref().is_none_or(|outer| outer.active())
    }

    fn effects(&mut self, requests: Vec<desen_frame::Request>) -> Vec<desen_frame::DataReply> {
        use desen_frame::{DataReply, Request};
        let mut outgoing = Vec::new();
        let mut rejected = Vec::new();
        for mut request in requests {
            if let Request::RequestCancel { id } = &request {
                if let Some(request) = self.program.cancel_source_request(self.owner, *id) {
                    outgoing.push(request);
                }
                continue;
            }
            let child = crate::runtime::forwarded_system::system_id(&mut request).map(|id| *id);
            let result = if self.program.identity(self.thing).is_some() {
                self.program.forward_source_request(self.owner, request)
            } else {
                Err(crate::runtime::forwarded_system::denied("The source owner is no longer mounted."))
            };
            match result {
                Ok(Some(request)) => outgoing.push(request),
                Ok(None) => {}
                Err(part) => {
                    if let Some(request) = child {
                        rejected.push(DataReply { request, part });
                    }
                }
            }
        }
        self.parent_effects(outgoing);
        rejected
    }

    fn modality(&mut self, modality: desen_frame::Modality, time: f64) {
        if let Some(outer) = self.outer.as_mut() {
            outer.modality(modality, time);
        }
        let effects = self.program.set_modality(&self.pipeline.geometry(), modality, time);
        self.parent_effects(effects.requests);
        self.out.focus.extend(effects.focus);
        self.out.diagnostics.extend(self.program.take_diagnostics());
    }

    fn begin_task(&mut self, kind: TaskKind, time: f64) {
        self.kind = Some(kind);
        self.time = time;
        self.capture = Outcome::default();
        self.out.builtins = false;
        self.events.clear();
        self.bubbles.clear();
        self.started = false;
    }
    fn phase(
        &mut self,
        phase: DispatchPhase,
        event: &Event,
        payload: &Payload,
        typing: Option<bool>,
    ) -> Outcome {
        if !crate::schema::entry(event.path).is_some_and(|entry| entry.bubbles) {
            return Outcome::default();
        }
        let Some(payload) = self.payload(payload) else {
            self.out.diagnostics.push(crate::diag::Diagnostic::new(
                "R7011",
                "The embedded input's native viewport transform is unavailable.",
            ));
            return Outcome { stopped: true, ..Outcome::default() };
        };
        if phase == DispatchPhase::Bubble {
            self.bubbles.push((event.clone(), payload, typing));
            return Outcome::default();
        }
        if !self.start() {
            return self.capture;
        }
        self.events.push((event.clone(), payload.clone()));
        let outer = self
            .outer
            .as_mut()
            .map_or(Outcome::default(), |outer| outer.phase(DispatchPhase::Capture, event, &payload, typing));
        let outcome = if outer.stopped {
            outer
        } else {
            merge(
                outer,
                self.program.dispatch_phase(
                    &self.pipeline.geometry(),
                    self.thing,
                    event,
                    &payload,
                    DispatchPhase::Capture,
                    typing,
                ),
            )
        };
        self.capture = merge(self.capture, outcome);
        self.out.consumed |= outcome.consumed;
        outcome
    }
    fn end_task(&mut self, child: Outcome, child_builtins: bool) {
        let completed = std::mem::replace(&mut self.native_completed, true);
        if !self.started {
            if completed {
                return;
            }
            let native_fallback = matches!(
                self.raw,
                desen_frame::InputKind::Pointer(_)
                    | desen_frame::InputKind::Swipe(_)
                    | desen_frame::InputKind::Drop(_)
            );
            let accepted_discrete = child.consumed
                && matches!(self.raw, desen_frame::InputKind::Swipe(_) | desen_frame::InputKind::Drop(_));
            if child_builtins || accepted_discrete || !native_fallback {
                self.out.consumed |= child.consumed;
                self.out.builtins |= child_builtins;
                return;
            }
            if self.capture.stopped {
                self.out.propagation = merge(self.out.propagation, self.capture);
                return;
            }
            // An empty child has no dispatched target. The actual parent
            // pointer task supplies its own target, phases and defaults.
            let mut cx = Cx {
                program: &mut *self.program,
                pipeline: self.pipeline,
                env: self.environment,
                t: self.time,
                out: self.out,
                boundary: self.outer.as_deref_mut(),
            };
            self.input.scope_input(&mut cx, self.raw, self.input_id);
            return;
        }
        {
            let mut cx = Cx {
                program: &mut *self.program,
                pipeline: self.pipeline,
                env: self.environment,
                t: self.time,
                out: self.out,
                boundary: None,
            };
            self.input.project_window_focus(&mut cx);
        }
        let mut outcome = merge(self.capture, child);
        for (event, payload, typing) in self.bubbles.drain(..) {
            let bubble = self.program.dispatch_phase(
                &self.pipeline.geometry(),
                self.thing,
                &event,
                &payload,
                DispatchPhase::Bubble,
                typing,
            );
            outcome = merge(outcome, bubble);
            if !bubble.stopped
                && let Some(outer) = self.outer.as_mut()
            {
                outcome = merge(outcome, outer.phase(DispatchPhase::Bubble, &event, &payload, typing));
            }
        }
        self.out.consumed |= outcome.consumed;
        self.out.propagation = merge(self.out.propagation, outcome);
        if !child_builtins && !outcome.prevented && self.active() {
            let mut cx = Cx {
                program: &mut *self.program,
                pipeline: self.pipeline,
                env: self.environment,
                t: self.time,
                out: self.out,
                boundary: None,
            };
            self.input.scope_input_builtins(&mut cx, self.thing, self.raw, &self.events);
        }
        let effects = self.program.end_task(&self.pipeline.geometry());
        self.parent_effects(effects.requests);
        self.out.focus.extend(effects.focus);
        self.out.diagnostics.extend(self.program.take_diagnostics());
        if let Some(outer) = self.outer.as_mut() {
            outer.end_task(outcome, child_builtins || self.out.builtins);
        }
        self.started = false;
    }
}

pub(super) fn child_input(
    geometry: &super::scene::Geometry<'_>,
    thing: ThingId,
    mut input: desen_frame::Input,
) -> Option<desen_frame::Input> {
    let content = geometry.content(thing, Space::Local).ok()?;
    if matches!(&input.kind, desen_frame::InputKind::Drop(drop) if drop.phase == desen_frame::DropPhase::Leave)
    {
        return Some(input);
    }
    let position = match &mut input.kind {
        desen_frame::InputKind::Pointer(pointer) => &mut pointer.position,
        desen_frame::InputKind::Swipe(swipe) => &mut swipe.position,
        desen_frame::InputKind::Drop(drop) => &mut drop.position,
        _ => return Some(input),
    };
    let p = geometry
        .painted_point(
            thing,
            Point::new(f64::from(position.x), f64::from(position.y)),
            Space::Viewport,
            Space::Local,
        )
        .ok()?;
    let (x, y) = ((p.x - content.x) as f32, (p.y - content.y) as f32);
    if !x.is_finite() || !y.is_finite() {
        return None;
    }
    *position = desen_frame::Point { x, y };
    Some(input)
}

/// A native child viewport rectangle crosses the same actual content-box
/// transform as its input, without a synthetic parent drawing or origin.
pub(super) fn parent_rect(
    geometry: &super::scene::Geometry<'_>,
    thing: ThingId,
    rect: desen_frame::Rect,
) -> Option<desen_frame::Rect> {
    let content = geometry.content(thing, Space::Local).ok()?;
    let local = Rect::new(
        content.x + f64::from(rect.x),
        content.y + f64::from(rect.y),
        f64::from(rect.width),
        f64::from(rect.height),
    );
    let rect = geometry.painted_rect(thing, local, Space::Local, Space::Viewport).ok()?;
    let rect = desen_frame::Rect::new(rect.x as f32, rect.y as f32, rect.width as f32, rect.height as f32);
    (rect.x.is_finite() && rect.y.is_finite() && rect.width.is_finite() && rect.height.is_finite())
        .then_some(rect)
}
