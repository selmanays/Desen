//! External drops use the ordinary input task and the running grant ledger.
use super::*;
use desen_frame::{DropInput, DropPhase};

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ExternalDrop {
    target: Option<ThingId>,
    kinds: DropKinds,
    pub(super) active: bool,
}

#[derive(Debug, Clone, Copy, Default)]
struct DropKinds {
    files: bool,
    text: bool,
    payload: bool,
}

impl InputState {
    pub(in crate::engine) fn drop_input(&mut self, cx: &mut Cx<'_, '_>, input: &DropInput) {
        cx.modality(Modality::Pointer);
        cx.begin(TaskKind::Input { activation: input.phase == DropPhase::Drop });
        let kinds = DropKinds {
            files: !input.files.is_empty() || input.offered.contains(&desen_frame::ClipboardFormat::Files),
            text: input.text.is_some() || input.offered.contains(&desen_frame::ClipboardFormat::PlainText),
            payload: false,
        };
        let target = if input.phase == DropPhase::Leave
            || !input.position.x.is_finite()
            || !input.position.y.is_finite()
        {
            None
        } else {
            hit_at(cx.pipeline, input.position).and_then(|hit| {
                let chain: Vec<_> = cx.tree().chain(hit).collect();
                chain.into_iter().find(|&thing| self.accepts_drop(cx, thing, kinds))
            })
        };
        self.external_drop.active = matches!(input.phase, DropPhase::Enter | DropPhase::Over);
        self.external_drop.kinds = kinds;
        self.set_drop_target(cx, target);
        if input.phase == DropPhase::Drop {
            if let Some(target) = target {
                match cx.program.input_files(&input.files) {
                    Ok(files) => {
                        let payload = Payload::none()
                            .field("payload", Value::None)
                            .field("files", files)
                            .field("text", input.text.as_deref().map_or(Value::None, text))
                            .call("position", point_call(input.position))
                            .thing("source", None)
                            .field("modifiers", modifiers_value(input.modifiers, cx.os()));
                        let outcome =
                            cx.dispatch(target, &Event::new("manipulation.droppable.drop"), &payload);
                        self.drain(cx);
                        // I10 uses the existing text model: its normalization,
                        // caret, selection, history and readonly rules remain one owner.
                        if !outcome.prevented
                            && kinds.text
                            && self.accepts_drop(cx, target, kinds)
                            && self.is_text_input(cx, target)
                            && config_of(cx, target).is_some_and(|c| c.editable && !c.readonly)
                        {
                            self.set_focus(cx, Some(target), TaskModality::Pointer, false);
                            if let Some(point) = cx.tree().to_local(target, input.position)
                                && let Some(outcome) = self.with_layout(cx, target, |model, layout, t| {
                                    model.pointer_press(point, 1, false, t, &UNICODE, layout)
                                })
                            {
                                self.apply(cx, target, outcome, false);
                            }
                            self.clipboard_default(
                                cx,
                                ClipboardCommand::Paste,
                                input.text.as_deref(),
                                target,
                            );
                        }
                        cx.out.consumed = true;
                    }
                    Err(error) => cx.out.diagnostics.push(Diagnostic::new(error.code, error.message)),
                }
            }
            self.set_drop_target(cx, None);
        } else {
            cx.out.consumed |= target.is_some();
        }
        self.end_task(cx);
        self.follow_ups(cx);
    }

    fn accepts_drop(&mut self, cx: &mut Cx<'_, '_>, thing: ThingId, kinds: DropKinds) -> bool {
        if !cx.tree().can_receive(thing)
            || cx.program.mounted(thing) == Some(false)
            || cx.program.navigation_target(Some(thing)) != Some(thing)
            || !self.editable(cx, thing)
        {
            return false;
        }
        let chain: Vec<_> = cx.tree().chain(thing).collect();
        if !chain.into_iter().all(|id| {
            cx.leaf(id, leaf!("existence.enabled")) != Value::Boolean(false)
                && cx.leaf(id, leaf!("existence.visible")) != Value::Boolean(false)
        }) {
            return false;
        }
        let accepts = matches!(cx.leaf(thing, leaf!("manipulation.droppable.accepts")), Value::List(accepted)
            if accepted.iter().any(|kind| matches!(kind, Value::Symbol(kind)
                if (kinds.files && &**kind == "files") || (kinds.text && &**kind == "plain-text") || (kinds.payload && &**kind == "payload"))));
        accepts || kinds.text && config_of(cx, thing).is_some_and(|c| c.editable && !c.readonly)
    }

    pub(super) fn set_drop_target(&mut self, cx: &mut Cx<'_, '_>, target: Option<ThingId>) {
        if self.external_drop.target == target {
            return;
        }
        if let Some(old) = self.external_drop.target.take() {
            cx.readout(old, "manipulation.drag-over", Value::Boolean(false));
        }
        self.external_drop.target = target;
        if let Some(target) = target {
            cx.readout(target, "manipulation.drag-over", Value::Boolean(true));
        }
    }

