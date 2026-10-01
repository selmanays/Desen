//! Call argument prefixes use the checker's signature solver. This module
//! only turns its next-parameter types into the existing draft holes.

use super::*;

#[derive(Debug, Clone, PartialEq)]
pub enum Callable {
    Function(String),
    Read(Value),
}

impl Callable {
    pub(super) fn value(&self, args: Vec<Value>) -> Value {
        expr(match self {
            Self::Function(function) => Node::Call { function: function.as_str().into(), args },
            Self::Read(target) => Node::Apply { target: target.clone(), args },
        })
    }
}

pub(super) fn parameters(
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    target: &Callable,
    args: &[Value],
) -> crate::check::CallParameters {
    let line = &draft.state.line;
    crate::check::editor_call_parameters(
        types,
        &line.thing.identity(),
        &line.key,
        scope,
        &target.value(args.to_vec()),
    )
}

pub(super) fn argument_hole(parameters: &crate::check::CallParameters, context: &Hole) -> Option<Hole> {
    if parameters.next.is_empty() {
        return None;
    }
    let mut plain = Vec::new();
    let mut functions = Vec::new();
    for parameter in &parameters.next {
        match parameter {
            SigType::Plain(ty) => plain.push(ty.clone()),
            SigType::Lit(name) => plain.push(Type::symbols([name.as_ref()])),
            SigType::Func { param, result, optional } => {
                if !context.constant {
                    functions.push((param.clone(), result.clone()));
                }
                if *optional {
                    plain.push(Type::None);
                }
            }
        }
    }
    if plain.is_empty() && functions.is_empty() {
        return None;
    }
    let (ty, hints) = if plain.contains(&Type::Any) {
        (Type::Any, Vec::new())
    } else {
        match Type::union(plain.clone()) {
            Ok(ty) => (ty, Vec::new()),
            // Overload alternatives are not an authored union. The source
            // forbids multiple members of one kind class, but a signature
            // set can accept those distinct container shapes.
            Err(_) => (Type::Any, plain),
        }
    };
    // These formats supply private input witnesses, never a restriction or
    // an authored value. Keep the surrounding output domain available to
    // nested text calls; the real checker validates every complete result.
    let mut input_formats = parameters.input_formats.clone();
    for format in &context.input_formats {
        if !input_formats.contains(format) {
            input_formats.push(*format);
        }
    }
    let mut result_hints = context.result_hints.clone();
    for hint in &parameters.argument_hints {
        if !result_hints.contains(hint) {
            result_hints.push(hint.clone());
        }
    }
    if context.ty != Type::Any && !result_hints.contains(&context.ty) {
        result_hints.push(context.ty.clone());
    }
    Some(Hole {
        ty,
        functions,
        input_formats,
        result_hints,
        scalar: parameters.next.iter().all(|parameter| matches!(parameter, SigType::Lit(_))),
        whole: false,
        test: false,
        write_rhs: false,
        hints,
        ..context.clone()
    })
}

pub(super) fn lambda_part(
    draft: &ValueDraft,
    context: &Hole,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    indexed: bool,
) -> Option<Part> {
    if context.constant {
        return None;
    }
    let (param, result) = context.functions.first()?;
    let line = &draft.state.line;
    let names = crate::check::editor_lambda_names(types, &line.thing.identity(), &line.key, scope, indexed);
    if names.is_empty() {
        return None;
    }
    let parameters = names
        .into_iter()
        .enumerate()
        .map(|(i, name)| (name, if i == 0 { param.clone() } else { Type::Number }))
        .collect();
    Some(Part::Lambda {
        parameters,
        body: Box::new(Part::Hole(Hole {
            ty: result.clone(),
            write_rhs: false,
            functions: Vec::new(),
            input_formats: Vec::new(),
            ..context.clone()
        })),
    })
}

