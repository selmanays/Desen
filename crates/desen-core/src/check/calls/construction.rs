//! Incomplete call arguments share the normal overload matcher and expression
//! checker. Private completion witnesses never bind the UI's free variables.

use super::*;

pub(crate) struct ConstructionArgument {
    pub value: Option<Value>,
    pub answered: bool,
    pub holes: Vec<Vec<usize>>,
    pub seeds: Vec<Value>,
}

pub(crate) struct ConstructionCompletion {
    pub holes: Vec<Vec<(Type, Option<Value>)>>,
}

pub(crate) struct ConstructionPlan {
    pub protected: Vec<bool>,
    pub holes: Vec<Vec<Type>>,
    pub completions: Vec<ConstructionCompletion>,
}

impl Checker<'_> {
    pub(crate) fn construction(
        &mut self,
        forms: &[Overload],
        arguments: &[ConstructionArgument],
        tree: bool,
        witness: Option<&crate::eval::ConstructionWitness>,
        cx: &Cx,
    ) -> Option<ConstructionPlan> {
        let probe = self.probe.take();
        let out = std::mem::take(&mut self.out);
        let unresolved = self.unresolved;
        let result = self.construction_inner(forms, arguments, tree, witness, cx);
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
    ) -> Option<ConstructionPlan> {
        let mut arg_types = Vec::new();
        for arg in arguments {
            arg_types.push(match &arg.value {
                _ if !arg.answered => None,
                None | Some(Value::Symbol(_)) => None,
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
        let mut protected = vec![false; arguments.len()];
        let mut completions = Vec::new();
        for form in forms.iter().filter(|form| form.accepts_count(arguments.len())) {
            if (0..arguments.len())
                .any(|i| !matches!(form.param(i).map(|p| &p.ty), Some(SigType::Plain(_) | SigType::Lit(_))))
            {
                continue;
            }
            let mut known = Vars { map: BTreeMap::new(), tree };
            let mut valid = true;
            for (i, arg) in arguments.iter().enumerate().filter(|(_, arg)| arg.answered) {
                let Some(value) = &arg.value else {
                    valid = false;
                    break;
                };
                let param = form.param(i)?;
                if !self.match_argument(param, value, arg_types[i].as_ref(), &mut known, &mut false, cx) {
                    valid = false;
                    break;
                }
            }
            if !valid || !self.bounds_fit(form, &known) {
                continue;
            }
            // Domains are hypotheses of one signature, shared by every
            // occurrence of its variables, never products of hole seeds.
            for hypothesis in hypotheses(form, &known) {
                let mut checker = self.construction_checker();
                let mut completed = hypothesis.clone();
                let mut holes = vec![Vec::new(); arguments.len()];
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
                    let want = parameter_type(param, &completed);
                    let seeds: Vec<_> = arg
                        .seeds
                        .iter()
                        .map(|seed| {
                            let mut candidates = vec![seed.clone()];
                            if let Some(value) = initial_witness.as_ref().and_then(|tuple| tuple.get(i)) {
                                candidates.push(value.clone());
                            }
                            candidates
                        })
                        .collect();
                    let Some(partial) = checker.partial_argument(value, &want, &arg.holes, &seeds, cx) else {
                        valid = false;
                        break;
                    };
                    if let SigType::Plain(parameter) = &param.ty
                        && !checker.bind(parameter, &partial.ty, &mut completed, 0)
                    {
                        valid = false;
                        break;
                    }
                    holes[i] = partial.holes;
                }
                if !valid || !checker.bounds_fit(form, &completed) {
                    continue;
                }
                for (i, choices) in parameter_types.iter_mut().enumerate() {
                    let param = form.param(i)?;
                    let prototype = match &param.ty {
                        SigType::Plain(ty) => replace_vars(ty, &mut |var| {
                            protected[i] |= !known.map.contains_key(var);
                            hypothesis.map.get(var).cloned().unwrap_or(Type::Any)
                        }),
                        SigType::Lit(name) => Type::symbols([&**name]),
                        _ => return None,
                    };
                    choices.push(prototype);
                    for (j, (ty, _)) in holes[i].iter().enumerate() {
                        hole_types[i][j].push(ty.clone());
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
                argument.into_iter().map(|types| Type::union(unique(types)).unwrap_or(Type::Any)).collect()
            })
            .collect();
        Some(ConstructionPlan { protected, holes, completions })
    }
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
        if let SigType::Plain(ty) = &param.ty {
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
