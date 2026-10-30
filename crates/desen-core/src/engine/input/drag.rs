//! External drops use the ordinary input task and the running grant ledger.
use super::*;
use desen_frame::{DropInput, DropPhase};

#[derive(Debug, Clone, Copy, Default)]
pub(super) struct ExternalDrop {
    target: Option<ThingId>,
    kinds: DropKinds,
}

#[derive(Debug, Clone, Copy, Default)]
struct DropKinds {
    files: bool,
    text: bool,
}

impl InputState {
    pub(in crate::engine) fn drop_input(&mut self, cx: &mut Cx<'_, '_>, input: &DropInput) {
        cx.modality(Modality::Pointer);
        cx.begin(TaskKind::Input { activation: input.phase == DropPhase::Drop });
        let kinds = DropKinds { files: !input.files.is_empty(), text: input.text.is_some() };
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
                            .field("modifiers", modifiers_value(self.window.modifiers(), cx.os()));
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
                if (kinds.files && &**kind == "files") || (kinds.text && &**kind == "plain-text"))));
        accepts || kinds.text && config_of(cx, thing).is_some_and(|c| c.editable && !c.readonly)
    }

    fn set_drop_target(&mut self, cx: &mut Cx<'_, '_>, target: Option<ThingId>) {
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

    pub(super) fn reconcile_drop(&mut self, cx: &mut Cx<'_, '_>) {
        let kinds = self.external_drop.kinds;
        if self.external_drop.target.is_some_and(|target| !self.accepts_drop(cx, target, kinds)) {
            self.set_drop_target(cx, None);
        }
    }

    pub(super) fn cancel_drop(&mut self, cx: &mut Cx<'_, '_>) {
        self.set_drop_target(cx, None);
    }
}