pub(super) fn result_kind_fits(
    params: &crate::check::CallParameters,
    context: &Hole,
    types: &EditorContext<'_>,
) -> bool {
    // A whole test may consume an optional value as a presence test. Its
    // result kind need not be boolean; the real checker decides that rule.
    if context.ty.is_optional() || context.test {
        return true;
    }
    if let Some(expected) = context.ty.kind_class(types)
        && !params.result_domain.is_empty()
        && !params.result_domain.contains(&expected)
    {
        return false;
    }
    match (params.result_kind, context.ty.kind_class(types)) {
        (Some(result), Some(expected)) => result == expected,
        _ => true,
    }
}

// An optional result can become present after constant evaluation only
// when a real constant call can be built. A required lambda excludes that
// route; a result-type probe cannot create a constant value for it.
pub(super) fn can_fold_result(target: &Callable, params: &crate::check::CallParameters) -> bool {
    matches!(target, Callable::Function(function) if crate::check::constant_call_form(function))
        && params.constant_arguments
        && !params.unfoldable
}

/// Search fixed compatible results before signatures whose result still
/// depends on arguments. This order is private to completion witnesses.
pub(super) fn complete_calls(
    draft: &ValueDraft,
    context: &Hole,
    active: bool,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    seen: &mut Search,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    let fits = |result: &Type, may_fold: bool| {
        assignable(result, &context.ty, types)
            || may_fold && *result != Type::None && assignable(&result.non_optional(), &context.ty, types)
            || context.test && result.is_optional()
    };
    // Function names do not affect this check: its inputs are the fixed
    // surrounding draft, scope and candidate result type. Share the actual
    // checker answer while traversing signatures with the same result.
    let mut checked = Vec::<(Type, bool)>::new();
    let mut fits_context = |result: &Type| {
        if let Some((_, accepted)) = checked.iter().find(|(ty, _)| ty == result) {
            return *accepted;
        }
        let accepted = result_fits(draft, types, scope, result);
        checked.push((result.clone(), accepted));
        accepted
    };
    let mut targets: Vec<_> = crate::schema::functions()
        .filter_map(|entry| {
            let target = Callable::Function(entry.name().to_string());
            let params = parameters(draft, types, scope, &target, &[]);
            if !result_kind_fits(&params, context, types) {
                return None;
            }
            if context.constant && !params.constant_arguments {
                return None;
            }
            let may_fold = can_fold_result(&target, &params);
            if !params.results.iter().any(|result| fits(result, may_fold)) {
                return None;
            }
            let rank = if params.fixed_results.iter().any(|ty| ty != &Type::Any && fits(ty, may_fold)) {
                0
            } else if params.fixed_results.iter().any(|result| fits(result, may_fold)) {
                1
            } else {
                2
            };
            let preferred = if context.result_hints.is_empty()
                || params.fixed_results.iter().any(|result| {
                    result != &Type::Any
                        && context.result_hints.iter().any(|hint| {
                            assignable(result, hint, types)
                                || may_fold
                                    && *result != Type::None
                                    && assignable(&result.non_optional(), hint, types)
                        })
                }) {
                0
            } else if params.results.contains(&Type::Any) {
                1
            } else {
                2
            };
            Some(((preferred, rank, params.extent), target, params.results, may_fold))
        })
        .collect();
    targets.sort_by_key(|(rank, _, _, _)| *rank);
    targets.into_iter().any(|(_, target, results, may_fold)| {
        if active
            && !results.iter().any(|result| {
                fits_context(result)
                    || may_fold && *result != Type::None && fits_context(&result.non_optional())
            })
        {
            return false;
        }
        complete_call(draft, &target, &[], false, context, active, types, scope, seen, accept)
    })
}

