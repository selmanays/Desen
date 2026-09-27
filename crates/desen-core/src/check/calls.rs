//! Calls (spec 05 §14): overload selection, type variables, lambdas and
//! the calls whose constant arguments fail at every run (D2605).

use std::collections::BTreeMap;
use std::rc::Rc;

use super::sig::{Overload, SigType, type_var};
use super::types::is_numeric;
use super::{At, Checker, Cx, LocalKind};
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
        let ty = self.overloads_with(at, function, &overloads, args, expected, cx, tree);
        self.constant_failure(at, function, args);
        ty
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
        self.overloads_with(at, what, overloads, args, expected, cx, false)
    }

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
    ) -> Type {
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
                return Type::Any;
            }
        }
        // Plain arguments are typed once; lambdas after an overload is chosen.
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
        let mut lit_error = false;
        for overload in overloads {
            if !overload.accepts_count(args.len()) {
                continue;
            }
            if let Some(vars) = self.try_overload(overload, args, &arg_types, tree, &mut lit_error) {
                return self.finish_call(at, overload, args, &arg_types, vars, cx);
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
                self.lambda(arg, params, body, &[Type::Any, Type::Number], None, cx);
            }
        }
        Type::Any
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
                }
            }
        }
        Some(vars)
    }

    /// Checks the chosen overload's arguments for real and types the result.
    fn finish_call(
        &mut self,
        at: &Value,
        overload: &Overload,
        args: &[Value],
        arg_types: &[Option<Type>],
        mut vars: Vars,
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
                    let got = self.lambda(arg, params, body, &[first, Type::Number], want.as_ref(), cx);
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
    pub fn lambda(
        &mut self,
        at: &Value,
        params: &[Rc<str>],
        body: &Value,
        types: &[Type],
        result: Option<&Type>,
        cx: &Cx,
    ) -> Type {
        if params.is_empty() || params.len() > 2 {
            self.report("D2604", "A lambda takes one or two parameters.", At::Value(at));
        }
        let mark = self.locals.len();
        for (i, name) in params.iter().enumerate() {
            self.declare_local(name, at, cx);
            let ty = types.get(i).cloned().unwrap_or(Type::Any);
            self.push_local(name.clone(), ty, LocalKind::Lambda);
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

    /// D2605: a call whose constant arguments fail at every run (05 §14.8).
    fn constant_failure(&mut self, at: &Value, function: &str, args: &[Value]) {
        let number = |i: usize| match args.get(i) {
            Some(Value::Number(x)) => Some(*x),
            _ => None,
        };
        let message = match function {
            "format-number" => {
                number(1).filter(|d| !(d.fract() == 0.0 && (0.0..=20.0).contains(d))).map(|d| {
                    format!(
                        "`decimals` is {}, but it must be a whole number from 0 to 20.",
                        crate::base::number::format_number(d)
                    )
                })
            }
            "format-shortcut" => match args.first() {
                Some(Value::Text(chord)) => {
                    super::formats::chord_error(chord).map(|e| format!("`{chord}` is not a chord: {e}"))
                }
                _ => None,
            },
            "now" => match args.first() {
                Some(Value::Duration(ms)) if *ms < 16.0 => {
                    Some("A `now` step is at least `16ms`.".to_string())
                }
                _ => None,
            },
            "floor" | "ceil" | "round" => match args.get(1) {
                Some(Value::Number(s) | Value::Duration(s) | Value::Angle(s)) if *s <= 0.0 => {
                    Some("The step must be greater than 0.".to_string())
                }
                _ => None,
            },
            "sqrt" => number(0)
                .filter(|x| *x < 0.0)
                .map(|_| "The square root of a negative number fails.".to_string()),
            "mod" => match args.get(1) {
                Some(Value::Number(y) | Value::Duration(y) | Value::Angle(y)) if *y == 0.0 => {
                    Some("`mod` by 0 fails.".to_string())
                }
                _ => None,
            },
            "range" if args.len() == 3 => {
                number(2).filter(|s| *s == 0.0).map(|_| "A `range` step of 0 fails.".to_string())
            }
            _ => None,
        };
        if let Some(message) = message {
            self.report("D2605", message, At::Value(at));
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
