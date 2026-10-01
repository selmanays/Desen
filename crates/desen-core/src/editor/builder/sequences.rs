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
    if !context.constant
        && draft.state.root.active() == Some(&origin)
        && !mutable_parent_result(draft, &draft.state.root, &origin, types)
        && !result_fits_with(draft, types, scope, &Type::Any, |_| {
            let mut parts: Vec<_> = items.iter().map(Part::value).collect();
            if !closed {
                parts.push(hole());
            }
            expr(Node::Text { parts })
        })
    {
        return false;
    }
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

// Preserve continuations that can still widen a parent's result. The text
// result itself is fixed, but a later generic argument or list item is not.
fn mutable_parent_result(draft: &ValueDraft, part: &Part, active: &Part, types: &EditorContext<'_>) -> bool {
    if part == active || part.active() != Some(active) {
        return false;
    }
    match part {
        Part::Call { target, arguments, closed, context } => {
            let args: Vec<_> = arguments.iter().map(Part::value).collect();
            // A literal continuation can normalize the text AST and make
            // an enclosing optional result present through a real fold.
            if let Callable::Function(function) = target
                && crate::check::constant_call_form(function)
                && parameters(draft, types, &EditorScope::default(), target, &[]).constant_arguments
                && may_complete_as_constant(&target.value(args.clone()))
            {
                return true;
            }
            let index = arguments.iter().position(|argument| argument.active() == Some(active));
            if !closed
                || index.is_some_and(|i| arguments[i + 1..].iter().any(|argument| !argument.complete()))
            {
                let outside = witness_part(draft, part, Part::Hole(context.clone()));
                let scope = active_scope(&outside.state.root, &outside);
                if !parameters(draft, types, &scope, target, &args).result_stable {
                    return true;
                }
            }
        }
        Part::List { closed: false, item, .. } if item.ty == Type::Any => return true,
        Part::OpenRecord(_) => return true,
        _ => {}
    }
    let mut mutable = false;
    part.clone().any_child_mut(&mut |child| {
        mutable |= mutable_parent_result(draft, child, active, types);
        false
    });
    mutable
}