    pub(in crate::engine) fn exit_drop_scope(&mut self, cx: &mut Cx<'_, '_>) -> bool {
        if self.external_drop.target.is_none() && !self.external_drop.active {
            return false;
        }
        cx.begin(TaskKind::Input { activation: false });
        self.cancel_drop(cx);
        self.end_task(cx);
        self.follow_ups(cx);
        true
    }

    pub(in crate::engine) fn clear_drop_preview(&mut self, cx: &mut Cx<'_, '_>) {
        self.cancel_drop(cx);
    }

    pub(super) fn reconcile_drop(&mut self, cx: &mut Cx<'_, '_>) {
        if self.internal_drag.is_some() {
            return;
        }
        let kinds = self.external_drop.kinds;
        if self.external_drop.target.is_some_and(|target| !self.accepts_drop(cx, target, kinds)) {
            self.set_drop_target(cx, None);
        }
    }

    pub(super) fn cancel_drop(&mut self, cx: &mut Cx<'_, '_>) {
        self.external_drop.active = false;
        self.set_drop_target(cx, None);
    }
}

/// One immutable value held by the actual completed primary press. It is
/// moved into the running gesture, never re-read at SLOP or native export.
#[derive(Debug)]
pub(super) struct PressedDrag {
    pub(super) source: ThingId,
    pub(super) pointer: u64,
    input: u64,
    window: u64,
    pub(super) payload: Value,
    effect: desen_frame::DragEffect,
    selected_text: bool,
    pub(super) native: Option<Box<super::drag_export::NativeDrag>>,
    preview_visible: bool,
}

#[derive(Debug)]
pub(super) struct InternalDrag {
    pub(super) projection: crate::engine::pipeline::DragProjection,
    pub(super) payload: Value,
    selected_text: bool,
    mode: InternalMode,
    pub(super) press: Point,
    pub(super) export: Option<Box<super::drag_export::NativeDrag>>,
}

#[derive(Debug)]
enum InternalMode {
    Payload { cursor: Cursor },
    Reorder { source: ThingId, from: usize, across: bool, group: Option<Rc<str>> },
}

impl InputState {
    pub(super) fn freeze_pressed_drag(&mut self, cx: &mut Cx<'_, '_>, input: &PointerInput, id: u64) {
        if self.drag_press != Some((input.pointer, id)) {
            return;
        }
        // The real press and every queued follow-up have committed. This
        // read-only follow-up uses the ordinary task/savepoint/evaluation
        // budget; it dispatches no early drag event or synthetic input.
        let previous = (cx.out.kind, cx.out.builtins, cx.out.propagation);
        let diagnostics = cx.out.diagnostics.len();
        cx.begin(TaskKind::FollowUp { activation: false });
        let candidate = self.native_drag_source(cx, input).and_then(|source| {
            let (payload, effect, selected_text) = self.pressed_drag_value(cx, source)?;
            let preview_visible = cx.leaf(source, leaf!("manipulation.draggable.preview")) != sym("hidden");
            let mode = if cx.env.shell == desen_frame::ShellKind::Web {
                desen_frame::DragPreparationMode::Press
            } else {
                desen_frame::DragPreparationMode::Data
            };
            let native_press = if mode == desen_frame::DragPreparationMode::Data {
                super::drag_export::native_window_position(cx.pipeline, cx.env.density, input.position)
            } else {
                Some(input.position)
            };
            let native = native_press.and_then(|press| {
                match cx.program.drag_offer(&payload, id, input.pointer, effect) {
                    Ok(Some(offer)) => Some(Box::new(super::drag_export::NativeDrag {
                        id: offer.id,
                        input: id,
                        pointer: input.pointer,
                        effect,
                        offer: Some(offer),
                        started: false,
                        preparing: true,
                        source_epoch: source,
                        image_required: preview_visible,
                        press,
                        slop: self.pointer.native_drag_slop()?,
                        mode: Some(mode),
                        custody: false,
                        position: input.position,
                    })),
                    Ok(None) => None,
                    Err(error) => {
                        cx.out.diagnostics.push(Diagnostic::new(error.code, error.message));
                        None
                    }
                }
            });
            Some(Box::new(PressedDrag {
                source,
                pointer: input.pointer,
                input: id,
                window: self.window_revision,
                payload,
                effect,
                selected_text,
                native,
                preview_visible,
            }))
        });
        cx.end();
        (cx.out.kind, cx.out.builtins, cx.out.propagation) = previous;
        // A failed evaluation/savepoint may have returned a fallback value.
        // It must not authorize a value captured before that task failed.
        let completed = !cx.out.diagnostics[diagnostics..]
            .iter()
            .any(|diagnostic| diagnostic.is_error() || diagnostic.code == "R7211");
        self.pressed_drag = candidate;
        if !completed {
            self.discard_pressed_drag(cx);
        }
        self.retire_pressed_drag(cx);
        if let Some(press) = self.pressed_drag.as_ref()
            && press
                .native
                .as_ref()
                .is_some_and(|native| native.mode == Some(desen_frame::DragPreparationMode::Press))
            && self.pointer.reserve_native_drag(press.source)
            && let Some((matrix, frame)) = cx.pipeline.drag_pose(press.source)
        {
            cx.out.drag_projection = Some(Some(crate::engine::pipeline::DragProjection {
                item: press.source,
                kind: crate::engine::pipeline::DragKind::Preparation { visible: press.preview_visible },
                matrix,
                frame,
                offset: layout::Point::ZERO,
            }));
        }
        cx.out.native_drag_ready = self.pressed_drag.is_some();
    }

