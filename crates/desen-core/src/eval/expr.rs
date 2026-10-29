//! The expression evaluator (spec 05 §6–§13).
//!
//! Values are evaluated recursively. Every evaluated expression node costs
//! one VM step (05 §13.4); plain values are not nodes and cost nothing.
//! Recursion is bounded by VALUE_NESTING, which also bounds the nesting of
//! any document value the evaluator is given.

use std::rc::Rc;

use super::cast;
use super::env::{Env, EvalError, EvalResult, Locals, VarRead};
use super::library::{self, Arg};
use super::limits::{self, VALUE_NESTING};
use super::ops::{self, kind_name};
use super::select::{self, Step};
use super::text::text_of;
use crate::syntax::node::{BinaryOp, MatchArm, MatchSubject, Node, UnaryOp};
use crate::types::Type;
use crate::value::{FileRef, Record, Value};

#[cfg(test)]
thread_local! {
    pub(crate) static CALL_ARGS_HEAP: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    pub(crate) static MEMBER_CHAIN_HEAP: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

pub(crate) struct Eval<'a> {
    pub(crate) locals: &'a mut Locals,
    pub(crate) env: &'a mut dyn Env,
    depth: usize,
}

/// What a `match` compares its patterns with.
enum Subject {
    One(Value),
    Tuple(Vec<Value>),
}

pub(crate) fn not_a_value(node: &Node) -> EvalError {
    if node.is_action() {
        EvalError::new("D2707", format!("The action `{}` is not a value.", node.op()))
    } else {
        match node {
            Node::Hole => EvalError::new("D6203", "An unfilled hole `?` has no value."),
            Node::Lambda { .. } => {
                EvalError::new("D2604", "A lambda is only a value as a direct argument of a function.")
            }
            _ => EvalError::new("D6204", format!("A `{}` node is not an expression here.", node.op())),
        }
    }
}

fn not_boolean(operator: &str, value: &Value) -> EvalError {
    EvalError::new("R7006", format!("`{operator}` needs a boolean, not a {}.", kind_name(value)))
}

fn not_callable() -> EvalError {
    EvalError::new("D2505", "Only a parameterized readout or an event payload field can be called.")
}

/// A `member` chain `base.a.b.c` as its base and names.
fn member_chain(node: &Node) -> Option<(&Value, Vec<Rc<str>>)> {
    let Node::Member { target, name } = node else { return None };
    #[cfg(test)]
    MEMBER_CHAIN_HEAP.with(|n| n.set(n.get() + 1));
    let mut names = vec![name.clone()];
    let mut base = target;
    while let Some(Node::Member { target, name }) = base.as_node() {
        names.push(name.clone());
        base = target;
    }
    names.reverse();
    Some((base, names))
}

impl<'a> Eval<'a> {
    pub(crate) fn new(locals: &'a mut Locals, env: &'a mut dyn Env) -> Self {
        Eval { locals, env, depth: 0 }
    }

    /// Evaluates a document value: a plain value is itself.
    pub(crate) fn value(&mut self, value: &Value) -> EvalResult<Value> {
        let Value::Expr(node) = value else {
            return Ok(value.clone());
        };
        if self.depth >= VALUE_NESTING {
            return Err(limits::too_deep());
        }
        self.depth += 1;
        let result = self.node(node);
        self.depth -= 1;
        result
    }

    pub(crate) fn values(&mut self, values: &[Value]) -> EvalResult<Vec<Value>> {
        values.iter().map(|value| self.value(value)).collect()
    }

    /// A test position (05 §8.4): `true`, or an optional that holds a value.
    /// A test of static type `any` casts its value to boolean instead, and
    /// a failed cast is R7006 (05 §12 item 2).
    pub(crate) fn test(&mut self, value: &Value) -> EvalResult<bool> {
        let cast = value.as_node().and_then(|node| self.env.statics(node)).is_some_and(|s| s.any_test);
        match self.value(value)? {
            Value::Boolean(b) => Ok(b),
            // Only a boolean passes the cast, so this is R7006.
            other if cast => {
                cast::convert(other, &Type::Boolean, self.env.types()).map(|v| v == Value::Boolean(true))
            }
            Value::None => Ok(false),
            _ => Ok(true),
        }
    }

