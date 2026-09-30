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

#[allow(clippy::too_many_arguments)]
pub(super) fn complete_index(
    draft: &ValueDraft,
    target: &Part,
    index: &Part,
    context: &Hole,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    seen: &mut Search,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    let origin = Part::Index {
        target: Box::new(target.clone()),
        index: Box::new(index.clone()),
        context: context.clone(),
    };
    let inherited = seen.clone();
    completions(draft, target, types, scope, seen, &mut |target| {
        let Some(index_hole) = index_context(draft, types, &target, context, scope) else { return false };
        let partial = expr(Node::Index { target: target.clone(), index: hole() });
        if !expression_valid(draft, types, &partial, context, scope) {
            return false;
        }
        let index = if matches!(index, Part::Hole(_)) { Part::Hole(index_hole) } else { index.clone() };
        let witness = witness_part(
            draft,
            &origin,
            Part::Index {
                target: Box::new(Part::Value(target.clone())),
                index: Box::new(index.clone()),
                context: context.clone(),
            },
        );
        completions(&witness, &index, types, scope, &mut inherited.clone(), &mut |index| {
            let value = expr(Node::Index { target: target.clone(), index });
            expression_valid(draft, types, &value, context, scope) && accept(value)
        })
    })
}

#[allow(clippy::too_many_arguments)]
pub(super) fn complete_text(
    draft: &ValueDraft,
    item: &Hole,
    items: &[Part],
    closed: bool,
    context: &Hole,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    seen: &mut Search,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    let mut accepts = |values: Vec<Value>| {
        let value = expr(Node::Text { parts: values });
        expression_valid(draft, types, &value, context, scope) && accept(value)
    };
    let sequence = |items| Part::Text { item: item.clone(), items, closed, context: context.clone() };
    let origin = sequence(items.to_vec());
    if sequence_parts(
        draft,
        &origin,
        items,
        false,
        &sequence,
        types,
        scope,
        seen,
        &mut Vec::new(),
        &mut accepts,
    ) {
        return true;
    }
    if !closed {
        let mut next = items.to_vec();
        next.push(Part::Hole(item.clone()));
        return sequence_parts(
            draft,
            &origin,
            &next,
            false,
            &sequence,
            types,
            scope,
            seen,
            &mut Vec::new(),
            &mut accepts,
        );
    }
    false
}