    fn pressed_drag_value(
        &mut self,
        cx: &mut Cx<'_, '_>,
        source: ThingId,
    ) -> Option<(Value, desen_frame::DragEffect, bool)> {
        if let Some((payload, effect)) = self.selected_text_payload(cx, source) {
            return Some((payload, effect, true));
        }
        let effect = match cx.leaf(source, leaf!("manipulation.draggable.effect")) {
            Value::Symbol(effect) => match &*effect {
                "move" => desen_frame::DragEffect::Move,
                "copy" => desen_frame::DragEffect::Copy,
                "link" => desen_frame::DragEffect::Link,
                _ => return None,
            },
            _ => return None,
        };
        Some((cx.leaf(source, leaf!("manipulation.payload")), effect, false))
    }

    pub(super) fn pressed_drag_matches(&self, press: &PressedDrag, source: ThingId) -> bool {
        press.source == source
            && press.window == self.window_revision
            && self.drag_press == Some((press.pointer, press.input))
            && self.pointer.sequence_pointer() == Some(press.pointer)
    }

    fn selected_drag_owner_live(&self, source: ThingId) -> bool {
        self.window_text_owner_live(source)
            || self.focus.focused_thing() == Some(source)
                && self.texts.get(&source).is_some_and(|model| {
                    model.config().editable && !model.config().secure && model.preedit().is_none()
                })
    }

    /// Claim metadata consults the same frozen owner after the temporary
    /// selection-press candidate retires. It never re-reads a live range.
    pub(super) fn captured_selected_text_source(&self) -> Option<ThingId> {
        if let Some(press) = self.pressed_drag.as_ref().filter(|press| {
            press.selected_text
                && self.pressed_drag_matches(press, press.source)
                && self.selected_drag_owner_live(press.source)
        }) {
            return Some(press.source);
        }
        let drag = self.internal_drag.as_ref().filter(|drag| drag.selected_text)?;
        let source = drag.projection.item;
        (self.selected_drag_owner_live(source)
            && self
                .pointer
                .active_claim()
                .is_some_and(|claim| claim.kind == ClaimKind::Drag && claim.thing == source))
        .then_some(source)
    }

    pub(super) fn discard_pressed_drag(&mut self, cx: &mut Cx<'_, '_>) {
        if let Some(press) = self.pressed_drag.take()
            && let Some(native) = press.native
        {
            cx.program.close_drag_offer(native.id);
            cx.out.requests.push(Request::RequestCancel { id: native.id });
            cx.out.drag_projection = Some(None);
        }
    }

    pub(super) fn retire_pressed_drag(&mut self, cx: &mut Cx<'_, '_>) {
        if self.pressed_drag.as_ref().is_some_and(|press| {
            !self.pressed_drag_matches(press, press.source)
                || press.selected_text && !self.selected_drag_owner_live(press.source)
                || !cx.tree().can_receive(press.source)
                || cx.program.mounted(press.source) == Some(false)
        }) {
            self.discard_pressed_drag(cx);
        }
    }

    pub(super) fn drag_offer(&mut self, cx: &mut Cx<'_, '_>, item: ThingId) -> bool {
        matches!(cx.leaf(item, leaf!("manipulation.draggable.effect")), Value::Symbol(effect)
            if matches!(&*effect, "move" | "copy" | "link"))
    }

    pub(super) fn reorder_owner(&mut self, cx: &mut Cx<'_, '_>, item: ThingId) -> Option<ThingId> {
        let parent = PointerTree::parent(&cx.tree(), item)?;
        let entry = cx.pipeline.entry_of(item)?;
        if !entry.facts.shown || !entry.position.in_flow() || !self.editable(cx, item) {
            return None;
        }
        self.reorder_container(cx, parent).then_some(parent)
    }

