//! Calls (spec 05 §14): overload selection, type variables, lambdas and
//! the calls whose constant arguments fail at every run (D2605). The
//! choice of an overload is static: the form a call takes and its result
//! type are recorded for the evaluator (`eval::statics`).

use std::collections::BTreeMap;
use std::rc::Rc;

use super::expr::{list_items, record_entries};
use super::sig::{Overload, SigType, type_var};
use super::{At, Checker, Cx, LocalKind};
use crate::eval::CallStatics;
use crate::schema;
use crate::syntax::node::Node;
use crate::types::{Field, Type};
use crate::value::Value;

#[derive(Debug, Default)]
pub(crate) struct CallParameters {
    pub next: Vec<SigType>,
    /// Prefix-bound argument shapes are suggestions for the next argument;
    /// they do not restrict generic variables that later arguments can rebind.
    pub argument_hints: Vec<Type>,
    pub input_formats: Vec<crate::value::TextFormat>,
    pub constant_arguments: bool,
    pub results: Vec<Type>,
    /// A shared result kind known before generic arguments bind its type.
    pub result_kind: Option<crate::types::KindClass>,
    /// Semantic result kinds when a generic signature alone is broader.
    /// Empty means the function has no additional domain restriction.
    pub result_domain: Vec<crate::types::KindClass>,
    /// This build cannot evaluate any call of the function.
    pub unfoldable: bool,
    pub text_domain: Option<crate::value::TextDomain>,
    /// Results that no longer depend on an unbound signature variable.
    pub fixed_results: Vec<Type>,
    /// Every compatible result is unchanged by later argument bindings.
    pub result_stable: bool,
    pub finish: bool,
    pub extent: usize,
    pub required: Option<usize>,
}

/// Type variable bindings of one call.
#[derive(Debug, Default, Clone)]
struct Vars {
    map: BTreeMap<String, Type>,
    /// A tree function: `R` is the root type and `N` its node type.
    tree: bool,
}

fn is_lambda(value: &Value) -> bool {
    matches!(value.as_node(), Some(Node::Lambda { .. }))
}

impl<'a> Checker<'a> {
    /// A function call `f(args)`.
    pub fn call(
        &mut self,
        at: &Value,
        function: &str,
        args: &[Value],
        expected: Option<&Type>,
        cx: &Cx,
    ) -> Type {
        let Some(entry) = schema::function(function) else {
            self.report(
                "D2602",
                format!("`{function}` is not a function of `logic.functions`."),
                At::Value(at),
            );
            for arg in args {
                if !is_lambda(arg) {
                    self.expr(arg, None, cx);
                }
            }
            return Type::Any;
        };
        if cx.reactive && (function == "uid" || (function == "now" && args.is_empty())) {
            self.report(
                "D2508",
                format!("`{function}()` changes at every run, so it cannot stand where values are recomputed; use it in an action."),
                At::Value(at),
            );
        }
        let Some(overloads) = entry.ty.and_then(super::sig::signatures) else { return Type::Any };
        let tree = entry.path.starts_with("logic.functions.data.tree-");
        let errors = self.out.iter().filter(|d| d.is_error()).count();
        let (ty, form, unknown) = self.overloads_with(at, function, &overloads, args, expected, cx, tree);
        self.record_call(at, form.map(|form| CallStatics { form, result: ty.clone() }));
        if unknown {
            return Type::Any;
        }
        // Only a well-typed call is evaluated.
        if self.quiet == 0 && self.out.iter().filter(|d| d.is_error()).count() > errors {
            return ty;
        }
        self.constant_call(at, function, args, ty)
    }

    /// A call of a readout or payload field: no type variables.
    pub fn overloads(
        &mut self,
        at: &Value,
        what: &str,
        overloads: &[Overload],
        args: &[Value],
        expected: Option<&Type>,
        cx: &Cx,
    ) -> Type {
        let (ty, _, unknown) = self.overloads_with(at, what, overloads, args, expected, cx, false);
        if unknown { Type::Any } else { ty }
    }

