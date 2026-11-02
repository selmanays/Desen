//! Touch endpoints and native menus share TX13's actual position owner.
use super::*;

#[derive(Clone, Copy)]
pub(super) struct HandleDrag {
    pointer: u64,
    pub(super) anchor: Position,
    pub(super) offset: Point,
}

impl InputState {
    pub(in crate::engine::input) fn window_text_long_press(
        &mut self,
        cx: &mut Cx<'_, '_>,
        target: ThingId,
        at: Point,
    ) -> bool {
        if candidate(cx, target).is_none() {
            return false;
        }
        self.begin_window_text(cx, target, 2, false, Some(at), TaskModality::Touch)
    }

    pub(in crate::engine::input) fn window_text_touch_tap(
        &mut self,
        cx: &mut Cx<'_, '_>,
        target: ThingId,
        at: Point,
        modifiers: Modifiers,
    ) -> bool {
        if self.window_text_selected_at(cx, target, at).is_none() {
            self.clear_window_text(cx, true);
            return false;
        }
        if let Some(mut state) = self.window_text.take() {
            for (thing, range) in state.selection.set_touch(true) {
                show_range(cx, thing, range);
            }
            self.window_text = Some(state);
        }
        cx.out.builtins = true;
        cx.out.consumed = true;
        self.queue.push_back(Next::Context {
            position: at,
            button: PointerButton::Primary,
            pointer_type: PointerType::Touch,
            modifiers,
            kind: EditMenuKind::Callout,
            origin: Some(target),
        });
        true
    }

    pub(in crate::engine::input) fn window_text_handle_owner(&self, thing: ThingId) -> bool {
        self.window_text.as_ref().is_some_and(|state| {
            self.window.owns_text_selection(state.selection.lease)
                && state.selection.touch
                && state.selection.range(thing).is_some_and(|range| range.handles.iter().any(|shown| *shown))
        })
    }

    pub(in crate::engine::input) fn window_text_handle_press(
        &mut self,
        handle: crate::engine::text_handles::HandleHit,
        input: &PointerInput,
    ) -> bool {
        if input.kind != PointerPhase::Down
            || input.pointer_type != PointerType::Touch
            || !self.window_text_handle_owner(handle.thing)
        {
            return false;
        }
        let Some(state) = self.window_text.as_mut() else { return false };
        let Some((start, end)) = state.selection.ends() else { return false };
        if (if handle.end { end.thing } else { start.thing }) != handle.thing {
            return false;
        }
        // Orient the same position owner toward the endpoint held now. Its
        // unordered range is unchanged; a miss projects to that moving thing.
        state.selection.anchor = if handle.end { start } else { end };
        state.selection.focus = if handle.end { end } else { start };
        state.handle = Some(HandleDrag {
            pointer: input.pointer,
            anchor: state.selection.anchor,
            offset: Point {
                x: input.position.x - handle.caret.x as f32,
                y: input.position.y - handle.caret.y as f32,
            },
        });
        state.drag_unit = None;
        true
    }

    pub(in crate::engine::input) fn release_window_text_handle(&mut self) {
        if let Some(state) = self.window_text.as_mut() {
            state.handle = None;
        }
    }

    pub(in crate::engine::input) fn window_text_drag_position(&self, at: Point) -> Point {
        self.window_text
            .as_ref()
            .and_then(|state| state.handle)
            .filter(|handle| self.pointer.sequence_pointer() == Some(handle.pointer))
            .map_or(at, |handle| Point { x: at.x - handle.offset.x, y: at.y - handle.offset.y })
    }

    /// The menu token observes the real shared window generation even if no
    /// range existed when the menu opened. No sentinel focus or selection id.
    pub(in crate::engine::input) fn window_text_menu_owner(&self, menu: &ShownMenu) -> bool {
        menu.window_selection && menu.selection_lease == Some(self.window.text_selection_revision())
    }

    pub(in crate::engine::input) fn window_text_menu_holds(
        &self,
        cx: &mut Cx<'_, '_>,
        menu: &ShownMenu,
    ) -> bool {
        self.window_text_menu_owner(menu)
            && endpoint_live(cx, menu.target)
            && cx.tree().can_receive(menu.target)
    }

    pub(in crate::engine::input) fn window_text_edit_menu(
        &mut self,
        cx: &mut Cx<'_, '_>,
        target: ThingId,
        position: Point,
        kind: EditMenuKind,
    ) -> bool {
        let Some(target) = candidate(cx, target) else { return false };
        let Some(anchor) = cx.tree().bounds_of(target) else { return false };
        let mut commands = Vec::new();
        if self.window_text_source(target) {
            commands.push(EditCommand::Copy);
        }
        commands.push(EditCommand::SelectAll);
        self.menu_token += 1;
        let token = self.menu_token;
        cx.out.requests.push(Request::EditMenu { kind, position, anchor, commands, token });
        self.menu = Some(ShownMenu {
            target,
            token,
            kind,
            position,
            focus_revision: self.focus_revision,
            window_selection: true,
            selection_lease: Some(self.window.text_selection_revision()),
        });
        true
    }

    pub(in crate::engine::input) fn window_text_select_all_input(
        &mut self,
        cx: &mut Cx<'_, '_>,
        token: Option<u64>,
    ) -> bool {
        let Some(token) = token else {
            return self
                .window_text
                .as_ref()
                .is_some_and(|state| self.window.owns_text_selection(state.selection.lease))
                && self.expand_window_text(cx);
        };
        if !self.menu.is_some_and(|menu| menu.window_selection && menu.token == token) {
            return false;
        }
        let Some(menu) = self.menu.take() else { return true };
        if !self.window_text_menu_holds(cx, &menu) {
            return true;
        }
        let Some(target) = candidate(cx, menu.target) else { return true };
        let wanted_scope = scope(cx, target);
        let retained = self.window_text.as_ref().is_some_and(|state| {
            state.selection.scope == wanted_scope && self.window.owns_text_selection(state.selection.lease)
        });
        if !retained {
            self.clear_window_text(cx, true);
            let lease = self.window.claim_text_selection();
            let anchor = Position { thing: target, grapheme: 0 };
            let Some(mut state) = build(cx, wanted_scope, lease, anchor) else {
                self.window.clear_text_selection();
                return true;
            };
            state.selection.touch = menu.kind == EditMenuKind::Callout;
            self.window_text = Some(Box::new(state));
        }
        if self.expand_window_text(cx) && menu.kind == EditMenuKind::Callout {
            self.window_text_edit_menu(cx, target, menu.position, menu.kind);
        }
        true
    }
}

#[cfg(test)]
impl HandleDrag {
    pub(super) fn oracle_snapshot(
        &self,
        thing: &mut impl FnMut(ThingId) -> crate::runtime::OracleValue,
    ) -> crate::runtime::OracleValue {
        use crate::runtime::oracle::{record, uint};
        record([
            ("pointer", uint(self.pointer)),
            ("anchor", owner::oracle_position(self.anchor, thing)),
            ("offset", crate::engine::oracle::point(self.offset)),
        ])
    }
}
