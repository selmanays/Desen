//! `expr` nodes as field maps (spec 08 §2.3–§2.6): `op` first, then the
//! fields in the op table's order. Persistence (04 §3.5) encodes a node as
//! this map.
//!
//! Field values: names (stored without `$`) are texts; a hole where a name
//! may be written is the hole node; `operator` is the operator's text;
//! `match.form` is a symbol; flags are booleans; list fields are lists;
//! `member-call.args` and `invoke.arguments` are maps in written order;
//! entry lists are lists of records.

use std::rc::Rc;

use crate::syntax::node::{
    BinaryOp, DeclEntry, EventDecl, MatchArm, MatchSubject, NameOrHole, Node, TimerOp, UnaryOp,
};
use crate::value::{Record, Value};

fn text(name: &Rc<str>) -> Value {
    Value::Text(name.clone())
}

fn opt(value: &Option<Value>) -> Value {
    value.clone().unwrap_or(Value::None)
}

fn opt_text(name: &Option<Rc<str>>) -> Value {
    name.as_ref().map_or(Value::None, text)
}

fn name_or_hole(name: &NameOrHole) -> Value {
    match name {
        NameOrHole::Name(name) => text(name),
        NameOrHole::Hole => Value::expr(Node::Hole),
    }
}

fn list(items: &[Value]) -> Value {
    Value::list(items.to_vec())
}

fn map(entries: &[(Rc<str>, Value)]) -> Value {
    Value::record(entries.iter().cloned().collect())
}

fn record(fields: Vec<(&str, Value)>) -> Value {
    Value::record(fields.into_iter().map(|(k, v)| (Rc::from(k), v)).collect())
}

