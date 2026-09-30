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

pub(super) fn argument_hole(parameters: &[SigType], context: &Hole) -> Option<Hole> {
    if parameters.is_empty() {
        return None;
    }
    let mut plain = Vec::new();
    let mut functions = Vec::new();
    for parameter in parameters {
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
    let ty = if plain.contains(&Type::Any) { Type::Any } else { Type::union(plain).unwrap_or(Type::Never) };
    Some(Hole {
        ty,
        functions,
        whole: false,
        test: false,
        write_rhs: false,
        hints: Vec::new(),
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
            ..context.clone()
        })),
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
    seen: &mut Vec<Type>,
    accept: &mut dyn FnMut(Value) -> bool,
) -> bool {
    let active_result = active && !context.constant && draft.state.line.key.contains('.');
    if active_result {
        let params = parameters(draft, types, scope, target, &[]);
        if !params.results.iter().any(|result| {
            result_fits(draft, types, scope, result)
                || result_fits(draft, types, scope, &result.non_optional())
        }) {
            return false;
        }
    }
    #[allow(clippy::too_many_arguments)]
    fn walk(
        draft: &ValueDraft,
        target: &Callable,
        remaining: &[Part],
        closed: bool,
        context: &Hole,
        active_result: bool,
        types: &EditorContext<'_>,
        scope: &EditorScope,
        seen: &mut Vec<Type>,
        args: &mut Vec<Value>,
        accept: &mut dyn FnMut(Value) -> bool,
    ) -> bool {
        if let Some((first, rest)) = remaining.split_first() {
            let mut inner_seen = seen.clone();
            return completions(draft, first, types, scope, &mut inner_seen, &mut |value| {
                args.push(value);
                let accepted = walk(
                    draft,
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
        let Some(hole) = argument_hole(&params.next, context) else {
            return false;
        };
        let mut inner_seen = seen.clone();
        completions(draft, &Part::Hole(hole), types, scope, &mut inner_seen, &mut |value| {
            args.push(value);
            let accepted =
                walk(draft, target, &[], false, context, active_result, types, scope, seen, args, accept);
            args.pop();
            accepted
        })
    }
    walk(
        draft,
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
    wrap: impl FnOnce(Value) -> Value,
) -> bool {
    let line = &draft.state.line;
    if line.is_argument() {
        return true;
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
