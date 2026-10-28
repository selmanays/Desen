//! Incomplete call arguments share the normal overload matcher and expression
//! checker. Private completion witnesses never bind the UI's free variables.

use super::*;

pub(crate) struct ConstructionArgument {
    pub value: Option<Value>,
    pub answered: bool,
    pub holes: Vec<Vec<usize>>,
    pub seeds: Vec<Value>,
    pub hints: Vec<Option<Type>>,
}

pub(crate) struct ConstructionCompletion {
    pub holes: Vec<Vec<(Type, Option<Value>)>>,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct CallbackPrototype {
    pub params: Vec<Rc<str>>,
    pub result: Option<Type>,
    pub seed: Value,
}

pub(crate) struct ConstructionPlan {
    pub protected: Vec<bool>,
    pub holes: Vec<Vec<Type>>,
    pub completions: Vec<ConstructionCompletion>,
    pub callbacks: Vec<Vec<CallbackPrototype>>,
}

impl Checker<'_> {
    pub(crate) fn construction(
        &mut self,
        forms: &[Overload],
        arguments: &[ConstructionArgument],
        tree: bool,
        witness: Option<&crate::eval::ConstructionWitness>,
        cx: &Cx,
        root_witness: Option<(&super::super::query::Binding, &[super::super::query::Binding])>,
    ) -> Option<ConstructionPlan> {
        let probe = self.probe.take();
        let out = std::mem::take(&mut self.out);
        let unresolved = self.unresolved;
        let result = self.construction_inner(forms, arguments, tree, witness, cx, root_witness);
        self.out = out;
        self.unresolved = unresolved;
        self.probe = probe;
        result
    }