/// The node's fields in op-table order, without `op`.
pub fn fields(node: &Node) -> Vec<(&'static str, Value)> {
    match node {
        Node::Var { name } => vec![("name", text(name))],
        Node::Thing { name, keys } => vec![("name", text(name)), ("keys", list(keys))],
        Node::ThingId { id } => vec![("id", id.clone())],
        Node::SelfRef | Node::Parent | Node::Event | Node::Wild | Node::Hole => Vec::new(),
        Node::Variable { collection, entry } => {
            vec![("collection", text(collection)), ("entry", text(entry))]
        }
        Node::Qualified { package, name } => vec![("package", text(package)), ("name", text(name))],
        Node::Call { function, args } => vec![("fn", text(function)), ("args", list(args))],
        Node::MemberCall { member, args } => vec![("member", text(member)), ("args", map(args))],
        Node::Member { target, name } | Node::StateOf { target, name } => {
            vec![("target", target.clone()), ("name", text(name))]
        }
        Node::Apply { target, args } => vec![("target", target.clone()), ("args", list(args))],
        Node::Index { target, index } => vec![("target", target.clone()), ("index", index.clone())],
        Node::Select { target, field, value, tree } => vec![
            ("target", target.clone()),
            ("field", text(field)),
            ("value", value.clone()),
            ("tree", Value::Boolean(*tree)),
        ],
        Node::Unary { operator, operand } => {
            let op = match operator {
                UnaryOp::Minus => "-",
                UnaryOp::Not => "not",
            };
            vec![("operator", Value::text(op)), ("operand", operand.clone())]
        }
        Node::Binary { operator, left, right } => {
            vec![("operator", Value::text(operator.text())), ("left", left.clone()), ("right", right.clone())]
        }
        Node::Cond { test, then, otherwise } => {
            vec![("test", test.clone()), ("then", then.clone()), ("else", otherwise.clone())]
        }
        Node::Match { subject, arms } => {
            let (form, subject) = match subject {
                MatchSubject::Subject(value) => ("subject", value.clone()),
                MatchSubject::Tuple(items) => ("tuple", list(items)),
                MatchSubject::Guard => ("guard", Value::None),
            };
            let arms = arms
                .iter()
                .map(|arm| record(vec![("pattern", arm.pattern.clone()), ("value", arm.value.clone())]))
                .collect();
            vec![("form", Value::symbol(form)), ("subject", subject), ("arms", Value::list(arms))]
        }
        Node::List { items } | Node::Tuple { items } => vec![("items", list(items))],
        Node::Record { entries } => {
            let entries =
                entries.iter().map(|(k, v)| record(vec![("key", text(k)), ("value", v.clone())])).collect();
            vec![("entries", Value::list(entries))]
        }
        Node::Text { parts } => vec![("parts", list(parts))],
        Node::Lambda { params, body } => {
            vec![("params", Value::list(params.iter().map(text).collect())), ("body", body.clone())]
        }
        Node::Alt { options } => vec![("options", list(options))],
        Node::TypeTest { ty } => vec![("type", ty.clone())],
        Node::Set { target, value } => vec![("target", target.clone()), ("value", value.clone())],
        Node::Let { name, value } => vec![("name", text(name)), ("value", value.clone())],
        Node::Toggle { target, item } => vec![("target", target.clone()), ("item", opt(item))],
        Node::Increment { target, by } => vec![("target", target.clone()), ("by", opt(by))],
        Node::Add { value, target, at } => {
            vec![("value", value.clone()), ("target", target.clone()), ("at", opt(at))]
        }
        Node::Remove { value, target } => vec![("value", value.clone()), ("target", target.clone())],
        Node::Show { thing } | Node::Hide { thing } | Node::Focus { thing } => vec![("thing", thing.clone())],
        Node::Scroll { thing, to, animated } => {
            vec![("thing", thing.clone()), ("to", to.clone()), ("animated", Value::Boolean(*animated))]
        }
        Node::Navigate { screen, arguments, replace, back } => vec![
            ("screen", screen.as_ref().map_or(Value::None, name_or_hole)),
            ("arguments", opt(arguments)),
            ("replace", Value::Boolean(*replace)),
            ("back", Value::Boolean(*back)),
        ],
        Node::Open { url, target, arguments } => {
            vec![("url", Value::Boolean(*url)), ("target", target.clone()), ("arguments", opt(arguments))]
        }
        Node::Copy { value } => vec![("value", value.clone())],
        Node::Invoke { target, arguments } => {
            vec![("target", name_or_hole(target)), ("arguments", map(arguments))]
        }
        Node::Cancel { handle } => vec![("handle", handle.clone())],
        Node::Reload { source } => vec![("source", name_or_hole(source))],
        Node::Emit { event, payload } => vec![("event", name_or_hole(event)), ("payload", opt(payload))],
        Node::Undo { state } | Node::Redo { state } => vec![("state", name_or_hole(state))],
        Node::If { test, then, otherwise } => {
            vec![("test", test.clone()), ("then", then.clone()), ("else", opt(otherwise))]
        }
        Node::Each { source, item, index, body } => vec![
            ("source", source.clone()),
            ("item", text(item)),
            ("index", opt_text(index)),
            ("body", body.clone()),
        ],
        Node::Timer { delay, body, .. } => vec![("delay", delay.clone()), ("body", body.clone())],
        Node::Declarations { entries } => {
            let entries = entries
                .iter()
                .map(|e| {
                    record(vec![
                        ("name", text(&e.name)),
                        ("type", opt(&e.ty)),
                        ("value", opt(&e.value)),
                        ("key", opt_text(&e.key)),
                    ])
                })
                .collect();
            vec![("entries", Value::list(entries))]
        }
        Node::EventDeclarations { entries } => {
            let entries = entries
                .iter()
                .map(|e| record(vec![("name", text(&e.name)), ("payload", opt(&e.payload))]))
                .collect();
            vec![("entries", Value::list(entries))]
        }
        Node::Repeat { source, item, index, key } => vec![
            ("source", source.clone()),
            ("item", opt_text(item)),
            ("index", opt_text(index)),
            ("key", opt(key)),
        ],
        Node::TBuiltin { name, args } => vec![("name", text(name)), ("args", list(args))],
        Node::TNamed { package, name } => vec![("package", opt_text(package)), ("name", text(name))],
        Node::TSymbol { name } => vec![("name", text(name))],
        Node::TRecord { fields } => {
            let fields =
                fields.iter().map(|(k, v)| record(vec![("name", text(k)), ("type", v.clone())])).collect();
            vec![("fields", Value::list(fields))]
        }
        Node::TUnion { members } => vec![("members", list(members))],
        Node::TOptional { ty } | Node::TBind { ty } => vec![("type", ty.clone())],
    }
}

/// The node's map: `op`, then its fields.
pub fn to_record(node: &Node) -> Record {
    let mut out = Record::new();
    out.insert(Rc::from("op"), Value::text(node.op()));
    for (name, value) in fields(node) {
        out.insert(Rc::from(name), value);
    }
    out
}

struct Fields<'a>(&'a Record);