    fn node(&mut self, node: &Node) -> EvalResult<Value> {
        self.env.step(1)?;
        match node {
            Node::Var { name } => match self.locals.get(name) {
                Some(value) => Ok(value.clone()),
                None => self.env.var(name),
            },
            Node::Thing { name, keys } => {
                let keys = self.values(keys)?;
                self.env.thing_named(name, &keys)
            }
            Node::ThingId { id } => match self.value(id)? {
                Value::None => Ok(Value::None),
                id => self.env.thing_by_id(&id),
            },
            Node::SelfRef => self.env.self_thing(),
            Node::Parent => self.env.parent_thing(),
            Node::Event => self.env.event(),
            Node::Variable { collection, entry } => self.env.variable(collection, entry),
            Node::VariablePart { variable, path } => {
                if !matches!(variable.as_node(), Some(Node::Variable { .. }))
                    || !crate::syntax::node::variable_path(path)
                {
                    return Err(EvalError::new(
                        "R7006",
                        "A token part needs a variable and a literal data path.",
                    ));
                }
                let value = self.value(variable)?;
                if let Value::List(steps) = path {
                    self.env.step(steps.len() as u64)?;
                }
                crate::syntax::node::variable_part(&value, path)
                    .cloned()
                    .ok_or_else(|| EvalError::new("R7002", "The token path names no value."))
            }
            // Dependencies (`uses`) are not implemented by this build.
            Node::Qualified { package, name } => {
                Err(EvalError::not_implemented(&format!("The dependency name `{package}::{name}`")))
            }
            Node::Call { function, args } => self.call(node, function, args),
            Node::Member { .. } => self.member(node),
            Node::StateOf { target, name } => match self.value(target)? {
                Value::None => Ok(Value::None),
                thing @ Value::Thing(_) => self.env.state_of(&thing, name),
                other => Err(EvalError::new(
                    "D2505",
                    format!("`.${name}` reads a thing, not a {}.", kind_name(&other)),
                )),
            },
            Node::Apply { target, args } => self.apply(target, args),
            Node::Index { target, index } => {
                let mut target = self.selector_target(target)?;
                let index = self.value(index)?;
                let key = match (&target.value, &index) {
                    (Value::Record(_), Value::Text(key)) => Some(key),
                    _ => None,
                };
                self.env.refine_var_read(&mut target, key);
                Ok(select::read(&target.value, &Step::Index(index)))
            }
            Node::Select { target, field, value, tree } => {
                let target = self.value(target)?;
                let value = self.value(value)?;
                let step = if *tree {
                    Step::Tree { field: field.clone(), value }
                } else {
                    Step::Select { field: field.clone(), value }
                };
                Ok(select::read(&target, &step))
            }
            Node::Unary { operator, operand } => {
                let operand = self.value(operand)?;
                match operator {
                    UnaryOp::Minus => ops::negate(&operand),
                    UnaryOp::Not => match operand {
                        Value::Boolean(b) => Ok(Value::Boolean(!b)),
                        other => Err(not_boolean("not", &other)),
                    },
                }
            }
            Node::Binary { operator, left, right } => self.binary(node, *operator, left, right),
            Node::Cond { test, then, otherwise } => {
                if self.test(test)? {
                    self.value(then)
                } else {
                    self.value(otherwise)
                }
            }
            Node::Match { subject, arms } => match self.match_arm(subject, arms)? {
                Some(arm) => match arms.get(arm) {
                    Some(arm) => self.value(&arm.value),
                    None => Err(no_arm()),
                },
                None => Err(no_arm()),
            },
            Node::List { items } => {
                let items = self.values(items)?;
                limits::list(items)
            }
            Node::Record { entries } => {
                limits::check_entries(entries.len())?;
                let mut record = Record::with_capacity(entries.len());
                for (key, value) in entries {
                    let value = self.value(value)?;
                    record.insert(key.clone(), value);
                }
                let value = Value::record(record);
                limits::check_nesting(&value)?;
                Ok(value)
            }
            Node::Text { parts } => {
                let mut out = String::new();
                for part in parts {
                    match part {
                        Value::Text(text) => out.push_str(text),
                        other => {
                            let value = self.value(other)?;
                            out.push_str(&text_of(&value)?);
                        }
                    }
                    limits::check_text(&out)?;
                }
                limits::text(&out)
            }
            other => Err(not_a_value(other)),
        }
    }