    /// Chooses the overload of a call (05 §14.2 item 3) and types the
    /// call; returns its type, the chosen form's index and whether the
    /// type depends on an argument whose `any` may stand for an unresolved
    /// node: another form with another result also takes the arguments,
    /// or the argument's parameter shares a bound type variable with the
    /// result. Such a call is `any` to its checks (10 §2.5 item 4). When
    /// another form also takes the arguments, no form is chosen: the
    /// evaluator fits the values.
    #[allow(clippy::too_many_arguments)]
    fn overloads_with(
        &mut self,
        at: &Value,
        what: &str,
        overloads: &[Overload],
        args: &[Value],
        _expected: Option<&Type>,
        cx: &Cx,
        tree: bool,
    ) -> (Type, Option<usize>, bool) {
        // A lambda where no form takes a function is D2604 (05 §14.4).
        for (i, arg) in args.iter().enumerate() {
            let fits = overloads.iter().any(|o| {
                o.accepts_count(args.len())
                    && o.param(i).is_some_and(|p| matches!(p.ty, SigType::Func { .. }))
            });
            if is_lambda(arg) && !fits {
                self.report(
                    "D2604",
                    format!("`{what}` takes no function at this position; a lambda cannot stand here."),
                    At::Value(arg),
                );
                for arg in args {
                    if !is_lambda(arg) {
                        self.expr(arg, None, cx);
                    }
                }
                return (Type::Any, None, false);
            }
        }
        // Plain arguments are typed once; lambdas after an overload is chosen.
        let before = self.unresolved;
        let mut unknown = vec![false; args.len()];
        let mut arg_types: Vec<Option<Type>> = Vec::with_capacity(args.len());
        for (i, a) in args.iter().enumerate() {
            if is_lambda(a) || matches!(a, Value::Symbol(_)) {
                arg_types.push(None);
            } else {
                let (ty, unresolved) = self.operand(a, cx);
                unknown[i] = unresolved;
                arg_types.push(Some(ty));
            }
        }
        // Lambda parameters typed from arguments that met an unresolved
        // node may stand for it.
        let args_unresolved = self.unresolved != before;
        let mut lit_error = false;
        for (form, overload) in overloads.iter().enumerate() {
            if !overload.accepts_count(args.len()) {
                continue;
            }
            if let Some(vars) = self.try_overload(overload, args, &arg_types, tree, &mut lit_error, cx) {
                let depends = unknown.iter().enumerate().any(|(i, &u)| {
                    u && matches!(overload.param(i).map(|p| &p.ty), Some(SigType::Plain(p))
                        if shares_bound_var(p, &overload.result, &vars))
                });
                // Other forms that also take the arguments, by whether their
                // result differs.
                let result = subst(&overload.result, &vars);
                let mut others: Vec<bool> = Vec::new();
                if unknown.contains(&true) {
                    for other in &overloads[form + 1..] {
                        if !other.accepts_count(args.len()) {
                            continue;
                        }
                        if let Some(v) = self.try_overload(other, args, &arg_types, tree, &mut false, cx) {
                            others.push(subst(&other.result, &v) != result);
                        }
                    }
                }
                let ty = self.finish_call(overload, args, &arg_types, vars, args_unresolved, cx);
                // The run chooses a form the unknown argument leaves open.
                let chosen = others.is_empty().then_some(form);
                return (ty, chosen, depends || others.contains(&true));
            }
        }
        if lit_error {
            let names: Vec<String> = overloads
                .iter()
                .filter_map(|o| {
                    o.params.iter().find_map(|p| match &p.ty {
                        SigType::Lit(n) => Some(format!("`{n}`")),
                        _ => None,
                    })
                })
                .collect();
            self.report(
                "D2603",
                format!("`{what}` needs a literal symbol to choose its form: one of {}.", names.join(", ")),
                At::Value(at),
            );
        } else {
            let found: Vec<String> = args
                .iter()
                .zip(arg_types.iter())
                .map(|(a, t)| match (a, t) {
                    (_, Some(t)) => format!("`{t}`"),
                    (Value::Symbol(s), None) => format!("`{s}`"),
                    _ => "a lambda".to_string(),
                })
                .collect();
            let forms: Vec<String> = overloads.iter().map(|o| format!("`{what}{}`", o.text())).collect();
            self.report(
                "D2601",
                format!("No form of `{what}` takes ({}); it takes {}.", found.join(", "), forms.join(" or ")),
                At::Value(at),
            );
        }
        // Keep checking inside lambdas with unknown parameter types.
        for arg in args {
            if let Some(Node::Lambda { params, body }) = arg.as_node() {
                self.lambda(arg, params, body, &[Type::Any, Type::Number], None, true, cx);
            }
        }
        (Type::Any, None, false)
    }