impl Fields<'_> {
    fn value(&self, name: &str) -> Option<Value> {
        Some(self.0.get(name)?.clone())
    }

    fn opt(&self, name: &str) -> Option<Option<Value>> {
        Some(match self.0.get(name) {
            None | Some(Value::None) => None,
            Some(value) => Some(value.clone()),
        })
    }

    fn text(&self, name: &str) -> Option<Rc<str>> {
        match self.0.get(name)? {
            Value::Text(t) => Some(t.clone()),
            _ => None,
        }
    }

    fn opt_text(&self, name: &str) -> Option<Option<Rc<str>>> {
        match self.0.get(name) {
            None | Some(Value::None) => Some(None),
            Some(Value::Text(t)) => Some(Some(t.clone())),
            Some(_) => None,
        }
    }

    fn flag(&self, name: &str) -> Option<bool> {
        match self.0.get(name)? {
            Value::Boolean(b) => Some(*b),
            _ => None,
        }
    }

    fn list(&self, name: &str) -> Option<Vec<Value>> {
        match self.0.get(name)? {
            Value::List(items) => Some(items.to_vec()),
            _ => None,
        }
    }

    fn texts(&self, name: &str) -> Option<Vec<Rc<str>>> {
        self.list(name)?
            .into_iter()
            .map(|v| match v {
                Value::Text(t) => Some(t),
                _ => None,
            })
            .collect()
    }

    fn map(&self, name: &str) -> Option<Vec<(Rc<str>, Value)>> {
        match self.0.get(name)? {
            Value::Record(record) => Some(record.entries().to_vec()),
            _ => None,
        }
    }

    fn name_or_hole(&self, name: &str) -> Option<NameOrHole> {
        match self.0.get(name)? {
            Value::Text(t) => Some(NameOrHole::Name(t.clone())),
            Value::Expr(node) if matches!(**node, Node::Hole) => Some(NameOrHole::Hole),
            _ => None,
        }
    }

    /// A list of records, each read by `f`.
    fn records<T>(&self, name: &str, f: impl Fn(Fields<'_>) -> Option<T>) -> Option<Vec<T>> {
        self.list(name)?
            .iter()
            .map(|item| match item {
                Value::Record(record) => f(Fields(record)),
                _ => None,
            })
            .collect()
    }
}

