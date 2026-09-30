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
                functions.push((param.clone(), result.clone()));
                if *optional {
                    plain.push(Type::None);
                }
            }
        }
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
    Some(Hole {
        ty,
        functions,
        input_formats: parameters.input_formats.clone(),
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
    let fits = |result: &Type| {
        assignable(result, &context.ty, types)
            || assignable(&result.non_optional(), &context.ty, types)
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
            if !params.results.iter().any(fits) {
                return None;
            }
            let rank = if params.fixed_results.iter().any(|ty| ty != &Type::Any && fits(ty)) {
                0
            } else if params.fixed_results.iter().any(fits) {
                1
            } else {
                2
            };
            Some(((rank, params.extent), target, params.results))
        })
        .collect();
    targets.sort_by_key(|(rank, _, _)| *rank);
    targets.into_iter().any(|(_, target, results)| {
        if active
            && !context.constant
            && !results.iter().any(|result| fits_context(result) || fits_context(&result.non_optional()))
        {
            return false;
        }
        complete_call(draft, &target, &[], false, context, active, types, scope, seen, accept)
    })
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
    let active_result = active && !context.constant;
    if active_result {
        let params = parameters(draft, types, scope, target, &[]);
        if !params.results.iter().any(|result| {
            result_fits(draft, types, scope, result)
                || result_fits(draft, types, scope, &result.non_optional())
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
        if let Some((first, rest)) = remaining.split_first() {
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
        if active_result
            && !params.results.iter().any(|result| {
                result_fits(draft, types, scope, result)
                    || result_fits(draft, types, scope, &result.non_optional())
            })
        {
            return false;
        }
        if !params.results.iter().any(|result| {
            assignable(result, &context.ty, types)
                || assignable(&result.non_optional(), &context.ty, types)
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
        if let Part::Unary { context, .. } | Part::Binary { context, .. } = part {
            let context = context.clone();
            out.push((part.clone(), context));
        }
        part.any_child_mut(&mut |child| ancestors(child, active, out))
    }
    let mut local = Vec::new();
    if let Some(active) = draft.state.root.active() {
        ancestors(&mut draft.state.root.clone(), active, &mut local);
    }
    for (part, expected) in local {
        let outside = witness_part(draft, &part, Part::Hole(expected.clone()));
        let scope = active_scope(&outside.state.root, &outside);
        if !crate::check::editor_expression_result_fits(
            types,
            &line.thing.identity(),
            &line.key,
            &scope,
            result,
            (&expected.ty, expected.test),
            |value| {
                let mut part = part.clone();
                if let Some(active) = part.active_mut() {
                    *active = Part::Value(wrap(value));
                }
                part.value()
            },
        ) {
            return false;
        }
    }
    crate::check::editor_result_fits(types, &line.thing.identity(), &line.key, scope, result, |value| {
        let mut root = draft.state.root.clone();
        if let Some(active) = root.active_mut() {
            *active = Part::Value(wrap(value));
        }
        match &root {
            Part::Repeat(repeat) => repeat.checking_value(),
            Part::Key(key) => key.expression(),
            _ => root.value(),
        }
    })
}