    fn construction_inner(
        &mut self,
        forms: &[Overload],
        arguments: &[ConstructionArgument],
        tree: bool,
        witness: Option<&crate::eval::ConstructionWitness>,
        cx: &Cx,
        root_witness: Option<(&super::super::query::Binding, &[super::super::query::Binding])>,
    ) -> Option<ConstructionPlan> {
        let mut arg_types = Vec::new();
        for arg in arguments {
            arg_types.push(match &arg.value {
                _ if !arg.answered => None,
                None | Some(Value::Symbol(_)) => None,
                Some(value) if is_lambda(value) => None,
                Some(value) => {
                    let before = self.out.len();
                    let ty = self.operand(value, cx).0;
                    if self.out.len() != before {
                        return None;
                    }
                    Some(ty)
                }
            });
        }
        let mut parameter_types: Vec<Vec<Type>> = vec![Vec::new(); arguments.len()];
        let mut hole_types: Vec<Vec<Vec<Type>>> =
            arguments.iter().map(|arg| vec![Vec::new(); arg.holes.len()]).collect();
        let mut callbacks: Vec<Vec<CallbackPrototype>> = vec![Vec::new(); arguments.len()];
        let mut protected = vec![false; arguments.len()];
        let mut completions = Vec::new();
        for form in forms.iter().filter(|form| form.accepts_count(arguments.len())) {
            let mut known = Vars { map: BTreeMap::new(), tree };
            let mut valid = true;
            for (i, arg) in arguments.iter().enumerate().filter(|(_, arg)| arg.answered) {
                let Some(value) = &arg.value else {
                    valid = false;
                    break;
                };
                if is_lambda(value) {
                    continue;
                }
                if !self.match_argument(
                    form.param(i)?,
                    value,
                    arg_types[i].as_ref(),
                    &mut known,
                    &mut false,
                    cx,
                ) {
                    valid = false;
                    break;
                }
            }
            for (i, arg) in arguments.iter().enumerate().filter(|(_, arg)| arg.answered) {
                let Some(value) = &arg.value else { continue };
                if !is_lambda(value) {
                    continue;
                }
                let SigType::Func { param, result, .. } = &form.param(i)?.ty else {
                    valid = false;
                    break;
                };
                let before = self.out.len();
                self.check_callback(value, param, result, &mut known, false, cx);
                if self.out[before..].iter().any(|d| d.is_error()) {
                    valid = false;
                    break;
                }
            }
            if !valid || !self.bounds_fit(form, &known) {
                continue;
            }
            let mut private = known.clone();
            let mut root = None;
            if let Some((binding, bindings)) = root_witness {
                root = arguments.iter().enumerate().find_map(|(i, arg)| {
                    (!arg.answered
                        && arg.value.is_some()
                        && !arg.holes.is_empty()
                        && matches!(form.param(i).map(|param| &param.ty), Some(SigType::Plain(_))))
                    .then_some(i)
                });
                let Some(i) = root else { continue };
                let arg = &arguments[i];
                let value = arg.value.as_ref()?;
                let seeds = arg
                    .seeds
                    .iter()
                    .map(|seed| {
                        let mut out = vec![binding.value.clone()];
                        out.extend(bindings.iter().map(|binding| binding.value.clone()));
                        out.push(seed.clone());
                        out
                    })
                    .collect::<Vec<_>>();
                let mut checker = self.construction_checker();
                let param = form.param(i)?;
                let want = parameter_type(param, &private);
                let Some(partial) =
                    checker.prototype_argument(value, &want, &arg.holes, &seeds, &arg.hints, cx)
                else {
                    continue;
                };
                let SigType::Plain(parameter) = &param.ty else { continue };
                if !checker.bind(parameter, &partial.ty, &mut private, 0)
                    || !checker.bounds_fit(form, &private)
                {
                    continue;
                }
                // Other roots may introduce independent variables. Each is bound
                // from its own native argument prototype, never from the pivot.
            }
            for hypothesis in hypotheses(form, &private) {
                let mut checker = self.construction_checker();
                let mut completed = hypothesis.clone();
                let mut holes = vec![Vec::new(); arguments.len()];
                let mut public_holes = vec![Vec::new(); arguments.len()];
                let mut callback_choices = vec![Vec::new(); arguments.len()];
                let initial_types: Vec<_> = (0..arguments.len())
                    .map(|i| form.param(i).map(|param| parameter_type(param, &hypothesis)))
                    .collect::<Option<_>>()?;
                let initial_witness = signature_witness(form, witness, &initial_types);
                let mut valid = true;
                for (i, arg) in arguments.iter().enumerate().filter(|(_, arg)| !arg.answered) {
                    let Some(value) = &arg.value else {
                        valid = false;
                        break;
                    };
                    let param = form.param(i)?;
                    if let SigType::Func { param, result, optional } = &param.ty {
                        if matches!(value.as_node(), Some(Node::Hole)) && arg.holes == [Vec::<usize>::new()] {
                            let choices =
                                self.callback_prototypes(form, &form.param(i)?.ty, &known, &completed, cx);
                            let seed = if let Some(first) = choices.first() {
                                crate::syntax::node::expr(Node::Lambda {
                                    params: first.params.clone(),
                                    body: first.seed.clone(),
                                })
                            } else if *optional {
                                Value::None
                            } else {
                                valid = false;
                                break;
                            };
                            if is_lambda(&seed) {
                                checker.check_callback(&seed, param, result, &mut completed, false, cx);
                            }
                            holes[i].push((Type::Any, Some(seed)));
                            if *optional {
                                public_holes[i].push(Type::None);
                            }
                            callback_choices[i] = choices;
                        } else if is_lambda(value) {
                            let mut seeds =
                                arg.seeds.iter().map(|seed| vec![seed.clone()]).collect::<Vec<_>>();
                            let Node::Lambda { params, .. } = value.as_node()? else { return None };
                            let candidates =
                                self.callback_body_witnesses(&subst(result, &completed), params, cx);
                            for values in &mut seeds {
                                values.extend(candidates.iter().cloned());
                            }
                            let mut public_checker = self.construction_checker();
                            let mut public_vars = known.clone();
                            let Some(public) =
                                public_checker.partial_walk(value, &arg.holes, &seeds, &arg.hints, |c| {
                                    c.check_callback(value, param, result, &mut public_vars, false, cx)
                                })
                            else {
                                valid = false;
                                break;
                            };
                            let Some(private) =
                                checker.partial_walk(value, &arg.holes, &seeds, &arg.hints, |c| {
                                    c.check_callback(value, param, result, &mut completed, false, cx)
                                })
                            else {
                                valid = false;
                                break;
                            };
                            public_holes[i] = public.holes.into_iter().map(|(ty, _)| ty).collect();
                            holes[i] = private.holes;
                        } else if *optional {
                            let seeds = arg
                                .seeds
                                .iter()
                                .map(|seed| vec![seed.clone(), Value::None])
                                .collect::<Vec<_>>();
                            let Some(partial) = checker.partial_argument(
                                value,
                                &Type::None,
                                &arg.holes,
                                &seeds,
                                &arg.hints,
                                cx,
                            ) else {
                                valid = false;
                                break;
                            };
                            public_holes[i] = partial.holes.iter().map(|(ty, _)| ty.clone()).collect();
                            holes[i] = partial.holes;
                        } else {
                            valid = false;
                            break;
                        }
                    } else {
                        if let SigType::Lit(name) = &param.ty {
                            if !matches!(value.as_node(), Some(Node::Hole))
                                || arg.holes != [Vec::<usize>::new()]
                            {
                                valid = false;
                                break;
                            }
                            let ty = Type::symbols([&**name]);
                            public_holes[i].push(ty.clone());
                            holes[i].push((ty, Some(Value::Symbol(name.clone()))));
                            continue;
                        }
                        let want = parameter_type(param, &completed);
                        if let Some((pivot, bindings)) = root_witness {
                            let candidates =
                                if root == Some(i) { std::slice::from_ref(pivot) } else { bindings };
                            if !matches!(value.as_node(), Some(Node::Hole))
                                || arg.holes != [Vec::<usize>::new()]
                            {
                                let seeds = arg
                                    .seeds
                                    .iter()
                                    .map(|seed| {
                                        let mut out = candidates
                                            .iter()
                                            .map(|binding| binding.value.clone())
                                            .collect::<Vec<_>>();
                                        if root == Some(i) {
                                            out.extend(bindings.iter().map(|binding| binding.value.clone()));
                                        }
                                        out.push(seed.clone());
                                        out
                                    })
                                    .collect::<Vec<_>>();
                                let Some(partial) = checker
                                    .prototype_argument(value, &want, &arg.holes, &seeds, &arg.hints, cx)
                                else {
                                    valid = false;
                                    break;
                                };
                                if let SigType::Plain(parameter) = &param.ty
                                    && !checker.bind(parameter, &partial.ty, &mut completed, 0)
                                {
                                    valid = false;
                                    break;
                                }
                                let final_want = parameter_type(param, &completed);
                                let Some(partial) = checker.partial_argument(
                                    value,
                                    &final_want,
                                    &arg.holes,
                                    &seeds,
                                    &arg.hints,
                                    cx,
                                ) else {
                                    valid = false;
                                    break;
                                };
                                let mut public_checker = self.construction_checker();
                                let public_want = parameter_type(param, &known);
                                let Some(public) = public_checker.partial_argument(
                                    value,
                                    &public_want,
                                    &arg.holes,
                                    &seeds,
                                    &arg.hints,
                                    cx,
                                ) else {
                                    valid = false;
                                    break;
                                };
                                public_holes[i] = public.holes.into_iter().map(|(ty, _)| ty).collect();
                                holes[i] = partial.holes;
                                continue;
                            }
                            let mut selected = None;
                            for binding in candidates {
                                let mut vars = completed.clone();
                                let before = checker.out.len();
                                let fits = checker.assignable(&binding.ty, &want)
                                    && checker.match_argument(
                                        param,
                                        &binding.value,
                                        Some(&binding.ty),
                                        &mut vars,
                                        &mut false,
                                        cx,
                                    )
                                    && checker.bounds_fit(form, &vars);
                                checker.out.truncate(before);
                                if fits {
                                    selected = Some((binding.value.clone(), vars));
                                    break;
                                }
                            }
                            let Some((seed, vars)) = selected else {
                                valid = false;
                                break;
                            };
                            completed = vars;
                            public_holes[i] = vec![parameter_type(param, &known)];
                            holes[i].push((want, Some(seed)));
                            continue;
                        }
                        let seeds: Vec<_> = arg
                            .seeds
                            .iter()
                            .map(|seed| {
                                let mut candidates = Vec::new();
                                candidates.push(seed.clone());
                                if let Some(value) = initial_witness.as_ref().and_then(|tuple| tuple.get(i)) {
                                    candidates.push(value.clone());
                                }
                                candidates
                            })
                            .collect();
                        let Some(partial) =
                            checker.partial_argument(value, &want, &arg.holes, &seeds, &arg.hints, cx)
                        else {
                            valid = false;
                            break;
                        };
                        if let SigType::Plain(parameter) = &param.ty
                            && !checker.bind(parameter, &partial.ty, &mut completed, 0)
                        {
                            valid = false;
                            break;
                        }
                        public_holes[i] = partial.holes.iter().map(|(ty, _)| ty.clone()).collect();
                        holes[i] = partial.holes;
                    }
                }
                if !valid || checker.out.iter().any(|d| d.is_error()) || !checker.bounds_fit(form, &completed)
                {
                    continue;
                }
                for (i, choices) in parameter_types.iter_mut().enumerate() {
                    let prototype = match &form.param(i)?.ty {
                        SigType::Plain(ty) => replace_vars(ty, &mut |var| {
                            protected[i] |= !known.map.contains_key(var);
                            hypothesis.map.get(var).cloned().unwrap_or(Type::Any)
                        }),
                        SigType::Lit(name) => Type::symbols([&**name]),
                        SigType::Func { result, .. } => {
                            let mut variables = Vec::new();
                            collect_vars(result, &mut variables);
                            protected[i] |= variables.iter().any(|var| !known.map.contains_key(*var));
                            Type::Any
                        }
                    };
                    choices.push(prototype);
                    for (j, ty) in public_holes[i].iter().enumerate() {
                        hole_types[i][j].push(ty.clone());
                    }
                    for callback in &callback_choices[i] {
                        if !callbacks[i]
                            .iter()
                            .any(|old| old.params == callback.params && old.result == callback.result)
                        {
                            callbacks[i].push(callback.clone());
                        }
                    }
                }
                completions.push(ConstructionCompletion { holes });
            }
        }
        if completions.is_empty() {
            return None;
        }
        for (i, types) in parameter_types.into_iter().enumerate() {
            protected[i] |= unique(types).len() > 1;
        }
        let holes = hole_types
            .into_iter()
            .map(|argument| {
                argument
                    .into_iter()
                    .map(|types| {
                        let types = unique(types);
                        if types.is_empty() { Type::Any } else { Type::union(types).unwrap_or(Type::Any) }
                    })
                    .collect()
            })
            .collect();
        Some(ConstructionPlan { protected, holes, callbacks, completions })
    }