    fn reorder_container(&mut self, cx: &mut Cx<'_, '_>, container: ThingId) -> bool {
        cx.tree().can_receive(container)
            && self.editable(cx, container)
            && matches!(cx.leaf(container, leaf!("manipulation.reorderable.scope")), Value::Symbol(scope)
                if matches!(&*scope, "within" | "across"))
            && cx
                .pipeline
                .entry_of(container)
                .and_then(|entry| cx.pipeline.tree.style(entry.node))
                .is_some_and(|style| {
                    matches!(
                        style.flow,
                        layout::Flow::Horizontal
                            | layout::Flow::Vertical
                            | layout::Flow::Wrap { .. }
                            | layout::Flow::Grid { .. }
                    )
                })
    }

    fn reorder_members(&self, cx: &Cx<'_, '_>, container: ThingId, omit: Option<ThingId>) -> Vec<ThingId> {
        cx.pipeline.drag_members(container, omit)
    }

    pub(super) fn start_internal_drag(&mut self, cx: &mut Cx<'_, '_>, item: ThingId, reorder: bool) {
        use crate::engine::pipeline::{DragKind, DragProjection};
        self.end_internal_drag(cx, true);
        let (Some(press), Some((matrix, frame))) = (self.press_position, cx.pipeline.drag_pose(item)) else {
            return;
        };
        self.retire_pressed_drag(cx);
        let pressed = if reorder {
            None
        } else {
            let Some(pressed) = self.pressed_drag.take() else { return };
            if !self.pressed_drag_matches(&pressed, item) {
                return;
            }
            Some(pressed)
        };
        let mode = if reorder {
            let Some(source) = self.reorder_owner(cx, item) else { return };
            let Some(from) = self.reorder_members(cx, source, None).iter().position(|thing| *thing == item)
            else {
                return;
            };
            let across = cx.leaf(source, leaf!("manipulation.reorderable.scope")) == sym("across");
            let group = match cx.leaf(source, leaf!("manipulation.reorderable.group")) {
                Value::Text(group) => Some(group),
                _ => None,
            };
            InternalMode::Reorder { source, from, across, group }
        } else {
            let cursor = match pressed.as_ref().map(|press| press.effect) {
                Some(desen_frame::DragEffect::Move) => Cursor::Grabbing,
                Some(desen_frame::DragEffect::Copy) => Cursor::Copy,
                Some(desen_frame::DragEffect::Link) => Cursor::Alias,
                None => return,
            };
            InternalMode::Payload { cursor }
        };
        let kind = match mode {
            InternalMode::Payload { .. } => DragKind::Payload {
                visible: cx.leaf(item, leaf!("manipulation.draggable.preview")) != sym("hidden"),
            },
            InternalMode::Reorder { source, from, .. } => {
                DragKind::Reorder { source, target: Some(source), to: from }
            }
        };
        let (payload, selected_text, export) = match pressed {
            Some(mut press) => {
                if let Some(native) = &mut press.native
                    && native.mode == Some(desen_frame::DragPreparationMode::Data)
                {
                    native.offer = match cx.program.refresh_drag_offer(
                        native.id,
                        &press.payload,
                        native.input,
                        native.pointer,
                        native.effect,
                    ) {
                        Ok(offer) => offer,
                        Err(error) => {
                            cx.out.diagnostics.push(Diagnostic::new(error.code, error.message));
                            None
                        }
                    };
                    native.preparing = false;
                    native.mode = None;
                }
                (press.payload, press.selected_text, press.native)
            }
            None => (cx.leaf(item, leaf!("manipulation.payload")), false, None),
        };
        self.internal_drag = Some(Box::new(InternalDrag {
            projection: DragProjection { item, kind, matrix, frame, offset: layout::Point::ZERO },
            payload: payload.clone(),
            selected_text,
            mode,
            press,
            export,
        }));
        cx.readout(item, "manipulation.dragging", Value::Boolean(true));
        if !reorder {
            let position = self
                .internal_drag
                .as_ref()
                .and_then(|drag| drag.export.as_ref())
                .filter(|native| native.mode == Some(desen_frame::DragPreparationMode::Query))
                .map(|native| native.position)
                .or(self.pointer.position())
                .unwrap_or(press);
            cx.dispatch(
                item,
                &Event::new("manipulation.draggable.start"),
                &Payload::none()
                    .field("payload", payload)
                    .call("position", point_call(position))
                    .field("modifiers", modifiers_value(self.window.modifiers(), cx.os())),
            );
            self.drain(cx);
        }
        if let Some(position) = self.pointer.position() {
            self.move_internal_drag(cx, position);
        }
        self.prepare_drag_export(cx);
    }

