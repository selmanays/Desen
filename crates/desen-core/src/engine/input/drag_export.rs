//! M2's optional platform transport stays attached to the real native gesture.
use super::*;
use desen_frame::{DataPart, DataReply, DragOffer, ReplyValue};

#[derive(Debug)]
pub(super) struct NativeDrag {
    pub(super) id: u64,
    pub(super) pointer: u64,
    pub(super) input: u64,
    pub(super) effect: desen_frame::DragEffect,
    pub(super) offer: Option<DragOffer>,
    pub(super) started: bool,
    pub(super) preparing: bool,
    pub(super) mode: Option<desen_frame::DragPreparationMode>,
    pub(super) custody: bool,
    pub(super) position: Point,
    pub(super) source_epoch: u64,
    pub(super) image_required: bool,
    pub(super) press: Point,
    pub(super) slop: f32,
}

impl InputState {
    pub(super) fn pending_native_custody(&self, pointer: u64) -> bool {
        self.pressed_drag.as_ref().is_some_and(|press| {
            press.pointer == pointer
                && self.pressed_drag_matches(press, press.source)
                && press.native.as_ref().is_some_and(|native| {
                    native.custody && native.mode == Some(desen_frame::DragPreparationMode::Query)
                })
        })
    }

    fn retire_native_custody(&mut self, cx: &mut Cx<'_, '_>) {
        let custody = self
            .pressed_drag
            .as_ref()
            .and_then(|press| press.native.as_ref())
            .is_some_and(|native| native.custody);
        self.retire_pressed_drag(cx);
        if custody && self.pressed_drag.is_none() {
            let mut steps = Vec::new();
            self.pointer.cancel(CancelCause::CaptureLost, &cx.tree(), &mut steps);
            self.run_steps(cx, &mut steps, false);
        }
    }

    fn query_native_provider(&mut self, cx: &mut Cx<'_, '_>, reply: &DataReply, query: &NativeBegin) {
        use desen_frame::DragPreparationMode::{Data, Query};
        self.retire_native_custody(cx);
        let current = self.pressed_drag.as_ref().and_then(|press| {
            let native = press.native.as_ref()?;
            (native.id == reply.request
                && native.input == query.input
                && native.pointer == query.pointer
                && native.source_epoch == query.source_epoch
                && matches!(native.mode, Some(Data | Query))
                && !native.started)
                .then(|| (press.source, press.payload.clone(), native.effect))
        });
        let Some((source, payload, effect)) = current else { return };
        let source_now = {
            let claims = self.native_claims(cx, self.pointer.capture_target());
            self.pointer.native_provider_source(&claims, self.window.is_held("Space"))
        };
        if source_now != Some(source) || !self.pointer.reserve_native_drag(source) {
            return;
        }
        let visible = cx.leaf(source, leaf!("manipulation.draggable.preview")) != sym("hidden");
        let offer = match cx.program.refresh_drag_offer(
            reply.request,
            &payload,
            query.input,
            query.pointer,
            effect,
        ) {
            Ok(Some(offer)) => offer,
            Ok(None) => return,
            Err(error) => {
                cx.out.diagnostics.push(Diagnostic::new(error.code, error.message));
                return;
            }
        };
        if let Some(native) = self.pressed_drag.as_mut().and_then(|press| press.native.as_mut()) {
            native.mode = Some(Query);
            native.position = query.position;
            native.image_required = visible;
            native.offer = Some(offer);
        }
        if let Some((matrix, frame)) = cx.pipeline.drag_pose(source) {
            cx.out.drag_projection = Some(Some(crate::engine::pipeline::DragProjection {
                item: source,
                kind: crate::engine::pipeline::DragKind::Preparation { visible },
                matrix,
                frame,
                offset: layout::Point::ZERO,
            }));
        }
    }
    pub(super) fn platform_drag_started(&self) -> bool {
        self.internal_drag.as_ref().and_then(|drag| drag.export.as_ref()).is_some_and(|export| export.started)
    }