    /// Whether `overload` accepts the arguments; binds type variables.
    fn try_overload(
        &mut self,
        overload: &Overload,
        args: &[Value],
        arg_types: &[Option<Type>],
        tree: bool,
        lit_error: &mut bool,
        cx: &Cx,
    ) -> Option<Vars> {
        let mut vars = Vars { map: BTreeMap::new(), tree };
        for (i, arg) in args.iter().enumerate() {
            let param = overload.param(i)?;
            match (&param.ty, arg.as_node()) {
                (SigType::Lit(name), _) => match arg {
                    Value::Symbol(s) if s == name => {}
                    Value::Symbol(_) => return None,
                    _ => {
                        *lit_error = true;
                        return None;
                    }
                },
                (SigType::Func { .. }, Some(Node::Lambda { .. })) => {}
                (SigType::Func { optional: true, .. }, _) => {
                    let ty = arg_types.get(i).cloned().flatten()?;
                    if !matches!(ty, Type::None | Type::Any) {
                        return None;
                    }
                }
                (SigType::Func { .. }, _) | (_, Some(Node::Lambda { .. })) => return None,
                (SigType::Plain(p), _) => {
                    let ty = match (arg, arg_types.get(i).cloned().flatten()) {
                        (_, Some(t)) => t,
                        (Value::Symbol(s), None) => {
                            // A bare name takes the parameter's symbol members.
                            let expected = subst(p, &vars);
                            match self.symbol_members(&expected) {
                                Some(members) if !members.iter().any(|m| m == s) => {
                                    if self
                                        .members(&expected)
                                        .iter()
                                        .any(|m| matches!(m, Type::Font | Type::Image | Type::Vector))
                                    {
                                        expected
                                    } else {
                                        return None;
                                    }
                                }
                                _ => Type::symbols([&**s]),
                            }
                        }
                        _ => Type::Any,
                    };
                    if !self.bind(p, &ty, &mut vars, 0) {
                        return None;
                    }
                    let want = subst(p, &vars);
                    let fits = if list_items(arg).is_some() || record_entries(arg).is_some() {
                        self.literal_fits(arg, &want, cx)
                    } else {
                        self.assignable(&ty, &want) || self.assignable(&ty.non_optional(), &want)
                    };
                    if !fits {
                        return None;
                    }
                }
            }
        }
        Some(vars)
    }

    /// Whether a list, record or map literal checks against a parameter
    /// type as its own call would check it: an overload's arguments are
    /// checked so (05 §14.2 item 3). A record literal with a field the
    /// parameter lacks does not pass, and one given for a map is a map
    /// (§5.5 item 3). The literal was typed without the parameter's type,
    /// which met its unresolved nodes already; the check reports nothing.
    fn literal_fits(&mut self, arg: &Value, want: &Type, cx: &Cx) -> bool {
        let unresolved = self.unresolved;
        let fits = self.fits(arg, want, cx);
        self.unresolved = unresolved;
        fits
    }

    /// Checks the chosen overload's arguments for real and types the result.
    /// `args_unresolved` says the plain arguments met an unresolved node.
    fn finish_call(
        &mut self,
        overload: &Overload,
        args: &[Value],
        arg_types: &[Option<Type>],
        vars: Vars,
        args_unresolved: bool,
        cx: &Cx,
    ) -> Type {
        let vars = self.check_call_args(overload, args, arg_types, vars, args_unresolved, cx);
        subst(&overload.result, &vars)
    }