    fn internal_target(
        &mut self,
        cx: &mut Cx<'_, '_>,
        drag: &InternalDrag,
        position: Point,
    ) -> (Option<ThingId>, Option<usize>) {
        let Some(hit) = hit_at(cx.pipeline, position) else { return (None, None) };
        let chain: Vec<_> = cx.tree().chain(hit).collect();
        match &drag.mode {
            InternalMode::Payload { .. } => {
                let kinds = DropKinds {
                    files: false,
                    text: matches!(drag.payload, Value::Text(_)),
                    payload: !drag.selected_text,
                };
                (chain.into_iter().find(|thing| self.accepts_drop(cx, *thing, kinds)), None)
            }
            InternalMode::Reorder { source, across, group, .. } => {
                let target = chain.into_iter().find(|target| {
                    if !self.reorder_container(cx, *target) || contains(&cx.tree(), drag.projection.item, *target) { return false; }
                    *target == *source || *across && group.is_some()
                        && cx.leaf(*target, leaf!("manipulation.reorderable.scope")) == sym("across")
                        && matches!(cx.leaf(*target, leaf!("manipulation.reorderable.group")), Value::Text(other) if Some(&other) == group.as_ref())
                });
                let Some(target) = target else { return (None, None) };
                let Some(point) = cx.pipeline.drag_content_point(
                    target,
                    layout::Point::new(f64::from(position.x), f64::from(position.y)),
                ) else {
                    return (None, None);
                };
                let Some(entry) = cx.pipeline.entry_of(target) else { return (None, None) };
                let Some(style) = cx.pipeline.tree.style(entry.node) else { return (None, None) };
                let rtl = entry.direction == layout::Direction::Rtl;
                let mut to = 0;
                for member in self.reorder_members(cx, target, Some(drag.projection.item)) {
                    let Some(child) = cx.pipeline.entry_of(member) else { continue };
                    let Some(laid) = cx.pipeline.layout.node(child.node) else { continue };
                    let frame = laid.frame;
                    let before_x = if rtl {
                        frame.x + frame.width / 2.0 > point.x
                    } else {
                        frame.x + frame.width / 2.0 < point.x
                    };
                    let before = match style.flow {
                        layout::Flow::Horizontal => before_x,
                        layout::Flow::Vertical => frame.y + frame.height / 2.0 < point.y,
                        layout::Flow::Wrap { .. } | layout::Flow::Grid { .. } => {
                            let Some((start, end)) = cx.pipeline.layout.flow_band(entry.node, child.node)
                            else {
                                return (None, None);
                            };
                            point.y > end || point.y >= start && before_x
                        }
                        _ => return (None, None),
                    };
                    if before {
                        to += 1;
                    }
                }
                (Some(target), Some(to))
            }
        }
    }

    pub(super) fn move_internal_drag(&mut self, cx: &mut Cx<'_, '_>, position: Point) {
        if self.platform_drag_started() {
            return;
        }
        use crate::engine::pipeline::DragKind;
        let Some(mut drag) = self.internal_drag.take() else { return };
        let (target, to) = self.internal_target(cx, &drag, position);
        match &drag.mode {
            InternalMode::Payload { .. } => {
                self.external_drop.kinds = DropKinds {
                    files: false,
                    text: matches!(drag.payload, Value::Text(_)),
                    payload: !drag.selected_text,
                };
                drag.projection.kind = DragKind::Payload {
                    visible: cx.leaf(drag.projection.item, leaf!("manipulation.draggable.preview"))
                        != sym("hidden"),
                };
            }
            InternalMode::Reorder { source, .. } => {
                if let DragKind::Reorder { to: previous, .. } = drag.projection.kind {
                    drag.projection.kind =
                        DragKind::Reorder { source: *source, target, to: to.unwrap_or(previous) };
                }
            }
        }
        drag.projection.offset =
            layout::Point::new(f64::from(position.x - drag.press.x), f64::from(position.y - drag.press.y));
        self.set_drop_target(cx, target);
        cx.out.drag_projection = Some(Some(drag.projection));
        self.internal_drag = Some(drag);
    }

