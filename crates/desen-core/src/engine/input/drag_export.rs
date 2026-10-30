//! M2's optional platform transport stays attached to the real native gesture.
use super::*;
use desen_frame::{DataPart, DataReply, DragOffer, ReplyValue};

#[derive(Debug)]
pub(super) struct NativeDrag {
    pub(super) id: u64,
    pointer: u64,
    input: u64,
    effect: desen_frame::DragEffect,
    offer: Option<DragOffer>,
    started: bool,
}

impl InputState {
    pub(super) fn platform_drag_started(&self) -> bool {
        self.internal_drag.as_ref().and_then(|drag| drag.export.as_ref()).is_some_and(|export| export.started)
    }

    pub(super) fn prepare_drag_export(&mut self, cx: &mut Cx<'_, '_>) {
        let Some(drag) = self.internal_drag.as_ref() else { return };
        if !matches!(drag.projection.kind, crate::engine::pipeline::DragKind::Payload { .. }) {
            return;
        }
        let Some((pointer, input)) = self.drag_press else { return };
        if self.pointer.sequence_pointer() != Some(pointer) {
            return;
        }
        let Some(effect) = self.captured_drag_effect() else { return };
        let payload = drag.payload.clone();
        match cx.program.drag_offer(&payload, input, pointer, effect) {
            Ok(Some(offer)) => {
                if let Some(drag) = &mut self.internal_drag {
                    drag.export = Some(Box::new(NativeDrag {
                        id: offer.id,
                        pointer,
                        input,
                        effect,
                        offer: Some(offer),
                        started: false,
                    }));
                }
            }
            Ok(None) => {}
            Err(error) => cx.out.diagnostics.push(Diagnostic::new(error.code, error.message)),
        }
    }

    /// A snapshot can be published only after its real paint inputs settled.
    /// Pending paint is queried without a new tree walk or allocation.
    pub(in crate::engine) fn take_drag_export(
        &mut self,
        pipeline: &mut Pipeline,
        view: &super::super::pipeline::View,
    ) -> Option<Request> {
        let drag = self.internal_drag.as_mut()?;
        let export = drag.export.as_mut()?;
        let offer = export.offer.as_mut()?;
        if let crate::engine::pipeline::DragKind::Payload { visible: true } = drag.projection.kind {
            let position = self.pointer.position().unwrap_or(drag.press);
            offer.image = Some(Box::new(pipeline.drag_export_image(view, position)?));
        }
        export.offer.take().map(|offer| Request::DragOffer(Box::new(offer)))
    }

    pub(in crate::engine) fn drag_export_frame_pending(&self) -> bool {
        self.internal_drag.as_ref().is_some_and(|drag| {
            matches!(drag.projection.kind, crate::engine::pipeline::DragKind::Payload { visible: true })
                && drag.export.as_ref().is_some_and(|export| !export.started && export.offer.is_some())
        })
    }

    pub(in crate::engine) fn owns_drag_reply(&self, id: u64) -> bool {
        self.internal_drag.as_ref().and_then(|d| d.export.as_ref()).is_some_and(|e| e.id == id)
    }

    /// A genuine platform start transfers capture without ending the M2
    /// gesture/history span. Its terminal is the authoritative end.
    pub(in crate::engine) fn drag_export_reply(&mut self, cx: &mut Cx<'_, '_>, reply: &DataReply) {
        if !self.owns_drag_reply(reply.request) {
            return;
        }
        cx.begin(TaskKind::FollowUp { activation: false });
        if matches!(&reply.part, DataPart::Update { value: ReplyValue::Bool(true) }) {
            if !self.platform_drag_started() {
                let Some(mut drag) = self.internal_drag.take() else { return };
                if let Some(export) = &mut drag.export {
                    export.started = true;
                }
                // Capture really passed to the shell. Do not fabricate a
                // pointer packet or close the still-running history span.
                let mut steps = Vec::new();
                self.pointer.cancel(CancelCause::CaptureLost, &cx.tree(), &mut steps);
                self.run_steps(cx, &mut steps, false);
                self.update_capture(cx, self.hit);
                self.internal_drag = Some(drag);
                self.set_drop_target(cx, None);
                cx.out.drag_projection = Some(None);
            }
            self.end_task(cx);
            self.follow_ups(cx);
            return;
        }
        if matches!(&reply.part, DataPart::Update { value: ReplyValue::Bool(false) })
            && !self.platform_drag_started()
        {
            if let Some(drag) = &mut self.internal_drag
                && let Some(export) = &mut drag.export
                && export.offer.is_none()
            {
                // Only the image is renewed. This is the same captured M2
                // value and grant ledger, not another ClaimStart or request.
                match cx.program.refresh_drag_offer(
                    export.id,
                    &drag.payload,
                    export.input,
                    export.pointer,
                    export.effect,
                ) {
                    Ok(offer) => export.offer = offer,
                    Err(error) => cx.out.diagnostics.push(Diagnostic::new(error.code, error.message)),
                }
            }
            self.end_task(cx);
            self.follow_ups(cx);
            return;
        }
        if matches!(&reply.part, DataPart::Update { .. }) {
            self.end_task(cx);
            self.follow_ups(cx);
            return;
        }
        let started = self.platform_drag_started();
        let accepted = started && matches!(&reply.part, DataPart::End { value: ReplyValue::Bool(true) });
        cx.program.close_drag_offer(reply.request);
        if !started {
            // Unavailable/stale offers leave the same in-window gesture alive.
            if let Some(drag) = &mut self.internal_drag {
                drag.export = None;
            }
        } else if let Some(mut drag) = self.internal_drag.take() {
            if let Some(export) = drag.export.take() {
                cx.program.history_input(HistoryInput::PointerEnd(export.pointer));
            }
            cx.readout(drag.projection.item, "manipulation.dragging", Value::Boolean(false));
            let payload = Payload::none()
                .field("payload", drag.payload)
                .call("position", point_call(self.last_position.unwrap_or(drag.press)))
                .field("dropped", Value::Boolean(accepted))
                .thing("target", None);
            cx.dispatch(drag.projection.item, &Event::new("manipulation.draggable.end"), &payload);
            self.drain(cx);
            self.set_drop_target(cx, None);
            cx.out.drag_projection = Some(None);
        }
        self.end_task(cx);
        self.follow_ups(cx);
    }
}