    pub(super) fn prepare_drag_export(&mut self, cx: &mut Cx<'_, '_>) {
        let Some(drag) = self.internal_drag.as_ref() else { return };
        if drag.export.is_some() {
            return;
        }
        if !matches!(drag.projection.kind, crate::engine::pipeline::DragKind::Payload { .. }) {
            return;
        }
        let Some((pointer, input)) = self.drag_press else { return };
        if self.pointer.sequence_pointer() != Some(pointer) {
            return;
        }
        let Some(effect) = self.captured_drag_effect() else { return };
        let Some(slop) = self.pointer.native_drag_slop() else { return };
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
                        preparing: false,
                        mode: None,
                        custody: false,
                        position: drag.press,
                        source_epoch: drag.projection.item,
                        image_required: matches!(
                            drag.projection.kind,
                            crate::engine::pipeline::DragKind::Payload { visible: true }
                        ),
                        press: drag.press,
                        slop,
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
        if let Some(export) = self.pressed_drag.as_mut().and_then(|press| press.native.as_mut()) {
            return prepared_request(export, pipeline, view);
        }
        let drag = self.internal_drag.as_mut()?;
        let export = drag.export.as_mut()?;
        if export.preparing {
            return prepared_request(export, pipeline, view);
        }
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
            || self.pressed_drag.as_ref().and_then(|press| press.native.as_ref()).is_some_and(|e| e.id == id)
    }