    fn check_call_args(
        &mut self,
        overload: &Overload,
        args: &[Value],
        arg_types: &[Option<Type>],
        mut vars: Vars,
        args_unresolved: bool,
        cx: &Cx,
    ) -> Vars {
        for (i, arg) in args.iter().enumerate() {
            let Some(param) = overload.param(i) else { continue };
            match &param.ty {
                SigType::Plain(p) => {
                    let want = subst(p, &vars);
                    let literal = list_items(arg).is_some() || record_entries(arg).is_some();
                    match arg_types.get(i).cloned().flatten() {
                        Some(ty) if !literal => {
                            if !self.assignable(&ty, &want) {
                                self.fit(&ty, &want, arg);
                            }
                        }
                        // A literal and a bare name take the parameter's type.
                        _ => {
                            self.expr(arg, Some(&want), cx);
                        }
                    }
                }
                SigType::Func { param: p, result, .. } => {
                    let Some(Node::Lambda { params, body }) = arg.as_node() else { continue };
                    let first = subst(p, &vars);
                    let want = if has_vars(result) { None } else { Some(subst(result, &vars)) };
                    let got = self.lambda(
                        arg,
                        params,
                        body,
                        &[first, Type::Number],
                        want.as_ref(),
                        args_unresolved,
                        cx,
                    );
                    if want.is_none() {
                        if self.bind(result, &got, &mut vars, 0) {
                            self.fit(&got, &subst(result, &vars), body);
                        } else {
                            self.report(
                                "D2601",
                                format!(
                                    "The lambda result `{got}` cannot bind its call's result type variables."
                                ),
                                At::Value(body),
                            );
                        }
                    }
                }
                SigType::Lit(_) => {}
            }
        }
        vars
    }

    /// Uses the same overload binding and argument checks for an authored
    /// prefix. No overload is selected ahead of the completed source call.
    pub(super) fn call_parameters(
        &mut self,
        overloads: &[Overload],
        args: &[Value],
        tree: bool,
        cx: &Cx,
    ) -> CallParameters {
        self.out.clear();
        let before = self.unresolved;
        let arg_types: Vec<_> = args
            .iter()
            .map(|a| {
                if is_lambda(a) || matches!(a, Value::Symbol(_)) {
                    None
                } else {
                    Some(self.expr(a, None, cx))
                }
            })
            .collect();
        if self.out.iter().any(crate::diag::Diagnostic::is_error) {
            return CallParameters::default();
        }
        let args_unresolved = self.unresolved != before;
        let mut out = CallParameters::default();
        let mut kinds = Vec::new();
        let mut stable = true;
        for overload in overloads {
            self.out.clear();
            let Some(vars) = self.try_overload(overload, args, &arg_types, tree, &mut false, cx) else {
                continue;
            };
            let vars = self.check_call_args(overload, args, &arg_types, vars, args_unresolved, cx);
            if self.out.iter().any(crate::diag::Diagnostic::is_error) {
                continue;
            }
            stable &= !later_arguments_change_result(overload, args.len(), tree);
            out.required = Some(out.required.map_or(overload.min_args(), |n| n.min(overload.min_args())));
            out.constant_arguments |= overload.params.iter().all(|param| {
                !matches!(param.ty, SigType::Func { optional: false, .. }) || param.default.is_some()
            });
            let mut result_vars = Vec::new();
            collect_vars(&overload.result, &mut result_vars);
            let fixed = result_vars.iter().all(|name| vars.map.contains_key(*name));
            for bounds in result_variants(overload, &vars) {
                let result = subst(&overload.result, &bounds);
                let result_template = overload.result.non_optional();
                let kind = if vars.tree
                    && matches!(type_var(&result_template), Some("R" | "N"))
                    && type_var(&result_template).is_some_and(|name| !vars.map.contains_key(name))
                {
                    Some(crate::types::KindClass::Object)
                } else {
                    result.non_optional().kind_class(self.types)
                };
                kinds.push(kind);
                if fixed && !out.fixed_results.contains(&result) {
                    out.fixed_results.push(result.clone());
                }
                if !out.results.contains(&result) {
                    out.results.push(result);
                }
            }
            out.finish |= overload.accepts_count(args.len());
            out.extent = out.extent.max(overload.params.len());
            if let Some(param) = overload.param(args.len()) {
                for format in &param.input_formats {
                    if !out.input_formats.contains(format) {
                        out.input_formats.push(*format);
                    }
                }
                if let SigType::Plain(template) = &param.ty {
                    let bound = subst(template, &vars);
                    for candidate in self.argument_variants(template, &vars) {
                        let ty = subst(template, &candidate);
                        if ty != bound && !out.argument_hints.contains(&bound) {
                            out.argument_hints.push(bound.clone());
                        }
                        let ty = SigType::Plain(ty);
                        if !out.next.contains(&ty) {
                            out.next.push(ty);
                        }
                    }
                    continue;
                }
                let ty = match &param.ty {
                    SigType::Plain(_) => unreachable!("plain parameters are handled above"),
                    SigType::Lit(name) => SigType::Lit(name.clone()),
                    SigType::Func { param, result, optional } => SigType::Func {
                        param: subst(param, &vars),
                        result: subst(result, &vars),
                        optional: *optional,
                    },
                };
                if !out.next.contains(&ty) {
                    out.next.push(ty);
                }
            }
        }
        if let Some(Some(kind)) = kinds.first()
            && kinds.iter().all(|other| *other == Some(*kind))
        {
            out.result_kind = Some(*kind);
        }
        out.result_stable = stable && out.results.len() == 1;
        out
    }

