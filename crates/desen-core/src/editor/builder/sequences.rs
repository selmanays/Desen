//! Indexed reads and interpolated text retain their actual expression AST.

use super::*;

pub(super) fn index_context(
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    target: &Value,
    context: &Hole,
    scope: &EditorScope,
) -> Option<Hole> {
    let line = &draft.state.line;
    let (operand, _) =
        crate::check::editor_index_types(types, &line.thing.identity(), &line.key, scope, target)?;
    Some(Hole { ty: operand, test: false, whole: false, lvalue: false, hints: Vec::new(), ..context.clone() })
}

// Preserve continuations that can still widen a parent's result. The text
// result itself is fixed, but a later generic argument or list item is not.
