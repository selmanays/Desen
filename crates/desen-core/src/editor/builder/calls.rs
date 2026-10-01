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
    // These formats supply private input samples, never a restriction or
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
// route.
pub(super) fn can_fold_result(target: &Callable, params: &crate::check::CallParameters) -> bool {
    matches!(target, Callable::Function(function) if crate::check::constant_call_form(function))
        && params.constant_arguments
        && !params.unfoldable
}

// Future literal parts can still normalize a text, negation or mixed length
// into a constant. Keep those prefixes undecided; other fixed forms use the
// existing constant grammar.