    // T/U/K join all non-lambda arguments, so an earlier bound is a
    // preferred input shape, not a constraint on the next argument.
    // Numeric domains reuse the actual binder: N can widen number to
    // length/angle, while M keeps its already-bound kind.
    fn argument_variants(&mut self, template: &Type, vars: &Vars) -> Vec<Vars> {
        let mut names = Vec::new();
        collect_vars(template, &mut names);
        let mut input = vars.clone();
        for name in ["T", "U", "K"] {
            input.map.remove(name);
        }
        let mut variants = vec![input];
        for name in ["N", "M"] {
            if !names.contains(&name) {
                continue;
            }
            let Some(members) = numeric_variable_members(name, vars.tree) else { continue };
            let parameter = Type::Named(crate::types::TypeName::engine(name));
            let allowed: Vec<_> = members
                .iter()
                .filter(|ty| self.bind(&parameter, ty, &mut vars.clone(), 0))
                .cloned()
                .collect();
            variants = variants
                .into_iter()
                .flat_map(|input| {
                    allowed.iter().map(move |ty| {
                        let mut next = input.clone();
                        next.map.insert(name.to_string(), ty.clone());
                        next
                    })
                })
                .collect();
        }
        variants
    }

    /// Checks a lambda with parameter types; returns its body's type.
    /// `unresolved` says the parameter types came with an unresolved node.
    #[allow(clippy::too_many_arguments)]
    pub fn lambda(
        &mut self,
        at: &Value,
        params: &[Rc<str>],
        body: &Value,
        types: &[Type],
        result: Option<&Type>,
        unresolved: bool,
        cx: &Cx,
    ) -> Type {
        if params.is_empty() || params.len() > 2 {
            self.report("D2604", "A lambda takes one or two parameters.", At::Value(at));
        }
        let mark = self.locals.len();
        for (i, name) in params.iter().enumerate() {
            self.declare_local(name, at, cx);
            let ty = types.get(i).cloned().unwrap_or(Type::Any);
            self.push_local(name.clone(), ty, LocalKind::Lambda, unresolved);
        }
        let ty = self.expr(body, result, cx);
        self.locals.truncate(mark);
        ty
    }

    /// The checks of a name a value declares (D1001, D1005).
    pub fn declare_local(&mut self, name: &str, at: &Value, cx: &Cx) {
        if name == "item" || name == "index" {
            self.report(
                "D1005",
                format!("`${name}` is only the alias of a `structure.each`; choose another name."),
                At::Value(at),
            );
        } else if self.visible(name, cx) {
            self.report(
                "D1001",
                format!("`${name}` is already visible here; choose another name."),
                At::Value(at),
            );
        }
    }