    pub(super) fn end_internal_drag(&mut self, cx: &mut Cx<'_, '_>, cancelled: bool) {
        if self.platform_drag_started() && !cancelled {
            return;
        }
        if !cancelled && let Some(position) = self.pointer.position().or(self.last_position) {
            self.move_internal_drag(cx, position);
        }
        let Some(mut drag) = self.internal_drag.take() else { return };
        if let Some(export) = drag.export.take() {
            cx.program.close_drag_offer(export.id);
            cx.out.requests.push(Request::RequestCancel { id: export.id });
        }
        let target = if cancelled { None } else { self.external_drop.target };
        cx.readout(drag.projection.item, "manipulation.dragging", Value::Boolean(false));
        match drag.mode {
            InternalMode::Payload { .. } => {
                if let Some(target) = target {
                    let payload = Payload::none()
                        .field("payload", if drag.selected_text { Value::None } else { drag.payload.clone() })
                        .field("files", Value::list(Vec::new()))
                        .field(
                            "text",
                            match &drag.payload {
                                Value::Text(_) => drag.payload.clone(),
                                _ => Value::None,
                            },
                        )
                        .call("position", point_call(self.pointer.position().unwrap_or(drag.press)))
                        .thing("source", Some(drag.projection.item))
                        .field("modifiers", modifiers_value(self.window.modifiers(), cx.os()));
                    let outcome = cx.dispatch(target, &Event::new("manipulation.droppable.drop"), &payload);
                    self.drain(cx);
                    if !outcome.prevented
                        && let Value::Text(text) = &drag.payload
                    {
                        self.drop_text_default(
                            cx,
                            target,
                            self.pointer.position().unwrap_or(drag.press),
                            text,
                        );
                    }
                }
                let payload = Payload::none()
                    .field("payload", drag.payload)
                    .call("position", point_call(self.pointer.position().unwrap_or(drag.press)))
                    .field("dropped", Value::Boolean(target.is_some()))
                    .thing("target", target);
                cx.dispatch(drag.projection.item, &Event::new("manipulation.draggable.end"), &payload);
                self.drain(cx);
            }
            InternalMode::Reorder { source, from, .. } => {
                if let Some(target) = target
                    && let crate::engine::pipeline::DragKind::Reorder { to, .. } = drag.projection.kind
                {
                    cx.dispatch(
                        target,
                        &Event::new("manipulation.reorderable.reorder"),
                        &Payload::none()
                            .thing("item", Some(drag.projection.item))
                            .field("from", number(from as f64))
                            .field("to", number(to as f64))
                            .thing("source", Some(source))
                            .field("payload", drag.payload),
                    );
                    self.drain(cx);
                }
            }
        }
        self.set_drop_target(cx, None);
        cx.out.drag_projection = Some(None);
    }

    pub(super) fn reorder_key(&mut self, cx: &mut Cx<'_, '_>, item: ThingId, input: &KeyInput) -> bool {
        if !input.modifiers.alt || input.modifiers.ctrl || input.modifiers.cmd {
            return false;
        }
        let Some(source) = self.reorder_owner(cx, item) else { return false };
        let members = self.reorder_members(cx, source, None);
        let Some(from) = members.iter().position(|thing| *thing == item) else { return false };
        let rtl = cx.pipeline.entry_of(source).is_some_and(|entry| entry.direction == layout::Direction::Rtl);
        let delta = match input.key.as_str() {
            "ArrowUp" => -1,
            "ArrowDown" => 1,
            "ArrowLeft" => {
                if rtl {
                    1
                } else {
                    -1
                }
            }
            "ArrowRight" => {
                if rtl {
                    -1
                } else {
                    1
                }
            }
            _ => return false,
        };
        let Some(to) = from.checked_add_signed(delta).filter(|to| *to < members.len()) else { return false };
        let payload = cx.leaf(item, leaf!("manipulation.payload"));
        cx.dispatch(
            source,
            &Event::new("manipulation.reorderable.reorder"),
            &Payload::none()
                .thing("item", Some(item))
                .field("from", number(from as f64))
                .field("to", number(to as f64))
                .thing("source", Some(source))
                .field("payload", payload),
        );
        self.drain(cx);
        cx.out.builtins = true;
        cx.out.consumed = true;
        true
    }
}

impl InputState {
    pub(super) fn internal_drag_changed(&mut self, cx: &mut Cx<'_, '_>) -> bool {
        if self.platform_drag_started() {
            return self.internal_drag.as_ref().is_some_and(|d| !cx.tree().can_receive(d.projection.item));
        }
        use crate::engine::pipeline::DragKind;
        let Some(drag) = self.internal_drag.take() else { return false };
        let lost = !cx.tree().can_receive(drag.projection.item)
            || cx.program.mounted(drag.projection.item) == Some(false)
            || drag.selected_text && !self.selected_drag_owner_live(drag.projection.item)
            || matches!(drag.mode, InternalMode::Reorder { .. }) && !self.editable(cx, drag.projection.item);
        let changed = if lost {
            true
        } else if let Some(position) = self.pointer.position() {
            let (target, to) = self.internal_target(cx, &drag, position);
            self.external_drop.target != target
                || match drag.projection.kind {
                    DragKind::Reorder { to: previous, .. } => to.is_some_and(|to| to != previous),
                    DragKind::Payload { visible } | DragKind::Preparation { visible } => {
                        visible
                            != (cx.leaf(drag.projection.item, leaf!("manipulation.draggable.preview"))
                                != sym("hidden"))
                    }
                }
        } else {
            false
        };
        self.internal_drag = Some(drag);
        changed
    }

    pub(super) fn reconcile_internal_drag(&mut self, cx: &mut Cx<'_, '_>) {
        let Some(item) = self.internal_drag.as_ref().map(|drag| drag.projection.item) else { return };
        let lost = !cx.tree().can_receive(item)
            || cx.program.mounted(item) == Some(false)
            || !self.platform_drag_started()
                && self
                    .internal_drag
                    .as_ref()
                    .is_some_and(|drag| drag.selected_text && !self.selected_drag_owner_live(item))
            || self
                .internal_drag
                .as_ref()
                .is_some_and(|drag| matches!(drag.mode, InternalMode::Reorder { .. }))
                && !self.editable(cx, item);
        if lost {
            cx.program.history_input(HistoryInput::PointerCancelAll);
            let mut steps = Vec::new();
            self.pointer.cancel(CancelCause::CaptureLost, &cx.tree(), &mut steps);
            self.run_steps(cx, &mut steps, false);
            self.end_internal_drag(cx, true);
        } else if let Some(position) = self.pointer.position() {
            self.move_internal_drag(cx, position);
        }
    }