// Future literal parts can still normalize a text, negation or mixed length
// into a constant. Keep those prefixes undecided; other fixed forms use the
// existing constant grammar. This probe supplies no result-type proxy.
pub(super) fn may_complete_as_constant(value: &Value) -> bool {
    fn pending_normalization(value: &Value) -> bool {
        if let Some(node) = value.as_node() {
            if matches!(
                node,
                Node::Text { .. }
                    | Node::Unary { operator: crate::syntax::node::UnaryOp::Minus, .. }
                    | Node::Binary {
                        operator: crate::syntax::node::BinaryOp::Add | crate::syntax::node::BinaryOp::Sub,
                        ..
                    }
            ) && crate::syntax::normal::has_hole(value)
            {
                return true;
            }
            let mut pending = false;
            crate::syntax::normal::for_each_child(node, &mut |child| pending |= pending_normalization(child));
            return pending;
        }
        match value {
            Value::List(items) => items.iter().any(pending_normalization),
            Value::Record(items) => items.iter().any(|(_, item)| pending_normalization(item)),
            _ => false,
        }
    }
    let normalized = crate::syntax::normal::normalize_value(value);
    crate::check::potential_constant_form(&normalized, &[]) || pending_normalization(&normalized)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn complete_call(
    draft: &ValueDraft,
    target: &Callable,
    arguments: &[Part],
    closed: bool,
    context: &Hole,
    active: bool,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    seen: &mut Search,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    if !result_kind_fits(&parameters(draft, types, scope, target, &[]), context, types) {
        return false;
    }
    if context.constant {
        let Callable::Function(function) = target else { return false };
        if !crate::check::constant_call_form(function)
            || !parameters(draft, types, scope, target, &[]).constant_arguments
        {
            return false;
        }
    }
    let result_parameters = parameters(draft, types, scope, target, &[]);
    let declared_fits = result_parameters
        .results
        .iter()
        .any(|result| assignable(result, &context.ty, types) || context.test && result.is_optional());
    if (context.constant || !declared_fits)
        && !may_complete_as_constant(&target.value(arguments.iter().map(Part::value).collect()))
    {
        return false;
    }
    let may_fold = !result_parameters.unfoldable;
    let may_present = can_fold_result(target, &result_parameters);
    let text_domain = context.constant.then_some(result_parameters.text_domain).flatten();
    let target_result_fits = |result: &Type| {
        result_fits_with_fold(draft, types, scope, result, |value| value, may_fold, text_domain)
    };
    if active
        && context.constant
        && !may_fold
        && !parameters(draft, types, scope, target, &[]).results.iter().any(|result| {
            target_result_fits(result)
                || may_present && *result != Type::None && target_result_fits(&result.non_optional())
        })
    {
        return false;
    }
    let active_result = active;
    if active_result {
        let params = parameters(draft, types, scope, target, &[]);
        if params.results.contains(&Type::Any) && params.result_kind == Some(crate::types::KindClass::Object)
        {
            let line = &draft.state.line;
            if !crate::check::editor_object_result_fits(
                types,
                &line.thing.identity(),
                &line.key,
                scope,
                |value| {
                    let mut root = draft.state.root.clone();
                    if let Some(active) = root.active_mut() {
                        *active = Part::Value(value);
                    }
                    root.value()
                },
            ) {
                return false;
            }
        }
        if !params.results.iter().any(|result| {
            target_result_fits(result)
                || may_present && *result != Type::None && target_result_fits(&result.non_optional())
        }) {
            return false;
        }
    }
    let origin = Part::Call {
        target: target.clone(),
        arguments: arguments.to_vec(),
        closed,
        context: context.clone(),
    };
    let witness = if active {
        draft.state.root.active().map(|part| witness_part(draft, part, origin.clone()))
    } else {
        None
    };
    let draft = witness.as_ref().unwrap_or(draft);
    fn prefix(
        draft: &ValueDraft,
        origin: &Part,
        args: &[Value],
        remaining: &[Part],
        types: &EditorContext<'_>,
        scope: &EditorScope,
    ) -> ValueDraft {
        let mut call = origin.clone();
        let Part::Call { target, arguments, .. } = &mut call else { return draft.clone() };
        *arguments = args.iter().cloned().map(Part::Value).chain(remaining.iter().cloned()).collect();
        let required = parameters(draft, types, scope, target, args).required.unwrap_or(0);
        arguments.resize_with(arguments.len().max(required), || Part::Value(hole()));
        witness_part(draft, origin, call)
    }
    #[allow(clippy::too_many_arguments)]
    fn walk(
        draft: &ValueDraft,
        origin: &Part,
        target: &Callable,
        remaining: &[Part],
        closed: bool,
        context: &Hole,
        active_result: bool,
        types: &EditorContext<'_>,
        scope: &EditorScope,
        seen: &mut Search,
        args: &mut Vec<Value>,
        accept: &mut dyn FnMut(Value) -> bool,
    ) -> bool {
        let witness = prefix(draft, origin, args, remaining, types, scope);
        if !crate::syntax::printer::text_prefix_can_complete(&witness.state.root.value()) {
            return false;
        }
        if let Some((first, rest)) = remaining.split_first() {
            // A completed prefix already supplies constructible values. Reuse
            // them as private witnesses when the next blank argument accepts
            // their actual expression; this never writes a draft step.
            if let Part::Hole(hole) = first {
                for value in args.clone() {
                    if !expression_valid(draft, types, &value, hole, scope) {
                        continue;
                    }
                    args.push(value);
                    let accepted = walk(
                        draft,
                        origin,
                        target,
                        rest,
                        closed,
                        context,
                        active_result,
                        types,
                        scope,
                        seen,
                        args,
                        accept,
                    );
                    args.pop();
                    if accepted {
                        return true;
                    }
                }
            }
            let mut inner_seen = seen.clone();
            let witness = prefix(draft, origin, args, remaining, types, scope);
            return completions(&witness, first, types, scope, &mut inner_seen, &mut |value| {
                args.push(value);
                let accepted = walk(
                    draft,
                    origin,
                    target,
                    rest,
                    closed,
                    context,
                    active_result,
                    types,
                    scope,
                    seen,
                    args,
                    accept,
                );
                args.pop();
                accepted
            });
        }
        let params = parameters(draft, types, scope, target, args);
        let may_present = can_fold_result(target, &params);
        if active_result {
            // Argument witnessing can move the active hole inside the call.
            // Its result belongs at the whole call's original position.
            let result_draft = witness_part(draft, origin, Part::Hole(context.clone()));
            let fits = |result: &Type| {
                result_fits_with_fold(
                    &result_draft,
                    types,
                    scope,
                    result,
                    |value| value,
                    !params.unfoldable,
                    context.constant.then_some(params.text_domain).flatten(),
                )
            };
            if !params.results.iter().any(|result| {
                fits(result) || may_present && *result != Type::None && fits(&result.non_optional())
            }) {
                return false;
            }
        }
        if !params.results.iter().any(|result| {
            assignable(result, &context.ty, types)
                || may_present
                    && *result != Type::None
                    && assignable(&result.non_optional(), &context.ty, types)
                || context.test && result.is_optional()
        }) {
            return false;
        }
        let value = target.value(args.clone());
        if params.finish && expression_valid(draft, types, &value, context, scope) && accept(value) {
            return true;
        }
        // The signature gives a finite witnessing extent. Variadic arity
        // permits finish after the declared minimum; user-added tail
        // arguments remain in `remaining` and are checked independently.
        if closed || args.len() >= params.extent {
            return false;
        }
        let Some(hole) = argument_hole(&params, context) else {
            return false;
        };
        for value in args.clone() {
            if !expression_valid(draft, types, &value, &hole, scope) {
                continue;
            }
            args.push(value);
            let accepted = walk(
                draft,
                origin,
                target,
                &[],
                false,
                context,
                active_result,
                types,
                scope,
                seen,
                args,
                accept,
            );
            args.pop();
            if accepted {
                return true;
            }
        }
        let mut inner_seen = seen.clone();
        let part = Part::Hole(hole);
        let witness = prefix(draft, origin, args, std::slice::from_ref(&part), types, scope);
        completions(&witness, &part, types, scope, &mut inner_seen, &mut |value| {
            args.push(value);
            let accepted = walk(
                draft,
                origin,
                target,
                &[],
                false,
                context,
                active_result,
                types,
                scope,
                seen,
                args,
                accept,
            );
            args.pop();
            accepted
        })
    }
    walk(
        draft,
        &origin,
        target,
        arguments,
        closed,
        context,
        active_result,
        types,
        scope,
        seen,
        &mut Vec::new(),
        accept,
    )
}

pub(super) fn result_fits(
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    result: &Type,
) -> bool {
    result_fits_with(draft, types, scope, result, |value| value)
}

pub(super) fn result_fits_with(
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    result: &Type,
    wrap: impl Fn(Value) -> Value,
) -> bool {
    result_fits_with_fold(draft, types, scope, result, wrap, true, None)
}

pub(super) fn result_fits_with_fold(
    draft: &ValueDraft,
    types: &EditorContext<'_>,
    scope: &EditorScope,
    result: &Type,
    wrap: impl Fn(Value) -> Value,
    may_fold: bool,
    text_domain: Option<crate::value::TextDomain>,
) -> bool {
    let line = &draft.state.line;
    // Each authored form keeps its own expected type. Probe those contexts
    // as well as the whole property, whose open branches can still be `any`.
    fn ancestors(part: &mut Part, active: &Part, out: &mut Vec<(Part, Hole)>) -> bool {
        if part == active {
            return true;
        }
        if part.active() != Some(active) {
            return false;
        }
        if let Part::Unary { context, .. }
        | Part::Binary { context, .. }
        | Part::ReadReceiver { context, .. } = part
        {
            let context = context.clone();
            out.push((part.clone(), context));
        }
        part.any_child_mut(&mut |child| ancestors(child, active, out))
    }
    let mut local = Vec::new();
    if let Some(active) = draft.state.root.active() {
        ancestors(&mut draft.state.root.clone(), active, &mut local);
    }
    let mut has_receiver = false;
    for (part, expected) in local {
        let outside = witness_part(draft, &part, Part::Hole(expected.clone()));
        let scope = active_scope(&outside.state.root, &outside);
        if let Part::ReadReceiver { receiver, .. } = &part {
            if !prefixes::parts(receiver, types).into_iter().any(|mut receiver| {
                crate::check::editor_receiver_result_has_members(
                    types,
                    &line.thing.identity(),
                    &line.key,
                    &scope,
                    result,
                    (&expected.ty, expected.test, expected.lvalue),
                    |value| {
                        if let Some(active) = receiver.active_mut() {
                            *active = Part::Value(wrap(value));
                        }
                        receiver.value()
                    },
                )
            }) {
                return false;
            }
            has_receiver = true;
            continue;
        }
        if !prefixes::parts(&part, types).into_iter().any(|mut part| {
            crate::check::editor_expression_result_fits(
                types,
                &line.thing.identity(),
                &line.key,
                &scope,
                result,
                (&expected.ty, expected.test),
                may_fold,
                text_domain,
                |value| {
                    if let Some(active) = part.active_mut() {
                        *active = Part::Value(wrap(value));
                    }
                    part.value()
                },
            )
        }) {
            return false;
        }
    }
    // A receiver's future member path is absent from root.value(). The
    // local probe above can reject its type; whole-value acceptance still
    // checks every actual completion with that member path in place.
    if has_receiver {
        return true;
    }
    prefixes::parts(&draft.state.root, types).into_iter().any(|mut root| {
        let build = |value| {
            if let Some(active) = root.active_mut() {
                *active = Part::Value(wrap(value));
            }
            match &root {
                Part::Repeat(repeat) => repeat.checking_value(),
                Part::Key(key) => key.expression(),
                _ => root.value(),
            }
        };
        if may_fold && text_domain.is_none() {
            crate::check::editor_result_fits(types, &line.thing.identity(), &line.key, scope, result, build)
        } else {
            crate::check::editor_result_fits_with_fold(
                types,
                &line.thing.identity(),
                &line.key,
                scope,
                result,
                may_fold,
                text_domain,
                build,
            )
        }
    })
}