    fn callback_body_witnesses(&mut self, result: &Type, params: &[Rc<str>], cx: &Cx) -> Vec<Value> {
        let mut out = callback_body_candidates(result, params);
        if let Some(zero) =
            crate::types::zero_value(result, self.types).and_then(|zero| crate::syntax::document_zero(&zero))
            && !out.contains(&zero)
        {
            out.push(zero);
        }
        for binding in super::super::query::visible_bindings(self, cx) {
            if !out.contains(&binding.value) {
                out.push(binding.value);
            }
        }
        out
    }

    fn callback_prototypes(
        &mut self,
        form: &Overload,
        signature: &SigType,
        known: &Vars,
        private: &Vars,
        cx: &Cx,
    ) -> Vec<CallbackPrototype> {
        let SigType::Func { param: parameter, result, .. } = signature else { return Vec::new() };
        let mut variables = Vec::new();
        collect_vars(result, &mut variables);
        let public_result =
            variables.iter().all(|var| known.map.contains_key(*var)).then(|| subst(result, known));
        let mut out = Vec::new();
        for arity in [1, 2] {
            let mut n = 1;
            while self.visible(&format!("x{n}"), cx) || (arity == 2 && self.visible(&format!("i{n}"), cx)) {
                n += 1;
            }
            let mut params = vec![Rc::from(format!("x{n}"))];
            if arity == 2 {
                params.push(Rc::from(format!("i{n}")));
            }
            for body in self.callback_body_witnesses(&subst(result, private), &params, cx) {
                let mut checker = self.construction_checker();
                let mut vars = private.clone();
                let lambda =
                    crate::syntax::node::expr(Node::Lambda { params: params.clone(), body: body.clone() });
                checker.check_callback(&lambda, parameter, result, &mut vars, false, cx);
                if checker.out.iter().any(|d| d.is_error()) || !checker.bounds_fit(form, &vars) {
                    continue;
                }
                out.push(CallbackPrototype {
                    params: params.clone(),
                    result: public_result.clone(),
                    seed: body,
                });
                break;
            }
        }
        out
    }
}

