//! Retire a revoked native window-selection lease before this engine paints.
use super::*;

impl InputState {
    pub(in crate::engine) fn window_text_lease_lost(&self) -> bool {
        self.window_text.as_ref().is_some_and(|state| !self.window.owns_text_selection(state.selection.lease))
    }

    pub(in crate::engine) fn retire_window_text_before_paint(&mut self, cx: &mut Cx<'_, '_>) -> bool {
        if !self.window_text_lease_lost() {
            return false;
        }
        cx.begin(TaskKind::Layout);
        // The existing lost-owner branch drops local signals/state only. It
        // must not revoke the newer selection in another actual native scope.
        self.catch_up_window_text(cx);
        self.end_task(cx);
        self.follow_ups(cx);
        true
    }
}