    /// Binds the type variables of `param` from an argument type (05 §14.3).
    fn bind(&mut self, param: &Type, arg: &Type, vars: &mut Vars, depth: u32) -> bool {
        if depth > 16 || matches!(arg, Type::Any) {
            return true;
        }
        if let Some(var) = type_var(param) {
            let var = var.to_string();
            let bound = vars.map.get(&var).cloned();
            let arg = if matches!(arg, Type::Never) { return true } else { arg };
            let next = match (var.as_str(), vars.tree) {
                ("R", true) => {
                    let Some(node) = self.tree_node(&arg.non_optional()) else { return false };
                    vars.map.insert("N".to_string(), node);
                    Some(arg.clone())
                }
                ("N", false) => {
                    let Some(arg) = arg.non_optional_in(self.types) else { return false };
                    if !numeric_variable_members(&var, vars.tree).is_some_and(|types| types.contains(&arg)) {
                        return false;
                    }
                    match bound {
                        None => Some(arg),
                        Some(b) if b == arg => Some(b),
                        Some(Type::Number) if matches!(arg, Type::Length | Type::Angle) => Some(arg),
                        Some(b @ (Type::Length | Type::Angle)) if arg == Type::Number => Some(b),
                        Some(_) => return false,
                    }
                }
                ("M", _) => {
                    let Some(arg) = arg.non_optional_in(self.types) else { return false };
                    if !numeric_variable_members(&var, vars.tree).is_some_and(|types| types.contains(&arg)) {
                        return false;
                    }
                    match bound {
                        None => Some(arg),
                        Some(b) if b == arg => Some(b),
                        Some(_) => return false,
                    }
                }
                _ => match bound {
                    None => Some(arg.clone()),
                    Some(b) => Some(match self.join(&b, arg) {
                        Some(j) => j,
                        None => return false,
                    }),
                },
            };
            if let Some(t) = next {
                vars.map.insert(var, t);
            }
            return true;
        }
        match (param, self.expand(&arg.non_optional())) {
            (Type::List(p), Type::List(a)) | (Type::Map(p), Type::Map(a)) => {
                self.bind(p, &a, vars, depth + 1)
            }
            (Type::Optional(p), _) => self.bind(p, &arg.non_optional(), vars, depth + 1),
            (Type::Record(pf), Type::Record(af)) => {
                for f in pf.iter() {
                    if let Some(g) = af.iter().find(|g| g.name == f.name)
                        && !self.bind(&f.ty, &g.ty, vars, depth + 1)
                    {
                        return false;
                    }
                }
                true
            }
            _ => true,
        }
    }

    /// A call with constant arguments is evaluated once (05 §5.9 item 2,
    /// §14.8 item 3): one that fails is D2605, and a `T?` result of a
    /// constant call that is present is a `T`.
    fn constant_call(&mut self, at: &Value, function: &str, args: &[Value], ty: Type) -> Type {
        if function == "now" {
            // The clock is not known at check time; only the step is.
            if let Some(Value::Duration(ms)) = args.first()
                && *ms < 16.0
            {
                self.report("D2605", "A `now` step is at least `16ms`.", At::Value(at));
            }
            return ty;
        }
        if function == "uid"
            || !args.iter().all(|a| {
                super::members::is_constant(a, true, self.types, &self.statics)
                    && !super::members::has_variable(a)
            })
        {
            return ty;
        }
        match super::constant::evaluate_constant(at, self.types, &self.statics) {
            super::constant::Outcome::Fails(message) => {
                let text = crate::syntax::format_value("a", at, true).unwrap_or_else(|| function.to_string());
                self.report("D2605", format!("`{text}` fails at every run: {message}"), At::Value(at));
                ty
            }
            super::constant::Outcome::Value(value) if ty.is_optional() && ty != Type::Any => {
                if value.is_none() { Type::None } else { ty.non_optional() }
            }
            _ => ty,
        }
    }
}

/// Numeric type variable domains are shared by binding and editor metadata.
fn numeric_variable_members(name: &str, tree: bool) -> Option<&'static [Type]> {
    match (name, tree) {
        ("N", false) => Some(&super::types::NUMERIC_TYPES),
        ("M", _) => Some(&[Type::Number, Type::Duration, Type::Angle]),
        _ => None,
    }
}

fn result_variants(overload: &Overload, vars: &Vars) -> Vec<Vars> {
    let mut names = Vec::new();
    collect_vars(&overload.result, &mut names);
    let mut variants = vec![vars.clone()];
    for name in ["N", "M"] {
        if !names.contains(&name) || vars.map.contains_key(name) {
            continue;
        }
        if let Some(members) = numeric_variable_members(name, vars.tree) {
            variants = variants
                .into_iter()
                .flat_map(|vars| {
                    members.iter().map(move |ty| {
                        let mut next = vars.clone();
                        next.map.insert(name.to_string(), ty.clone());
                        next
                    })
                })
                .collect();
        }
    }
    variants
}