    fn drop_text_default(&mut self, cx: &mut Cx<'_, '_>, target: ThingId, position: Point, text: &str) {
        if !self.editable(cx, target)
            || !self.is_text_input(cx, target)
            || !config_of(cx, target).is_some_and(|config| config.editable && !config.readonly)
        {
            return;
        }
        self.set_focus(cx, Some(target), TaskModality::Pointer, false);
        if let Some(point) = cx.tree().to_local(target, position)
            && let Some(outcome) = self.with_layout(cx, target, |model, layout, t| {
                model.pointer_press(point, 1, false, t, &UNICODE, layout)
            })
        {
            self.apply(cx, target, outcome, false);
        }
        self.clipboard_default(cx, ClipboardCommand::Paste, Some(text), target);
    }

    pub(super) fn drag_autoscroll(&mut self, cx: &mut Cx<'_, '_>) -> bool {
        if self.platform_drag_started() {
            return false;
        }
        let position = if self.internal_drag.is_some() || self.window_text_claim().is_some() {
            self.pointer.position().map(|point| self.window_text_drag_position(point))
        } else {
            self.position
        };
        let Some(position) = position else {
            self.autoscroll_at = None;
            return false;
        };
        let roots = [
            self.internal_drag.as_ref().map(|drag| drag.projection.item),
            self.external_drop.target,
            self.window_text_claim(),
        ];
        let density = cx.env.density;
        let speed = |at: f64, start: f64, end: f64| {
            let (direction, distance) = if at < start + AUTOSCROLL_ZONE / density {
                (-1.0, ((at - start) * density).clamp(0.0, AUTOSCROLL_ZONE))
            } else if at > end - AUTOSCROLL_ZONE / density {
                (1.0, ((end - at) * density).clamp(0.0, AUTOSCROLL_ZONE))
            } else {
                (0.0, AUTOSCROLL_ZONE)
            };
            direction * AUTOSCROLL_SPEED * (AUTOSCROLL_ZONE - distance) / AUTOSCROLL_ZONE
        };
        let tree = cx.tree();
        let mut candidate = None;
        for root in roots.into_iter().flatten() {
            for owner in tree.chain(root).skip(1) {
                let Some(mut scroller) = tree.scroller(owner) else { continue };
                if let Some((offset, zoom)) = cx.pipeline.effective_scroll(owner) {
                    scroller.offset = offset;
                    scroller.zoom = zoom;
                }
                let viewport = scroller.viewport;
                let velocity = layout::Point::new(
                    if scroller.axis.horizontal() {
                        speed(f64::from(position.x), viewport.x, viewport.right())
                    } else {
                        0.0
                    },
                    if scroller.axis.vertical() {
                        speed(f64::from(position.y), viewport.y, viewport.bottom())
                    } else {
                        0.0
                    },
                );
                if !scroller.can_move(velocity) {
                    continue;
                }
                let Some(depth) = cx.pipeline.entry_of(owner).map(|entry| entry.depth) else { continue };
                if candidate.as_ref().is_none_or(|(_, _, _, old)| depth > *old) {
                    candidate = Some((owner, scroller, velocity, depth));
                }
            }
        }
        let Some((owner, scroller, velocity, _)) = candidate else {
            self.autoscroll_at = None;
            return false;
        };
        let since = self.autoscroll_at.map_or(0.0, |time| (cx.t - time).max(0.0));
        self.autoscroll_at = Some(cx.t);
        let offset = scroller.scrolled_by(layout::Point::new(velocity.x * since, velocity.y * since));
        if offset != scroller.offset {
            cx.begin(TaskKind::Input { activation: false });
            self.scroll_to(cx, owner, offset, None);
            self.scroll_move = self.internal_drag.is_some() || self.window_text_claim().is_some();
            self.end_task(cx);
        }
        true
    }
}

impl InputState {
    fn external_drop_target(&mut self, cx: &mut Cx<'_, '_>) -> Option<ThingId> {
        let position = self.position?;
        let hit = hit_at(cx.pipeline, position)?;
        let kinds = self.external_drop.kinds;
        let chain: Vec<_> = cx.tree().chain(hit).collect();
        chain.into_iter().find(|thing| self.accepts_drop(cx, *thing, kinds))
    }
    pub(super) fn external_drop_changed(&mut self, cx: &mut Cx<'_, '_>) -> bool {
        self.external_drop.active
            && self.internal_drag.is_none()
            && self.external_drop_target(cx) != self.external_drop.target
    }
    pub(super) fn reconcile_external_drop(&mut self, cx: &mut Cx<'_, '_>) {
        if self.external_drop.active && self.internal_drag.is_none() {
            let target = self.external_drop_target(cx);
            self.set_drop_target(cx, target);
        }
    }
}