fn callback_body_candidates(result: &Type, params: &[Rc<str>]) -> Vec<Value> {
    let mut out = params
        .first()
        .map(|name| vec![crate::syntax::node::expr(Node::Var { name: name.clone() })])
        .unwrap_or_default();
    let seed = match result {
        Type::Boolean => Value::Boolean(false),
        Type::Number => Value::Number(0.0),
        Type::Length => Value::Length { px: 0.0, pct: 0.0 },
        Type::Duration => Value::Duration(0.0),
        Type::Angle => Value::Angle(0.0),
        Type::Text => Value::text(""),
        Type::Symbols(names) => names.first().cloned().map(Value::Symbol).unwrap_or(Value::None),
        Type::List(_) => Value::list(Vec::new()),
        Type::Map(_) => Value::record(crate::value::Record::new()),
        _ => Value::None,
    };
    out.push(seed);
    out
}

fn unique(types: Vec<Type>) -> Vec<Type> {
    let mut unique = Vec::new();
    for ty in types {
        if !unique.contains(&ty) {
            unique.push(ty);
        }
    }
    unique
}

fn parameter_type(param: &SigParam, vars: &Vars) -> Type {
    match &param.ty {
        SigType::Plain(ty) => replace_vars(ty, &mut |var| vars.map.get(var).cloned().unwrap_or(Type::Any)),
        SigType::Lit(name) => Type::symbols([&**name]),
        _ => Type::Any,
    }
}