fn has_vars(ty: &Type) -> bool {
    match ty {
        _ if type_var(ty).is_some() => true,
        Type::List(i)
        | Type::Map(i)
        | Type::Optional(i)
        | Type::Source(i)
        | Type::Handle(i)
        | Type::Stream(i) => has_vars(i),
        Type::Record(fields) => fields.iter().any(|f| has_vars(&f.ty)),
        Type::Union(members) => members.iter().any(has_vars),
        _ => false,
    }
}

/// Whether `param` and `result` share a type variable that `vars` binds.
fn shares_bound_var(param: &Type, result: &Type, vars: &Vars) -> bool {
    let mut names = Vec::new();
    collect_vars(param, &mut names);
    let mut in_result = Vec::new();
    collect_vars(result, &mut in_result);
    names.iter().any(|n| in_result.contains(n) && vars.map.contains_key(*n))
}

fn collect_vars<'t>(ty: &'t Type, out: &mut Vec<&'t str>) {
    if let Some(var) = type_var(ty) {
        out.push(var);
        return;
    }
    match ty {
        Type::List(i)
        | Type::Map(i)
        | Type::Optional(i)
        | Type::Source(i)
        | Type::Handle(i)
        | Type::Stream(i) => collect_vars(i, out),
        Type::Record(fields) => fields.iter().for_each(|f| collect_vars(&f.ty, out)),
        Type::Union(members) => members.iter().for_each(|m| collect_vars(m, out)),
        _ => {}
    }
}

// Future plain arguments and lambda outputs bind signature variables.
// A changed lambda input can also change its already written body's type.
fn later_arguments_change_result(overload: &Overload, written: usize, tree: bool) -> bool {
    let mut changed = Vec::new();
    for parameter in
        overload.params.iter().skip(written).chain(overload.params.last().filter(|_| overload.variadic))
    {
        match &parameter.ty {
            SigType::Plain(ty) | SigType::Func { result: ty, .. } => collect_vars(ty, &mut changed),
            SigType::Lit(_) => {}
        }
    }
    loop {
        let before = changed.len();
        if tree && changed.contains(&"R") && !changed.contains(&"N") {
            changed.push("N");
        }
        for parameter in &overload.params {
            if let SigType::Func { param, result, .. } = &parameter.ty {
                let mut inputs = Vec::new();
                collect_vars(param, &mut inputs);
                if inputs.iter().any(|name| changed.contains(name)) {
                    let mut outputs = Vec::new();
                    collect_vars(result, &mut outputs);
                    for name in outputs {
                        if !changed.contains(&name) {
                            changed.push(name);
                        }
                    }
                }
            }
        }
        if changed.len() == before {
            break;
        }
    }
    let mut results = Vec::new();
    collect_vars(&overload.result, &mut results);
    results.iter().any(|name| changed.contains(name))
}

/// `ty` with bound variables replaced; unbound ones are `any`.
fn subst(ty: &Type, vars: &Vars) -> Type {
    if let Some(var) = type_var(ty) {
        return vars.map.get(var).cloned().unwrap_or(Type::Any);
    }
    match ty {
        Type::List(i) => Type::list(subst(i, vars)),
        Type::Map(i) => Type::map(subst(i, vars)),
        Type::Optional(i) => Type::optional(subst(i, vars)),
        Type::Source(i) => Type::Source(Box::new(subst(i, vars))),
        Type::Handle(i) => Type::Handle(Box::new(subst(i, vars))),
        Type::Record(fields) => Type::Record(
            fields
                .iter()
                .map(|f| Field { name: f.name.clone(), ty: subst(&f.ty, vars) })
                .collect::<Vec<_>>()
                .into(),
        ),
        Type::Union(members) => {
            let members: Vec<Type> = members.iter().map(|m| subst(m, vars)).collect();
            if members.contains(&Type::Any) { Type::Any } else { Type::union(members).unwrap_or(Type::Any) }
        }
        other => other.clone(),
    }
}
