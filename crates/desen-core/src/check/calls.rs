//! Calls (spec 05 §14): overload selection, type variables, lambdas and
//! the calls whose constant arguments fail at every run (D2605). The
//! choice of an overload is static: the form a call takes and its result
//! type are recorded for the evaluator (`eval::statics`).

use std::collections::BTreeMap;
use std::rc::Rc;

use super::expr::{list_items, record_entries};
use super::sig::{Overload, SigType, type_var};
use super::types::is_numeric;
use super::{At, Checker, Cx, LocalKind};
use crate::eval::CallStatics;
use crate::schema;
use crate::syntax::node::Node;
use crate::types::{Field, Type};
use crate::value::Value;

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
        let (ty, form) = self.overloads_with(at, function, &overloads, args, expected, cx, tree);
        self.record_call(at, form.map(|form| CallStatics { form, result: ty.clone() }));
        // Only a well-typed call is evaluated.
        if self.quiet == 0 && self.out.iter().filter(|d| d.is_error()).count() > errors {
            return ty;
        }
        self.constant_call(at, function, entry.env, args, ty)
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
        self.overloads_with(at, what, overloads, args, expected, cx, false).0
    }

    /// Chooses the overload of a call (05 §14.2 item 3) and types the
    /// call; returns its type and the chosen form's index.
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
    ) -> (Type, Option<usize>) {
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
                return (Type::Any, None);
            }
        }
        // Plain arguments are typed once; lambdas after an overload is chosen.
        let before = self.unresolved;
        let arg_types: Vec<Option<Type>> = args
            .iter()
            .map(|a| {
                if is_lambda(a) || matches!(a, Value::Symbol(_)) {
                    None
                } else {
                    Some(self.expr(a, None, cx))
                }
            })
            .collect();
        // Lambda parameters typed from arguments that met an unresolved
        // node may stand for it.
        let args_unresolved = self.unresolved != before;
        let mut lit_error = false;
        for (form, overload) in overloads.iter().enumerate() {
            if !overload.accepts_count(args.len()) {
                continue;
            }
            if let Some(vars) = self.try_overload(overload, args, &arg_types, tree, &mut lit_error) {
                let ty = self.finish_call(at, overload, args, &arg_types, vars, args_unresolved, cx);
                return (ty, Some(form));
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
        (Type::Any, None)
    }

    /// Whether `overload` accepts the arguments; binds type variables.
    fn try_overload(
        &mut self,
        overload: &Overload,
        args: &[Value],
        arg_types: &[Option<Type>],
        tree: bool,
        lit_error: &mut bool,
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
                    if !self.assignable(&ty, &want) && !self.assignable(&ty.non_optional(), &want) {
                        return None;
                    }
                    if !self.literal_fields_fit(arg, &want, 0) {
                        return None;
                    }
                }
            }
        }
        Some(vars)
    }

    /// Whether the record literals of an argument, the argument itself and
    /// those inside its list and record literals, name only fields of the
    /// record types they meet in `want`. An overload checks its arguments
    /// as its own call would, where another field is D2401 (05 §14.2 item
    /// 3, §5.5 item 3); the arguments themselves were typed without it.
    fn literal_fields_fit(&self, arg: &Value, want: &Type, depth: u32) -> bool {
        if depth > 64 {
            return true;
        }
        if let Some(entries) = record_entries(arg) {
            let target = self
                .members(want)
                .into_iter()
                .map(|member| self.expand(&member))
                .find(|member| matches!(member, Type::Record(_) | Type::Map(_) | Type::Any));
            return match target {
                Some(Type::Record(fields)) => entries.iter().all(|(key, value)| {
                    fields
                        .iter()
                        .find(|field| field.name == *key)
                        .is_some_and(|field| self.literal_fields_fit(value, &field.ty, depth + 1))
                }),
                Some(Type::Map(element)) => {
                    entries.iter().all(|(_, value)| self.literal_fields_fit(value, &element, depth + 1))
                }
                _ => true,
            };
        }
        if let Some(items) = list_items(arg) {
            let element = self.members(want).into_iter().find_map(|member| match self.expand(&member) {
                Type::List(element) => Some(*element),
                _ => None,
            });
            return match element {
                Some(element) => items.iter().all(|item| self.literal_fields_fit(item, &element, depth + 1)),
                None => true,
            };
        }
        true
    }

    /// Checks the chosen overload's arguments for real and types the result.
    /// `args_unresolved` says the plain arguments met an unresolved node.
    #[allow(clippy::too_many_arguments)]
    fn finish_call(
        &mut self,
        at: &Value,
        overload: &Overload,
        args: &[Value],
        arg_types: &[Option<Type>],
        mut vars: Vars,
        args_unresolved: bool,
        cx: &Cx,
    ) -> Type {
        let _ = at;
        for (i, arg) in args.iter().enumerate() {
            let Some(param) = overload.param(i) else { continue };
            match &param.ty {
                SigType::Plain(p) => {
                    let want = subst(p, &vars);
                    match arg_types.get(i).cloned().flatten() {
                        Some(ty) => {
                            if !self.assignable(&ty, &want) {
                                self.fit(&ty, &want, arg);
                            }
                        }
                        None => {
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
                        self.bind(result, &got, &mut vars, 0);
                    }
                }
                SigType::Lit(_) => {}
            }
        }
        subst(&overload.result, &vars)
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
                    let arg = arg.non_optional();
                    if !is_numeric(&arg) {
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
                    let arg = arg.non_optional();
                    if !matches!(arg, Type::Number | Type::Duration | Type::Angle) {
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
    fn constant_call(&mut self, at: &Value, function: &str, env: bool, args: &[Value], ty: Type) -> Type {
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
            || !args.iter().all(|a| super::members::is_constant(a, true) && !super::members::has_variable(a))
        {
            return ty;
        }
        match super::constant::evaluate_constant(at, self.types) {
            super::constant::Outcome::Fails(message) => {
                let text = crate::syntax::format_value("a", at, true).unwrap_or_else(|| function.to_string());
                self.report("D2605", format!("`{text}` fails at every run: {message}"), At::Value(at));
                ty
            }
            super::constant::Outcome::Value(value) if !env && ty.is_optional() && ty != Type::Any => {
                if value.is_none() { Type::None } else { ty.non_optional() }
            }
            _ => ty,
        }
    }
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