fn signature_witness(
    form: &Overload,
    witness: Option<&crate::eval::ConstructionWitness>,
    types: &[Type],
) -> Option<Vec<Value>> {
    let witness = witness?;
    super::super::sig::signatures(witness.signature)?
        .contains(form)
        .then(|| (witness.complete)(types))
        .flatten()
}

fn hypotheses(form: &Overload, known: &Vars) -> Vec<Vars> {
    let mut domains = BTreeMap::new();
    for param in &form.params {
        let types: Vec<&Type> = match &param.ty {
            SigType::Plain(ty) => vec![ty],
            SigType::Func { param, result, .. } => vec![param, result],
            SigType::Lit(_) => Vec::new(),
        };
        for ty in types {
            replace_vars(ty, &mut |var| {
                if !known.map.contains_key(var)
                    && let Some(domain) = variable_domain(var, known.tree)
                {
                    domains.insert(var.to_string(), domain);
                }
                Type::Any
            });
        }
    }
    let mut out = vec![known.clone()];
    for (name, types) in domains {
        out = out
            .into_iter()
            .flat_map(|vars| {
                types
                    .iter()
                    .map(|ty| {
                        let mut next = vars.clone();
                        next.map.insert(name.clone(), ty.clone());
                        next
                    })
                    .collect::<Vec<_>>()
            })
            .collect();
    }
    out
}

fn variable_domain(var: &str, tree: bool) -> Option<Vec<Type>> {
    let accepts: fn(&Type) -> bool = match (var, tree) {
        ("M", _) => is_modular,
        ("N", false) => is_numeric,
        _ => return None,
    };
    Some([Type::Number, Type::Length, Type::Duration, Type::Angle].into_iter().filter(accepts).collect())
}