    fn binary(&mut self, node: &Node, operator: BinaryOp, left: &Value, right: &Value) -> EvalResult<Value> {
        match operator {
            BinaryOp::And | BinaryOp::Or => {
                let word = operator.text();
                let left = match self.value(left)? {
                    Value::Boolean(b) => b,
                    other => return Err(not_boolean(word, &other)),
                };
                // Short circuit (05 §7.5): the right side decides only when
                // the left side does not.
                if left == (operator == BinaryOp::Or) {
                    return Ok(Value::Boolean(left));
                }
                match self.value(right)? {
                    Value::Boolean(b) => Ok(Value::Boolean(b)),
                    other => Err(not_boolean(word, &other)),
                }
            }
            BinaryOp::Coalesce => match self.value(left)? {
                Value::None => self.value(right),
                // 05 §12 item 3: an `any` left side takes the right side's
                // type.
                present => match self.env.statics(node).and_then(|s| s.coalesce.as_ref()) {
                    Some(ty) => cast::convert(present, ty, self.env.types()),
                    None => Ok(present),
                },
            },
            _ => {
                let left = self.value(left)?;
                let right = self.value(right)?;
                match operator {
                    BinaryOp::Eq | BinaryOp::Ne => {
                        let mut count = 0;
                        let same = ops::equal_counting(&left, &right, &mut count);
                        self.env.step(count)?;
                        Ok(Value::Boolean(same == (operator == BinaryOp::Eq)))
                    }
                    BinaryOp::In | BinaryOp::NotIn => {
                        let mut count = 0;
                        let found = ops::member_of(&left, &right, &mut count)?;
                        self.env.step(count)?;
                        Ok(Value::Boolean(found == (operator == BinaryOp::In)))
                    }
                    BinaryOp::Lt | BinaryOp::Le | BinaryOp::Gt | BinaryOp::Ge => {
                        ops::compare(operator, &left, &right).map(Value::Boolean)
                    }
                    _ => ops::arithmetic(operator, &left, &right),
                }
            }
        }
    }

    fn selector_target(&mut self, value: &Value) -> EvalResult<VarRead> {
        if let Some(Node::Var { name }) = value.as_node()
            && self.locals.get(name).is_none()
        {
            if self.depth >= VALUE_NESTING {
                return Err(limits::too_deep());
            }
            self.depth += 1;
            let result = self.env.step(1).and_then(|()| self.env.var_read(name));
            self.depth -= 1;
            result
        } else {
            self.value(value).map(VarRead::whole)
        }
    }

    fn member_target(&mut self, value: &Value, name: Option<&Rc<str>>) -> EvalResult<Value> {
        let mut target = self.selector_target(value)?;
        let key = name.filter(|_| matches!(target.value, Value::Record(_)));
        self.env.refine_var_read(&mut target, key);
        Ok(target.value)
    }

    /// `t.a.b.c`: member access, where a thing value hands the remaining
    /// names to `Env::capability` (05 §6.9) and `.parent` to
    /// `Env::thing_parent`; `none` propagates (05 §8.1).
    fn member(&mut self, node: &Node) -> EvalResult<Value> {
        if let Node::Member { target, name } = node
            && !matches!(target.as_node(), Some(Node::Member { .. }))
        {
            self.env.step(0)?;
            let base = self.member_target(target, Some(name))?;
            return self.read_path(base, std::slice::from_ref(name));
        }
        let Some((base, names)) = member_chain(node) else {
            return Err(not_a_value(node));
        };
        // The outer member node is already charged; the inner ones are not
        // evaluated through `node`.
        self.env.step(names.len() as u64 - 1)?;
        let base = self.member_target(base, names.first())?;
        self.read_path(base, &names)
    }

