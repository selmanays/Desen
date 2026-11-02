//! Approved selected-input initiation shares the ordinary pointer and text owners.
use super::*;

#[derive(Debug, Clone, Copy)]
pub(super) struct SelectedTextPress {
    thing: ThingId,
    pointer: u64,
    position: Point,
}

impl InputState {
    /// Only the single unshifted mouse/pen press inside a real painted range
    /// waits. Touch, multi-click, modifiers, prevent and ordinary caret rules
    /// continue through their existing owners.
    pub(super) fn defer_selected_text_press(
        &mut self,
        cx: &mut Cx<'_, '_>,
        target: ThingId,
        count: u32,
        shift: bool,
        at: Option<Point>,
        modality: TaskModality,
    ) -> bool {
        if modality != TaskModality::Pointer || count != 1 || shift {
            return false;
        }
        let Some(pointer) = self
            .pointer_input
            .as_ref()
            .filter(|pointer| {
                pointer.kind == PointerPhase::Down
                    && pointer.pointer_type != PointerType::Touch
                    && pointer.button == Some(PointerButton::Primary)
                    && self.pointer.sequence_pointer() == Some(pointer.pointer)
            })
            .map(|pointer| pointer.pointer)
        else {
            return false;
        };
        let Some(position) = at else { return false };
        let input = self
            .on_selection(cx, target, position)
            .filter(|thing| self.texts.get(thing).and_then(TextInput::selected_text).is_some());
        let Some(thing) = input.or_else(|| self.window_text_selected_at(cx, target, position)) else {
            return false;
        };
        self.selected_text_press = Some(SelectedTextPress { thing, pointer, position });
        // The same genuine press activates the existing input session, but
        // does not replace its range before its drag/click outcome is known.
        cx.out.builtins = true;
        cx.out.consumed = true;
        if input.is_some() {
            self.touched(cx, thing, TaskModality::Pointer);
        }
        true
    }

    pub(super) fn selected_text_source(&self) -> Option<ThingId> {
        // After the deferred caret lease retires at ClaimStart, the same
        // frozen source still owns the canonical Drag claim. Do not ask its
        // current range for another string or replace the captured payload.
        if let Some(thing) = self.captured_selected_text_source() {
            return Some(thing);
        }
        let press = self.selected_text_press.as_ref()?;
        let input = self.focus.focused_thing() == Some(press.thing)
            && self.texts.get(&press.thing).and_then(TextInput::selected_text).is_some();
        (self.pointer.sequence_pointer() == Some(press.pointer)
            && (input || self.window_text_source(press.thing)))
        .then_some(press.thing)
    }

    /// The common post-press snapshot owner calls this once. No second value
    /// cache, source mutation, provider or File grant is created here.
    pub(super) fn selected_text_payload(
        &mut self,
        cx: &mut Cx<'_, '_>,
        thing: ThingId,
    ) -> Option<(Value, desen_frame::DragEffect)> {
        if self.selected_text_source() != Some(thing)
            || !cx.tree().can_receive(thing)
            || self.drag_offer(cx, thing)
        {
            return None;
        }
        let selected = if self.window_text_source(thing) {
            self.window_text_copy(cx)?
        } else {
            self.texts.get(&thing)?.selected_text()?.to_owned()
        };
        Some((text(&selected), desen_frame::DragEffect::Copy))
    }

    /// The actual unclaimed, unprevented click applies the original caret
    /// placement once. A cancel, claim or changed focus never reaches it.
    pub(super) fn selected_text_click(&mut self, cx: &mut Cx<'_, '_>) {
        let Some(press) = self.selected_text_press.take() else { return };
        if (!self.window_text_source(press.thing) && self.focus.focused_thing() != Some(press.thing))
            || !cx.tree().can_receive(press.thing)
        {
            return;
        }
        self.press_builtins(cx, press.thing, 1, false, Some(press.position), TaskModality::Pointer);
    }
}

#[cfg(test)]
impl SelectedTextPress {
    pub(super) fn oracle_snapshot(
        &self,
        thing: &mut impl FnMut(ThingId) -> crate::runtime::OracleValue,
    ) -> crate::runtime::OracleValue {
        use crate::runtime::oracle::{record, uint};
        record([
            ("thing", thing(self.thing)),
            ("pointer", uint(self.pointer)),
            ("position", crate::engine::oracle::point(self.position)),
        ])
    }
}