impl InputState {
    /// Platform continuation uses the exact effect already captured by the
    /// local ClaimStart owner, not a leaf changed by its start handler.
    pub(super) fn captured_drag_effect(&self) -> Option<desen_frame::DragEffect> {
        match self.internal_drag.as_ref()?.mode {
            InternalMode::Payload { cursor: Cursor::Grabbing } => Some(desen_frame::DragEffect::Move),
            InternalMode::Payload { cursor: Cursor::Copy } => Some(desen_frame::DragEffect::Copy),
            InternalMode::Payload { cursor: Cursor::Alias } => Some(desen_frame::DragEffect::Link),
            _ => None,
        }
    }

    pub(in crate::engine) fn drag_cursor(&self) -> Option<Cursor> {
        if self.platform_drag_started() {
            return None;
        }
        let drag = self.internal_drag.as_ref()?;
        Some(match drag.mode {
            InternalMode::Payload { cursor } => {
                if self.external_drop.target.is_some() || self.position.is_none() {
                    cursor
                } else {
                    Cursor::NotAllowed
                }
            }
            InternalMode::Reorder { .. } => Cursor::Grabbing,
        })
    }
}

#[cfg(test)]
impl InputState {
    pub(super) fn oracle_drag(
        &self,
        thing: &mut impl FnMut(ThingId) -> crate::runtime::OracleValue,
    ) -> crate::runtime::OracleValue {
        use crate::engine::oracle::{point, point64, rect64, tag};
        use crate::runtime::oracle::{boolean, optional, real, record, sequence, text, uint};
        let projection =
            |p: &crate::engine::pipeline::DragProjection,
             thing: &mut dyn FnMut(ThingId) -> crate::runtime::OracleValue| {
                record([
                    ("item", thing(p.item)),
                    (
                        "kind",
                        match p.kind {
                            crate::engine::pipeline::DragKind::Preparation { visible } => {
                                record([("preparation", boolean(visible))])
                            }
                            crate::engine::pipeline::DragKind::Payload { visible } => {
                                record([("payload", boolean(visible))])
                            }
                            crate::engine::pipeline::DragKind::Reorder { source, target, to } => record([
                                ("source", thing(source)),
                                ("target", optional(target, &mut *thing)),
                                ("to", uint(to as u64)),
                            ]),
                        },
                    ),
                    ("matrix", sequence(p.matrix.0.iter().copied().map(real))),
                    ("frame", rect64(p.frame)),
                    ("offset", point64(p.offset)),
                ])
            };
        record([
            (
                "external",
                record([
                    ("target", optional(self.external_drop.target, &mut *thing)),
                    ("files", boolean(self.external_drop.kinds.files)),
                    ("text", boolean(self.external_drop.kinds.text)),
                    ("payload", boolean(self.external_drop.kinds.payload)),
                    ("active", boolean(self.external_drop.active)),
                ]),
            ),
            (
                "press",
                optional(self.pressed_drag.as_ref(), |p| {
                    record([
                        ("source", thing(p.source)),
                        ("pointer", uint(p.pointer)),
                        ("input", uint(p.input)),
                        ("window", uint(p.window)),
                        ("effect", tag(p.effect)),
                        ("selected-text", boolean(p.selected_text)),
                        ("native", optional(p.native.as_ref(), |n| n.oracle_snapshot())),
                        ("preview-visible", boolean(p.preview_visible)),
                    ])
                }),
            ),
            (
                "active",
                optional(self.internal_drag.as_ref(), |d| {
                    record([
                        ("projection", projection(&d.projection, thing)),
                        ("selected-text", boolean(d.selected_text)),
                        (
                            "mode",
                            match &d.mode {
                                InternalMode::Payload { cursor } => record([("cursor", tag(cursor))]),
                                InternalMode::Reorder { source, from, across, group } => record([
                                    ("source", thing(*source)),
                                    ("from", uint(*from as u64)),
                                    ("across", boolean(*across)),
                                    ("group", optional(group.as_deref(), text)),
                                ]),
                            },
                        ),
                        ("press", point(d.press)),
                        ("export", optional(d.export.as_ref(), |n| n.oracle_snapshot())),
                    ])
                }),
            ),
        ])
    }
    pub(super) fn oracle_drag_values(&self) -> Vec<(&'static str, ThingId, &Value)> {
        let mut values = Vec::new();
        if let Some(p) = &self.pressed_drag {
            values.push(("pressed-drag", p.source, &p.payload));
        }
        if let Some(d) = &self.internal_drag {
            values.push(("active-drag", d.projection.item, &d.payload));
        }
        values
    }
}
