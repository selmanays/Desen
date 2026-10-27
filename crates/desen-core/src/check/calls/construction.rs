//! Partial call constraints for the constructor. A missing answer is not
//! a language any or a completion witness. The normal matcher remains
//! the only authority for answered values and the final overload.

use super::*;

pub(crate) struct ConstructionArgument {
    pub value: Option<Value>,
    pub answered: bool,
}

pub(crate) struct ConstructionCompletion {
    pub types: Vec<Type>,
    pub witness: Option<Vec<Value>>,
}

pub(crate) struct ConstructionPlan {
    pub parameters: Vec<Type>,
    pub protected: Vec<bool>,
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
                let Some(param) = form.param(i) else {
                    valid = false;
                    break;
                };
                if !self.match_argument(param, value, arg_types[i].as_ref(), &mut known, &mut false, cx) {
                    valid = false;
                    break;
                }
            }
            if !valid {
                continue;
            }
            let mut completed = known.clone();
            for (i, arg) in arguments.iter().enumerate().filter(|(_, arg)| !arg.answered) {
                let Some(value) = &arg.value else { continue };
                let Some(param) = form.param(i) else {
                    valid = false;
                    break;
                };
                if !self.match_argument(param, value, arg_types[i].as_ref(), &mut completed, &mut false, cx) {
                    valid = false;
                    break;
                }
            }
            if !valid {
                continue;
            }
            let mut types = Vec::new();
            for (i, choices) in parameter_types.iter_mut().enumerate() {
                let param = form.param(i)?;
                match &param.ty {
                    SigType::Plain(ty) => {
                        let mut free = false;
                        let prototype = replace_vars(ty, &mut |var| {
                            known.map.get(var).cloned().unwrap_or_else(|| {
                                free = true;
                                variable_domain(var, tree)
                                    .and_then(|types| Type::union(types).ok())
                                    .unwrap_or(Type::Any)
                            })
                        });
                        choices.push(prototype);
                        protected[i] |= free;
                        types.push(replace_vars(ty, &mut |var| {
                            completed.map.get(var).cloned().unwrap_or_else(|| {
                                variable_domain(var, tree)
                                    .and_then(|types| types.first().cloned())
                                    .unwrap_or(Type::Any)
                            })
                        }));
                    }
                    SigType::Lit(name) => {
                        let ty = Type::symbols([&**name]);
                        choices.push(ty.clone());
                        types.push(ty);
                    }
                    _ => return None,
                }
            }
            let completion = witness.and_then(|witness| {
                let bound = super::super::sig::signatures(witness.signature)?;
                bound.contains(form).then(|| (witness.complete)(&types)).flatten()
            });
            completions.push(ConstructionCompletion { types, witness: completion });
        }
        if completions.is_empty() {
            return None;
        }
        let parameters = parameter_types
            .into_iter()
            .enumerate()
            .map(|(i, types)| {
                let mut unique = Vec::new();
                for ty in types {
                    if !unique.contains(&ty) {
                        unique.push(ty);
                    }
                }
                // Different feasible forms are not narrowed by whichever
                // private tuple happened to witness completion first.
                protected[i] |= unique.len() > 1;
                Type::union(unique).unwrap_or(Type::Any)
            })
            .collect();
        Some(ConstructionPlan { parameters, protected, completions })
    }
}

fn variable_domain(var: &str, tree: bool) -> Option<Vec<Type>> {
    let accepts: fn(&Type) -> bool = match (var, tree) {
        ("M", _) => is_modular,
        ("N", false) => is_numeric,
        _ => return None,
    };
    Some([Type::Number, Type::Length, Type::Duration, Type::Angle].into_iter().filter(accepts).collect())
}