/// Rebuilds a node from its map; `None` when the op is unknown or a field
/// does not have its op-table shape.
pub fn from_record(record: &Record) -> Option<Node> {
    let op = match record.get("op")? {
        Value::Text(op) => op.clone(),
        _ => return None,
    };
    let f = Fields(record);
    Some(match &*op {
        "var" => Node::Var { name: f.text("name")? },
        "thing" => Node::Thing { name: f.text("name")?, keys: f.list("keys")? },
        "thing-id" => Node::ThingId { id: f.value("id")? },
        "self" => Node::SelfRef,
        "parent" => Node::Parent,
        "event" => Node::Event,
        "wild" => Node::Wild,
        "hole" => Node::Hole,
        "variable" => Node::Variable { collection: f.text("collection")?, entry: f.text("entry")? },
        "qualified" => Node::Qualified { package: f.text("package")?, name: f.text("name")? },
        "call" => Node::Call { function: f.text("fn")?, args: f.list("args")? },
        "member-call" => Node::MemberCall { member: f.text("member")?, args: f.map("args")? },
        "member" => Node::Member { target: f.value("target")?, name: f.text("name")? },
        "state-of" => Node::StateOf { target: f.value("target")?, name: f.text("name")? },
        "apply" => Node::Apply { target: f.value("target")?, args: f.list("args")? },
        "index" => Node::Index { target: f.value("target")?, index: f.value("index")? },
        "select" => Node::Select {
            target: f.value("target")?,
            field: f.text("field")?,
            value: f.value("value")?,
            tree: f.flag("tree")?,
        },
        "unary" => Node::Unary {
            operator: match &*f.text("operator")? {
                "-" => UnaryOp::Minus,
                "not" => UnaryOp::Not,
                _ => return None,
            },
            operand: f.value("operand")?,
        },
        "binary" => Node::Binary {
            operator: binary_op(&f.text("operator")?)?,
            left: f.value("left")?,
            right: f.value("right")?,
        },
        "cond" => Node::Cond { test: f.value("test")?, then: f.value("then")?, otherwise: f.value("else")? },
        "match" => {
            let subject = match f.value("form")? {
                Value::Symbol(form) => match &*form {
                    "subject" => MatchSubject::Subject(f.value("subject")?),
                    "tuple" => MatchSubject::Tuple(f.list("subject")?),
                    "guard" => MatchSubject::Guard,
                    _ => return None,
                },
                _ => return None,
            };
            let arms = f.records("arms", |a| {
                Some(MatchArm { pattern: a.value("pattern")?, value: a.value("value")? })
            })?;
            Node::Match { subject, arms }
        }
        "list" => Node::List { items: f.list("items")? },
        "tuple" => Node::Tuple { items: f.list("items")? },
        "record" => {
            Node::Record { entries: f.records("entries", |e| Some((e.text("key")?, e.value("value")?)))? }
        }
        "text" => Node::Text { parts: f.list("parts")? },
        "lambda" => Node::Lambda { params: f.texts("params")?, body: f.value("body")? },
        "alt" => Node::Alt { options: f.list("options")? },
        "type-test" => Node::TypeTest { ty: f.value("type")? },
        "set" => Node::Set { target: f.value("target")?, value: f.value("value")? },
        "let" => Node::Let { name: f.text("name")?, value: f.value("value")? },
        "toggle" => Node::Toggle { target: f.value("target")?, item: f.opt("item")? },
        "increment" => Node::Increment { target: f.value("target")?, by: f.opt("by")? },
        "add" => Node::Add { value: f.value("value")?, target: f.value("target")?, at: f.opt("at")? },
        "remove" => Node::Remove { value: f.value("value")?, target: f.value("target")? },
        "show" => Node::Show { thing: f.value("thing")? },
        "hide" => Node::Hide { thing: f.value("thing")? },
        "focus" => Node::Focus { thing: f.value("thing")? },
        "scroll" => {
            Node::Scroll { thing: f.value("thing")?, to: f.value("to")?, animated: f.flag("animated")? }
        }
        "navigate" => Node::Navigate {
            screen: match record.get("screen") {
                None | Some(Value::None) => None,
                Some(_) => Some(f.name_or_hole("screen")?),
            },
            arguments: f.opt("arguments")?,
            replace: f.flag("replace")?,
            back: f.flag("back")?,
        },
        "open" => {
            Node::Open { url: f.flag("url")?, target: f.value("target")?, arguments: f.opt("arguments")? }
        }
        "copy" => Node::Copy { value: f.value("value")? },
        "invoke" => Node::Invoke { target: f.name_or_hole("target")?, arguments: f.map("arguments")? },
        "cancel" => Node::Cancel { handle: f.value("handle")? },
        "reload" => Node::Reload { source: f.name_or_hole("source")? },
        "emit" => Node::Emit { event: f.name_or_hole("event")?, payload: f.opt("payload")? },
        "undo" => Node::Undo { state: f.name_or_hole("state")? },
        "redo" => Node::Redo { state: f.name_or_hole("state")? },
        "if" => Node::If { test: f.value("test")?, then: f.value("then")?, otherwise: f.opt("else")? },
        "each" => Node::Each {
            source: f.value("source")?,
            item: f.text("item")?,
            index: f.opt_text("index")?,
            body: f.value("body")?,
        },
        "after" | "every" | "debounce" | "throttle" => Node::Timer {
            op: match &*op {
                "after" => TimerOp::After,
                "every" => TimerOp::Every,
                "debounce" => TimerOp::Debounce,
                _ => TimerOp::Throttle,
            },
            delay: f.value("delay")?,
            body: f.value("body")?,
        },
        "declarations" => Node::Declarations {
            entries: f.records("entries", |e| {
                Some(DeclEntry {
                    name: e.text("name")?,
                    ty: e.opt("type")?,
                    value: e.opt("value")?,
                    key: e.opt_text("key")?,
                })
            })?,
        },
        "event-declarations" => Node::EventDeclarations {
            entries: f.records("entries", |e| {
                Some(EventDecl { name: e.text("name")?, payload: e.opt("payload")? })
            })?,
        },
        "repeat" => Node::Repeat {
            source: f.value("source")?,
            item: f.opt_text("item")?,
            index: f.opt_text("index")?,
            key: f.opt("key")?,
        },
        "t-builtin" => Node::TBuiltin { name: f.text("name")?, args: f.list("args")? },
        "t-named" => Node::TNamed { package: f.opt_text("package")?, name: f.text("name")? },
        "t-symbol" => Node::TSymbol { name: f.text("name")? },
        "t-record" => {
            Node::TRecord { fields: f.records("fields", |e| Some((e.text("name")?, e.value("type")?)))? }
        }
        "t-union" => Node::TUnion { members: f.list("members")? },
        "t-optional" => Node::TOptional { ty: f.value("type")? },
        "t-bind" => Node::TBind { ty: f.value("type")? },
        _ => return None,
    })
}

fn binary_op(text: &str) -> Option<BinaryOp> {
    Some(match text {
        "+" => BinaryOp::Add,
        "-" => BinaryOp::Sub,
        "*" => BinaryOp::Mul,
        "/" => BinaryOp::Div,
        "==" => BinaryOp::Eq,
        "!=" => BinaryOp::Ne,
        "<" => BinaryOp::Lt,
        "<=" => BinaryOp::Le,
        ">" => BinaryOp::Gt,
        ">=" => BinaryOp::Ge,
        "in" => BinaryOp::In,
        "not in" => BinaryOp::NotIn,
        "and" => BinaryOp::And,
        "or" => BinaryOp::Or,
        "??" => BinaryOp::Coalesce,
        _ => return None,
    })
}