    /// A genuine platform start transfers capture without ending the M2
    /// gesture/history span. Its terminal is the authoritative end.
    pub(in crate::engine) fn drag_export_reply(&mut self, cx: &mut Cx<'_, '_>, reply: &DataReply) {
        if !self.owns_drag_reply(reply.request) {
            return;
        }
        cx.begin(TaskKind::FollowUp { activation: false });
        if let Some(query) = NativeBegin::read_kind(reply, "native-drag-query") {
            self.query_native_provider(cx, reply, &query);
            self.end_task(cx);
            self.follow_ups(cx);
            return;
        }
        if let Some(custody) = NativeBegin::read_kind(reply, "native-drag-custody") {
            self.retire_native_custody(cx);
            if let Some(native) = self.pressed_drag.as_mut().and_then(|press| press.native.as_mut())
                && native.mode == Some(desen_frame::DragPreparationMode::Query)
                && native.offer.is_none()
                && native.id == reply.request
                && native.input == custody.input
                && native.pointer == custody.pointer
                && native.source_epoch == custody.source_epoch
            {
                native.custody = true;
            }
            self.end_task(cx);
            self.follow_ups(cx);
            return;
        }
        if let Some(begin) = NativeBegin::read(reply) {
            let current = self
                .pressed_drag
                .as_ref()
                .and_then(|press| press.native.as_ref())
                .or_else(|| self.internal_drag.as_ref().and_then(|drag| drag.export.as_ref()));
            let source = current
                .filter(|export| {
                    export.preparing
                        && export.offer.is_none()
                        && export.id == reply.request
                        && export.input == begin.input
                        && export.pointer == begin.pointer
                        && export.source_epoch == begin.source_epoch
                })
                .map(|export| {
                    (
                        export.source_epoch,
                        export.mode != Some(desen_frame::DragPreparationMode::Press),
                        export.press,
                    )
                });
            if let Some((source, acknowledge, pressed)) = source {
                self.retire_native_custody(cx);
                // Native callbacks carry actual device-window pixels. The
                // receiving owner resolves them against its current Frame;
                // the approved Web reservation keeps its pressed local basis.
                let position = if acknowledge {
                    cx.pipeline.drag_input_basis(cx.env.density).and_then(|basis| {
                        Some((
                            native_local_position(&basis, begin.position)?,
                            native_local_position(&basis, pressed)?,
                        ))
                    })
                } else {
                    Some((begin.position, pressed))
                };
                let mut steps = Vec::new();
                let started = self.platform_drag_started()
                    || self.owns_drag_reply(reply.request)
                        && position.is_some_and(|(position, origin)| {
                            self.pointer.begin_native_drag(&cx.tree(), source, position, origin, &mut steps)
                        });
                if started {
                    if let Some(native) = self.pressed_drag.as_mut().and_then(|press| press.native.as_mut())
                        && let Some((position, _)) = position
                    {
                        native.position = position;
                    }
                    self.run_steps(cx, &mut steps, false);
                    self.accept_platform_drag(cx);
                }
                if acknowledge && self.owns_drag_reply(reply.request) {
                    cx.out.requests.push(Request::DragAdmission { id: reply.request, started });
                }
            }
            self.end_task(cx);
            self.follow_ups(cx);
            return;
        }
        if self
            .pressed_drag
            .as_ref()
            .and_then(|press| press.native.as_ref())
            .is_some_and(|export| export.id == reply.request)
        {
            // Terminal preparation failure never destroys the approved local
            // Value snapshot or manufactures a fresh native transfer.
            if !matches!(reply.part, DataPart::Update { .. })
                && let Some(export) = self.pressed_drag.as_mut().and_then(|press| press.native.take())
            {
                cx.program.close_drag_offer(export.id);
                cx.out.drag_projection = Some(None);
                if export.custody {
                    let mut steps = Vec::new();
                    self.pointer.cancel(CancelCause::CaptureLost, &cx.tree(), &mut steps);
                    self.run_steps(cx, &mut steps, false);
                    self.discard_pressed_drag(cx);
                }
            }
            self.end_task(cx);
            self.follow_ups(cx);
            return;
        }
        if matches!(&reply.part, DataPart::Update { value: ReplyValue::Bool(true) }) {
            self.accept_platform_drag(cx);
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

impl InputState {
    fn accept_platform_drag(&mut self, cx: &mut Cx<'_, '_>) {
        if self.platform_drag_started() {
            return;
        }
        let Some(mut drag) = self.internal_drag.take() else { return };
        if let Some(export) = &mut drag.export {
            export.started = true;
        }
        let mut steps = Vec::new();
        self.pointer.cancel(CancelCause::CaptureLost, &cx.tree(), &mut steps);
        self.run_steps(cx, &mut steps, false);
        self.update_capture(cx, self.hit);
        self.internal_drag = Some(drag);
        self.set_drop_target(cx, None);
        cx.out.drag_projection = Some(None);
    }
}

fn prepared_request(
    export: &mut NativeDrag,
    pipeline: &mut Pipeline,
    view: &super::super::pipeline::View,
) -> Option<Request> {
    let mode = export.mode?;
    let to_local = pipeline.drag_input_basis(view.density)?;
    let mut offer = export.offer.take()?;
    let preview = if mode != desen_frame::DragPreparationMode::Data && export.image_required {
        let position = if mode == desen_frame::DragPreparationMode::Query {
            native_local_position(&to_local, export.position)?
        } else {
            export.position
        };
        offer.image = pipeline.drag_export_image(view, position).map(Box::new);
        if mode == desen_frame::DragPreparationMode::Query
            && let Some(image) = &mut offer.image
        {
            // This is the real query point, independent of Source motion
            // between the data phase and this completed current Frame.
            image.position = export.position;
        }
        pipeline.take_prepared_projection()
    } else {
        None
    };
    pipeline.finish_drag_preparation();
    Some(Request::DragPrepare(Box::new(desen_frame::DragPreparation {
        mode,
        offer,
        preview,
        image_required: export.image_required,
        source_epoch: export.source_epoch,
        press: export.press,
        slop: export.slop,
        to_local,
    })))
}

/// Capture the real press through the same Frame that received its input,
/// before a handler's later source geometry is painted or published.
pub(super) fn native_window_position(pipeline: &Pipeline, density: f64, position: Point) -> Option<Point> {
    let basis = pipeline.drag_input_basis(density)?;
    mapped_native_position(layout::Matrix(basis.map(f64::from)).inverse()?, position)
}

/// Resolve a real native callback in the receiving Frame's current basis.
fn native_local_position(basis: &desen_frame::Transform, position: Point) -> Option<Point> {
    mapped_native_position(layout::Matrix(basis.map(f64::from)), position)
}

fn mapped_native_position(matrix: layout::Matrix, position: Point) -> Option<Point> {
    let local = matrix.apply(layout::Point::new(f64::from(position.x), f64::from(position.y)))?;
    let local = Point { x: local.x as f32, y: local.y as f32 };
    (local.x.is_finite() && local.y.is_finite()).then_some(local)
}

/// Strict typed receipt carried by the existing structural DataReply codec.
struct NativeBegin {
    input: u64,
    pointer: u64,
    source_epoch: u64,
    position: Point,
}
impl NativeBegin {
    fn read(reply: &DataReply) -> Option<Self> {
        Self::read_kind(reply, "native-drag-begin")
    }
    fn read_kind(reply: &DataReply, expected: &str) -> Option<Self> {
        let DataPart::Update { value: ReplyValue::Record(fields) } = &reply.part else { return None };
        if fields.len() != 5 {
            return None;
        }
        let field = |name: &str| fields.iter().find(|(key, _)| key == name).map(|(_, value)| value);
        if !matches!(field("kind"), Some(ReplyValue::Text(kind)) if kind == expected) {
            return None;
        }
        let id = |name: &str| match field(name)? {
            ReplyValue::Text(value) => value.parse::<u64>().ok(),
            _ => None,
        };
        let ReplyValue::Record(position) = field("position")? else { return None };
        if position.len() != 2 {
            return None;
        }
        let coordinate = |name: &str| {
            let ReplyValue::Number(value) = &position.iter().find(|(key, _)| key == name)?.1 else {
                return None;
            };
            let value = *value as f32;
            value.is_finite().then_some(value)
        };
        Some(Self {
            input: id("input")?,
            pointer: id("pointer")?,
            source_epoch: id("source-epoch")?,
            position: Point { x: coordinate("x")?, y: coordinate("y")? },
        })
    }
}

#[cfg(test)]
impl NativeDrag {
    pub(super) fn oracle_snapshot(&self) -> crate::runtime::OracleValue {
        use crate::engine::oracle::{point, tag};
        use crate::runtime::oracle::{boolean, optional, record, uint};
        record([
            ("id", uint(self.id)),
            ("pointer", uint(self.pointer)),
            ("input", uint(self.input)),
            ("effect", tag(self.effect)),
            ("offer", optional(self.offer.as_ref(), oracle_offer)),
            ("started", boolean(self.started)),
            ("preparing", boolean(self.preparing)),
            ("mode", optional(self.mode, tag)),
            ("custody", boolean(self.custody)),
            ("position", point(self.position)),
            ("source-epoch", uint(self.source_epoch)),
            ("image-required", boolean(self.image_required)),
            ("press", point(self.press)),
            ("slop-bits", uint(u64::from(self.slop.to_bits()))),
        ])
    }
}
#[cfg(test)]
fn oracle_offer(offer: &desen_frame::DragOffer) -> crate::runtime::OracleValue {
    use crate::engine::oracle::{point, tag};
    use crate::runtime::{
        OracleValue,
        oracle::{optional, real, record, sequence, text, uint},
    };
    fn file(f: &desen_frame::File) -> OracleValue {
        record([
            ("reference", uint(f.reference)),
            ("name", text(&f.name)),
            ("mime-type", text(&f.mime_type)),
            ("size", uint(f.size)),
            ("bytes", optional(f.bytes.as_ref(), |v| OracleValue::Bytes(v.clone()))),
        ])
    }
    record([
        ("id", uint(offer.id)),
        ("input", uint(offer.input)),
        ("pointer", uint(offer.pointer)),
        ("effect", tag(offer.effect)),
        ("text", optional(offer.text.as_deref(), text)),
        (
            "files",
            sequence(offer.files.iter().map(|f| {
                record([
                    ("name", text(&f.name)),
                    ("mime-type", text(&f.mime_type)),
                    ("size", uint(f.size)),
                    (
                        "source",
                        match &f.source {
                            desen_frame::PartContent::Bytes(v) => OracleValue::Bytes(v.clone()),
                            desen_frame::PartContent::File(f) => file(f),
                        },
                    ),
                ])
            })),
        ),
        (
            "image",
            optional(offer.image.as_ref(), |i| {
                record([
                    ("layer", uint(i.layer)),
                    ("bounds", sequence(i.bounds.iter().copied().map(real))),
                    ("position", point(i.position)),
                ])
            }),
        ),
    ])
}