    /// Reads `names` below `current`: on a thing the longest schema path is
    /// a capability read and `.parent` is the parent relation; elsewhere
    /// each name is a field; `none` stays `none` (05 §6.9, §8.1).
    pub(crate) fn read_path(&mut self, mut current: Value, names: &[Rc<str>]) -> EvalResult<Value> {
        let mut i = 0;
        while let Some(name) = names.get(i) {
            match &current {
                Value::None => return Ok(Value::None),
                Value::Thing(_) if &**name == "parent" => {
                    current = self.env.thing_parent(&current)?;
                    i += 1;
                }
                Value::Thing(_) => {
                    let rest = names.get(i..).unwrap_or_default();
                    let (value, used) = self.env.capability(&current, rest)?;
                    current = value;
                    i += used.clamp(1, rest.len());
                }
                Value::Source(source) => {
                    current = self.env.source_field(source, name)?;
                    i += 1;
                }
                Value::Handle(handle) => {
                    current = self.env.handle_field(handle, name)?;
                    i += 1;
                }
                Value::File(file) => {
                    current = file_field(file, name)?;
                    i += 1;
                }
                other => {
                    current = select::read(other, &Step::Field(name.clone()));
                    i += 1;
                }
            }
        }
        Ok(current)
    }

    /// `x.a.b(args)`: a parameterized readout on a thing, or an event
    /// payload field called with arguments (05 §6.7 item 2, §6.9 item 4).
    fn apply(&mut self, target: &Value, args: &[Value]) -> EvalResult<Value> {
        let Some((base, names)) = target.as_node().and_then(member_chain) else {
            return Err(not_callable());
        };
        self.env.step(names.len() as u64)?;
        if let (Some(Node::Event), [field]) = (base.as_node(), names.as_slice()) {
            self.env.step(1)?;
            let args = self.values(args)?;
            return self.env.event_call(field, &args);
        }
        let mut current = self.value(base)?;
        let mut i = 0;
        let last = names.len() - 1;
        loop {
            match &current {
                Value::None => {
                    self.values(args)?;
                    return Ok(Value::None);
                }
                Value::Thing(_) if i < last && names.get(i).is_some_and(|n| &**n == "parent") => {
                    current = self.env.thing_parent(&current)?;
                    i += 1;
                }
                Value::Thing(_) => {
                    let path = names.get(i..).unwrap_or_default().join(".");
                    let args = self.values(args)?;
                    return self.env.readout_call(&current, &path, &args);
                }
                other => {
                    let Some(name) = names.get(i).filter(|_| i < last) else {
                        return Err(not_callable());
                    };
                    current = select::read(other, &Step::Field(name.clone()));
                    i += 1;
                }
            }
        }
    }

    fn call(&mut self, node: &Node, function: &str, args: &[Value]) -> EvalResult<Value> {
        if args.len() > 4 {
            #[cfg(test)]
            CALL_ARGS_HEAP.with(|n| n.set(n.get() + 1));
            let mut evaluated = Vec::with_capacity(args.len());
            for arg in args {
                evaluated.push(match arg.as_node() {
                    Some(Node::Lambda { params, body }) => Arg::Lambda { params, body },
                    _ => Arg::Value(self.value(arg)?),
                });
            }
            return library::call(self, node, function, &evaluated);
        }
        let mut evaluated = std::array::from_fn::<_, 4, _>(|_| Arg::Value(Value::None));
        for (slot, arg) in evaluated.iter_mut().zip(args) {
            *slot = match arg.as_node() {
                Some(Node::Lambda { params, body }) => Arg::Lambda { params, body },
                _ => Arg::Value(self.value(arg)?),
            };
        }
        library::call(self, node, function, &evaluated[..args.len()])
    }

    /// Runs a lambda body with its parameters bound (05 §14.4).
    pub(crate) fn lambda(&mut self, params: &[Rc<str>], body: &Value, args: &[Value]) -> EvalResult<Value> {
        if params.is_empty() || params.len() > args.len() {
            return Err(EvalError::new("D2604", "The lambda takes more parameters than the function gives."));
        }
        let depth = self.locals.depth();
        self.locals.push_frame();
        for (param, arg) in params.iter().zip(args) {
            self.locals.bind(param.clone(), arg.clone());
        }
        let result = self.value(body);
        self.locals.truncate(depth);
        result
    }

    /// The first arm whose pattern (or guard) accepts, top to bottom; the
    /// subject is evaluated once (05 §10, §13.1).
    pub(crate) fn match_arm(
        &mut self,
        subject: &MatchSubject,
        arms: &[MatchArm],
    ) -> EvalResult<Option<usize>> {
        let subject = match subject {
            MatchSubject::Guard => {
                for (i, arm) in arms.iter().enumerate() {
                    if matches!(arm.pattern.as_node(), Some(Node::Wild)) || self.test(&arm.pattern)? {
                        return Ok(Some(i));
                    }
                }
                return Ok(None);
            }
            MatchSubject::Subject(value) => Subject::One(self.value(value)?),
            MatchSubject::Tuple(items) => Subject::Tuple(self.values(items)?),
        };
        for (i, arm) in arms.iter().enumerate() {
            if self.pattern(&arm.pattern, &subject)? {
                return Ok(Some(i));
            }
        }
        Ok(None)
    }

    fn pattern(&mut self, pattern: &Value, subject: &Subject) -> EvalResult<bool> {
        match (pattern.as_node(), subject) {
            (Some(Node::Wild), _) => Ok(true),
            (Some(Node::Alt { options }), _) => {
                for option in options {
                    if self.pattern(option, subject)? {
                        return Ok(true);
                    }
                }
                Ok(false)
            }
            (Some(Node::Tuple { items }), Subject::Tuple(values)) => {
                if items.len() != values.len() {
                    return Ok(false);
                }
                for (item, value) in items.iter().zip(values) {
                    if !self.pattern(item, &Subject::One(value.clone()))? {
                        return Ok(false);
                    }
                }
                Ok(true)
            }
            (Some(Node::TypeTest { ty }), Subject::One(value)) => {
                self.env.step(1)?;
                cast::type_test(value, ty, self.env.types())
            }
            (Some(Node::Hole), _) => Err(not_a_value(&Node::Hole)),
            // Asset values here are the running package's stems (05 §5.3
            // item 5), so none of them is a dependency's asset.
            (Some(Node::Qualified { .. }), _) => {
                self.env.step(1)?;
                Ok(false)
            }
            (Some(Node::Tuple { .. }) | Some(Node::TypeTest { .. }), _) => Ok(false),
            (Some(other), _) => Err(not_a_value(other)),
            (None, Subject::One(value)) => {
                // Literal patterns compare with `==` (05 §10 item 4).
                let mut count = 0;
                let same = ops::equal_counting(pattern, value, &mut count);
                self.env.step(1 + count)?;
                Ok(same)
            }
            (None, Subject::Tuple(_)) => Ok(false),
        }
    }
}

/// A field of a `file` (05 §3.6 item 1): its name, MIME type, size in bytes
/// and decoded image. This engine build decodes no images, so `image` on a
/// file with a PNG or JPEG signature (09 §5.6 item 3) is R7403; any other
/// file has no image. Other names read `none`, as reads never fail (05 §9).
fn file_field(file: &FileRef, name: &str) -> EvalResult<Value> {
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
    const JPEG: &[u8] = &[0xFF, 0xD8, 0xFF];
    match name {
        "name" => Ok(Value::text(file.name())),
        "type" => Ok(Value::text(file.mime_type())),
        "size" => Ok(Value::Number(file.size() as f64)),
        "image" if file.bytes().is_some_and(|bytes| bytes.starts_with(PNG) || bytes.starts_with(JPEG)) => {
            Err(EvalError::not_implemented("Decoding the image of a file"))
        }
        _ => Ok(Value::None),
    }
}

fn no_arm() -> EvalError {
    EvalError::new("R7006", "No arm of the `match` accepts the value.")
}
