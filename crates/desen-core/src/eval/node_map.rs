//! An `expr` node as its field map (spec 08 §2.3–§2.6): `op` first, then
//! the op table's fields in table order. `get` and `put` read and write
//! these fields (05 §15.8), `expr(op, fields)` builds a node from them
//! (05 §15.9), and persistence encodes a node as this map (04 §3.5).
//!
//! Encoding: `op`, names, the unary and binary `operator`, `record` keys and
//! `lambda` params are texts; `match.form` is a symbol (`subject`, `tuple`,
//! `guard`); a name that may be a hole holds the hole node; absent optional
//! fields are `none`; ordered argument maps are maps in written order.

use std::rc::Rc;

use crate::syntax::node::{
    BinaryOp, DeclEntry, EventDecl, MatchArm, MatchSubject, NameOrHole, Node, TimerOp, UnaryOp, expr,
};
use crate::value::{Record, Value};

fn text(name: &Rc<str>) -> Value {
    Value::Text(name.clone())
}

fn opt_text(name: &Option<Rc<str>>) -> Value {
    name.as_ref().map_or(Value::None, text)
}

fn opt(value: &Option<Value>) -> Value {
    value.clone().unwrap_or(Value::None)
}

fn list(items: &[Value]) -> Value {
    Value::list(items.to_vec())
}

fn name_or_hole(name: &NameOrHole) -> Value {
    match name {
        NameOrHole::Name(name) => text(name),
        NameOrHole::Hole => expr(Node::Hole),
    }
}

fn ordered_map(entries: &[(Rc<str>, Value)]) -> Value {
    Value::record(entries.iter().cloned().collect())
}

fn entry(fields: &[(&str, Value)]) -> Value {
    Value::record(fields.iter().map(|(k, v)| (Rc::from(*k), v.clone())).collect())
}

fn unary_text(op: UnaryOp) -> &'static str {
    match op {
        UnaryOp::Minus => "-",
        UnaryOp::Not => "not",
    }
}

const BINARY_OPS: [BinaryOp; 15] = [
    BinaryOp::Add,
    BinaryOp::Sub,
    BinaryOp::Mul,
    BinaryOp::Div,
    BinaryOp::Eq,
    BinaryOp::Ne,
    BinaryOp::Lt,
    BinaryOp::Le,
    BinaryOp::Gt,
    BinaryOp::Ge,
    BinaryOp::In,
    BinaryOp::NotIn,
    BinaryOp::And,
    BinaryOp::Or,
    BinaryOp::Coalesce,
];

/// The field map of a node: `op` and then its fields in table order.
pub fn node_fields(node: &Node) -> Record {
    let mut fields: Vec<(&str, Value)> = Vec::new();
    match node {
        Node::Var { name } => fields.push(("name", text(name))),
        Node::Thing { name, keys } => fields.extend([("name", text(name)), ("keys", list(keys))]),
        Node::ThingId { id } => fields.push(("id", id.clone())),
        Node::SelfRef | Node::Parent | Node::Event | Node::Wild | Node::Hole => {}
        Node::Variable { collection, entry } => {
            fields.extend([("collection", text(collection)), ("entry", text(entry))])
        }
        Node::VariablePart { variable, path } => {
            fields.extend([("variable", variable.clone()), ("path", path.clone())])
        }
        Node::Qualified { package, name } => {
            fields.extend([("package", text(package)), ("name", text(name))])
        }
        Node::Call { function, args } => fields.extend([("fn", text(function)), ("args", list(args))]),
        Node::MemberCall { member, args } => {
            fields.extend([("member", text(member)), ("args", ordered_map(args))])
        }
        Node::Member { target, name } | Node::StateOf { target, name } => {
            fields.extend([("target", target.clone()), ("name", text(name))])
        }
        Node::Apply { target, args } => fields.extend([("target", target.clone()), ("args", list(args))]),
        Node::Index { target, index } => {
            fields.extend([("target", target.clone()), ("index", index.clone())])
        }
        Node::Select { target, field, value, tree } => fields.extend([
            ("target", target.clone()),
            ("field", text(field)),
            ("value", value.clone()),
            ("tree", Value::Boolean(*tree)),
        ]),
        Node::Unary { operator, operand } => {
            fields.extend([("operator", Value::text(unary_text(*operator))), ("operand", operand.clone())])
        }
        Node::Binary { operator, left, right } => fields.extend([
            ("operator", Value::text(operator.text())),
            ("left", left.clone()),
            ("right", right.clone()),
        ]),
        Node::Cond { test, then, otherwise } => {
            fields.extend([("test", test.clone()), ("then", then.clone()), ("else", otherwise.clone())])
        }
        Node::Match { subject, arms } => {
            let (form, subject) = match subject {
                MatchSubject::Subject(value) => ("subject", value.clone()),
                MatchSubject::Tuple(items) => ("tuple", list(items)),
                MatchSubject::Guard => ("guard", Value::None),
            };
            let arms = arms
                .iter()
                .map(|arm| entry(&[("pattern", arm.pattern.clone()), ("value", arm.value.clone())]))
                .collect();
            fields.extend([("form", Value::symbol(form)), ("subject", subject), ("arms", Value::list(arms))]);
        }
        Node::List { items } => fields.push(("items", list(items))),
        Node::Record { entries } => {
            let entries =
                entries.iter().map(|(k, v)| entry(&[("key", text(k)), ("value", v.clone())])).collect();
            fields.push(("entries", Value::list(entries)));
        }
        Node::Text { parts } => fields.push(("parts", list(parts))),
        Node::Lambda { params, body } => fields
            .extend([("params", Value::list(params.iter().map(text).collect())), ("body", body.clone())]),
        Node::Alt { options } => fields.push(("options", list(options))),
        Node::Tuple { items } => fields.push(("items", list(items))),
        Node::TypeTest { ty } => fields.push(("type", ty.clone())),
        Node::Set { target, value } => fields.extend([("target", target.clone()), ("value", value.clone())]),
        Node::Let { name, value } => fields.extend([("name", text(name)), ("value", value.clone())]),
        Node::Toggle { target, item } => fields.extend([("target", target.clone()), ("item", opt(item))]),
        Node::Increment { target, by } => fields.extend([("target", target.clone()), ("by", opt(by))]),
        Node::Add { value, target, at } => {
            fields.extend([("value", value.clone()), ("target", target.clone()), ("at", opt(at))])
        }
        Node::Remove { value, target } => {
            fields.extend([("value", value.clone()), ("target", target.clone())])
        }
        Node::Show { thing } | Node::Hide { thing } | Node::Focus { thing } => {
            fields.push(("thing", thing.clone()))
        }
        Node::Scroll { thing, to, animated } => fields.extend([
            ("thing", thing.clone()),
            ("to", to.clone()),
            ("animated", Value::Boolean(*animated)),
        ]),
        Node::Navigate { screen, arguments, replace, back } => fields.extend([
            ("screen", screen.as_ref().map_or(Value::None, name_or_hole)),
            ("arguments", opt(arguments)),
            ("replace", Value::Boolean(*replace)),
            ("back", Value::Boolean(*back)),
        ]),
        Node::Open { url, target, arguments } => fields.extend([
            ("url", Value::Boolean(*url)),
            ("target", target.clone()),
            ("arguments", opt(arguments)),
        ]),
        Node::Copy { value } => fields.push(("value", value.clone())),
        Node::Invoke { target, arguments } => {
            fields.extend([("target", name_or_hole(target)), ("arguments", ordered_map(arguments))])
        }
        Node::Cancel { handle } => fields.push(("handle", handle.clone())),
        Node::Reload { source } => fields.push(("source", name_or_hole(source))),
        Node::Emit { event, payload } => {
            fields.extend([("event", name_or_hole(event)), ("payload", opt(payload))])
        }
        Node::Undo { state } | Node::Redo { state } | Node::ClearHistory { state } => {
            fields.push(("state", name_or_hole(state)))
        }
        Node::GroupHistory { state, key } => {
            fields.extend([("state", name_or_hole(state)), ("key", key.clone())])
        }
        Node::If { test, then, otherwise } => {
            fields.extend([("test", test.clone()), ("then", then.clone()), ("else", opt(otherwise))])
        }
        Node::Each { source, item, index, body } => fields.extend([
            ("source", source.clone()),
            ("item", text(item)),
            ("index", opt_text(index)),
            ("body", body.clone()),
        ]),
        Node::Timer { delay, body, .. } => fields.extend([("delay", delay.clone()), ("body", body.clone())]),
        Node::Declarations { entries } => {
            let entries = entries
                .iter()
                .map(|e| {
                    entry(&[
                        ("name", text(&e.name)),
                        ("type", opt(&e.ty)),
                        ("value", opt(&e.value)),
                        ("key", opt_text(&e.key)),
                        ("range", opt_text(&e.range)),
                    ])
                })
                .collect();
            fields.push(("entries", Value::list(entries)));
        }
        Node::EventDeclarations { entries } => {
            let entries = entries
                .iter()
                .map(|e| entry(&[("name", text(&e.name)), ("payload", opt(&e.payload))]))
                .collect();
            fields.push(("entries", Value::list(entries)));
        }
        Node::Repeat { source, item, index, key } => fields.extend([
            ("source", source.clone()),
            ("item", opt_text(item)),
            ("index", opt_text(index)),
            ("key", opt(key)),
        ]),
        Node::TBuiltin { name, args } => fields.extend([("name", text(name)), ("args", list(args))]),
        Node::TNamed { package, name } => {
            fields.extend([("package", opt_text(package)), ("name", text(name))])
        }
        Node::TSymbol { name } => fields.push(("name", text(name))),
        Node::TToken { collection } => fields.push(("collection", text(collection))),
        Node::TRecord { fields: record_fields } => {
            let items =
                record_fields.iter().map(|(n, t)| entry(&[("name", text(n)), ("type", t.clone())])).collect();
            fields.push(("fields", Value::list(items)));
        }
        Node::TUnion { members } => fields.push(("members", list(members))),
        Node::TOptional { ty } | Node::TBind { ty } => fields.push(("type", ty.clone())),
    }
    let mut record = Record::new();
    record.insert(Rc::from("op"), Value::text(node.op()));
    for (name, value) in fields {
        record.insert(Rc::from(name), value);
    }
    record
}

/// Reads fields for one op, refusing unknown and missing ones.
struct Reader<'a> {
    op: &'a str,
    fields: &'a Record,
    used: Vec<&'static str>,
}

type Built<T> = Result<T, String>;

impl<'a> Reader<'a> {
    fn get(&mut self, name: &'static str) -> Option<&'a Value> {
        self.used.push(name);
        self.fields.get(name).filter(|v| !v.is_none())
    }

    fn any(&mut self, name: &'static str) -> Built<Value> {
        match self.fields.get(name) {
            Some(value) => {
                self.used.push(name);
                Ok(value.clone())
            }
            None => Err(format!("The `{}` node needs the field `{name}`.", self.op)),
        }
    }

    fn opt(&mut self, name: &'static str) -> Option<Value> {
        self.get(name).cloned()
    }

    fn name(&mut self, name: &'static str) -> Built<Rc<str>> {
        match self.get(name) {
            Some(Value::Text(text)) => Ok(text.clone()),
            _ => Err(format!("The field `{name}` of a `{}` node is a text.", self.op)),
        }
    }

    fn opt_name(&mut self, name: &'static str) -> Built<Option<Rc<str>>> {
        match self.get(name) {
            None => Ok(None),
            Some(Value::Text(text)) => Ok(Some(text.clone())),
            Some(_) => Err(format!("The field `{name}` of a `{}` node is a text.", self.op)),
        }
    }

    fn boolean(&mut self, name: &'static str) -> Built<bool> {
        match self.get(name) {
            Some(Value::Boolean(b)) => Ok(*b),
            _ => Err(format!("The field `{name}` of a `{}` node is a boolean.", self.op)),
        }
    }

    fn list(&mut self, name: &'static str) -> Built<Vec<Value>> {
        match self.get(name) {
            Some(Value::List(items)) => Ok(items.to_vec()),
            _ => Err(format!("The field `{name}` of a `{}` node is a list.", self.op)),
        }
    }

    fn map(&mut self, name: &'static str) -> Built<Vec<(Rc<str>, Value)>> {
        match self.get(name) {
            Some(Value::Record(map)) => Ok(map.entries().to_vec()),
            _ => Err(format!("The field `{name}` of a `{}` node is a map.", self.op)),
        }
    }

    fn name_or_hole(&mut self, name: &'static str) -> Built<NameOrHole> {
        match self.get(name) {
            Some(Value::Text(text)) => Ok(NameOrHole::Name(text.clone())),
            Some(Value::Expr(node)) if **node == Node::Hole => Ok(NameOrHole::Hole),
            _ => Err(format!("The field `{name}` of a `{}` node is a name or a hole.", self.op)),
        }
    }

    /// A list of records read with `f`.
    fn records<T>(&mut self, name: &'static str, f: impl Fn(&Record) -> Option<T>) -> Built<Vec<T>> {
        let op = self.op.to_string();
        self.list(name)?
            .iter()
            .map(|item| match item {
                Value::Record(record) => f(record),
                _ => None,
            })
            .collect::<Option<Vec<T>>>()
            .ok_or_else(|| format!("The field `{name}` of a `{op}` node has a malformed entry."))
    }

    fn finish(self, node: Node) -> Built<Node> {
        for (key, _) in self.fields.iter() {
            if &**key != "op" && !self.used.contains(&&**key) {
                return Err(format!("A `{}` node has no field `{key}`.", self.op));
            }
        }
        Ok(node)
    }
}

fn record_text(record: &Record, name: &str) -> Option<Rc<str>> {
    match record.get(name) {
        Some(Value::Text(text)) => Some(text.clone()),
        _ => None,
    }
}

fn record_opt(record: &Record, name: &str) -> Option<Value> {
    record.get(name).filter(|v| !v.is_none()).cloned()
}

/// Builds a node from its op and fields. The error says what does not fit
/// the op's row of the table; `expr()` reports it as R7005.
pub fn node_from_fields(op: &str, fields: &Record) -> Result<Node, String> {
    let mut r = Reader { op, fields, used: vec!["op"] };
    let node = match op {
        "var" => Node::Var { name: r.name("name")? },
        "thing" => Node::Thing { name: r.name("name")?, keys: r.list("keys")? },
        "thing-id" => Node::ThingId { id: r.any("id")? },
        "self" => Node::SelfRef,
        "parent" => Node::Parent,
        "event" => Node::Event,
        "variable" => Node::Variable { collection: r.name("collection")?, entry: r.name("entry")? },
        "variable-part" => {
            let variable = r.any("variable")?;
            let path = r.any("path")?;
            if !matches!(variable.as_node(), Some(Node::Variable { .. }))
                || !crate::syntax::node::variable_path(&path)
            {
                return Err("A token part needs a variable and a literal data path.".into());
            }
            Node::VariablePart { variable, path }
        }
        "qualified" => Node::Qualified { package: r.name("package")?, name: r.name("name")? },
        "call" => Node::Call { function: r.name("fn")?, args: r.list("args")? },
        "member-call" => Node::MemberCall { member: r.name("member")?, args: r.map("args")? },
        "member" => Node::Member { target: r.any("target")?, name: r.name("name")? },
        "state-of" => Node::StateOf { target: r.any("target")?, name: r.name("name")? },
        "apply" => Node::Apply { target: r.any("target")?, args: r.list("args")? },
        "index" => Node::Index { target: r.any("target")?, index: r.any("index")? },
        "select" => Node::Select {
            target: r.any("target")?,
            field: r.name("field")?,
            value: r.any("value")?,
            tree: r.boolean("tree")?,
        },
        "unary" => {
            let operator = match &*r.name("operator")? {
                "-" => UnaryOp::Minus,
                "not" => UnaryOp::Not,
                other => return Err(format!("`{other}` is not a unary operator.")),
            };
            Node::Unary { operator, operand: r.any("operand")? }
        }
        "binary" => {
            let written = r.name("operator")?;
            let operator = BINARY_OPS
                .iter()
                .copied()
                .find(|op| op.text() == &*written)
                .ok_or_else(|| format!("`{written}` is not a binary operator."))?;
            Node::Binary { operator, left: r.any("left")?, right: r.any("right")? }
        }
        "cond" => Node::Cond { test: r.any("test")?, then: r.any("then")?, otherwise: r.any("else")? },
        "match" => {
            let subject = match r.get("form") {
                Some(Value::Symbol(form)) if &**form == "subject" => MatchSubject::Subject(r.any("subject")?),
                Some(Value::Symbol(form)) if &**form == "tuple" => MatchSubject::Tuple(r.list("subject")?),
                Some(Value::Symbol(form)) if &**form == "guard" => {
                    r.opt("subject");
                    MatchSubject::Guard
                }
                _ => return Err("The `form` of a `match` node is `subject`, `tuple` or `guard`.".to_string()),
            };
            let arms = r.records("arms", |arm| {
                Some(MatchArm { pattern: arm.get("pattern")?.clone(), value: arm.get("value")?.clone() })
            })?;
            Node::Match { subject, arms }
        }
        "list" => Node::List { items: r.list("items")? },
        "record" => Node::Record {
            entries: r.records("entries", |e| Some((record_text(e, "key")?, e.get("value")?.clone())))?,
        },
        "text" => Node::Text { parts: r.list("parts")? },
        "lambda" => {
            let params = r
                .list("params")?
                .iter()
                .map(|p| match p {
                    Value::Text(name) => Some(name.clone()),
                    _ => None,
                })
                .collect::<Option<Vec<_>>>()
                .ok_or("The `params` of a `lambda` node are texts.")?;
            Node::Lambda { params, body: r.any("body")? }
        }
        "wild" => Node::Wild,
        "alt" => Node::Alt { options: r.list("options")? },
        "tuple" => Node::Tuple { items: r.list("items")? },
        "type-test" => Node::TypeTest { ty: r.any("type")? },
        "hole" => Node::Hole,
        "set" => Node::Set { target: r.any("target")?, value: r.any("value")? },
        "let" => Node::Let { name: r.name("name")?, value: r.any("value")? },
        "toggle" => Node::Toggle { target: r.any("target")?, item: r.opt("item") },
        "increment" => Node::Increment { target: r.any("target")?, by: r.opt("by") },
        "add" => Node::Add { value: r.any("value")?, target: r.any("target")?, at: r.opt("at") },
        "remove" => Node::Remove { value: r.any("value")?, target: r.any("target")? },
        "show" => Node::Show { thing: r.any("thing")? },
        "hide" => Node::Hide { thing: r.any("thing")? },
        "focus" => Node::Focus { thing: r.any("thing")? },
        "scroll" => {
            Node::Scroll { thing: r.any("thing")?, to: r.any("to")?, animated: r.boolean("animated")? }
        }
        "navigate" => {
            let screen = match r.get("screen") {
                None => None,
                Some(_) => Some(r.name_or_hole("screen")?),
            };
            Node::Navigate {
                screen,
                arguments: r.opt("arguments"),
                replace: r.boolean("replace")?,
                back: r.boolean("back")?,
            }
        }
        "open" => {
            Node::Open { url: r.boolean("url")?, target: r.any("target")?, arguments: r.opt("arguments") }
        }
        "copy" => Node::Copy { value: r.any("value")? },
        "invoke" => Node::Invoke { target: r.name_or_hole("target")?, arguments: r.map("arguments")? },
        "cancel" => Node::Cancel { handle: r.any("handle")? },
        "reload" => Node::Reload { source: r.name_or_hole("source")? },
        "emit" => Node::Emit { event: r.name_or_hole("event")?, payload: r.opt("payload") },
        "undo" => Node::Undo { state: r.name_or_hole("state")? },
        "redo" => Node::Redo { state: r.name_or_hole("state")? },
        "clear-history" => Node::ClearHistory { state: r.name_or_hole("state")? },
        "group-history" => Node::GroupHistory { state: r.name_or_hole("state")?, key: r.any("key")? },
        "if" => Node::If { test: r.any("test")?, then: r.any("then")?, otherwise: r.opt("else") },
        "each" => Node::Each {
            source: r.any("source")?,
            item: r.name("item")?,
            index: r.opt_name("index")?,
            body: r.any("body")?,
        },
        "after" | "every" | "debounce" | "throttle" => {
            let timer = match op {
                "after" => TimerOp::After,
                "every" => TimerOp::Every,
                "debounce" => TimerOp::Debounce,
                _ => TimerOp::Throttle,
            };
            Node::Timer { op: timer, delay: r.any("delay")?, body: r.any("body")? }
        }
        "declarations" => Node::Declarations {
            entries: r.records("entries", |e| {
                Some(DeclEntry {
                    name: record_text(e, "name")?,
                    ty: record_opt(e, "type"),
                    value: record_opt(e, "value"),
                    key: match e.get("key") {
                        None | Some(Value::None) => None,
                        Some(Value::Text(key)) => Some(key.clone()),
                        Some(_) => return None,
                    },
                    range: match e.get("range") {
                        None | Some(Value::None) => None,
                        Some(Value::Text(range)) => Some(range.clone()),
                        Some(_) => return None,
                    },
                })
            })?,
        },
        "event-declarations" => Node::EventDeclarations {
            entries: r.records("entries", |e| {
                Some(EventDecl { name: record_text(e, "name")?, payload: record_opt(e, "payload") })
            })?,
        },
        "repeat" => Node::Repeat {
            source: r.any("source")?,
            item: r.opt_name("item")?,
            index: r.opt_name("index")?,
            key: r.opt("key"),
        },
        "t-builtin" => Node::TBuiltin { name: r.name("name")?, args: r.list("args")? },
        "t-named" => Node::TNamed { package: r.opt_name("package")?, name: r.name("name")? },
        "t-symbol" => Node::TSymbol { name: r.name("name")? },
        "t-token" => Node::TToken { collection: r.name("collection")? },
        "t-record" => Node::TRecord {
            fields: r.records("fields", |f| Some((record_text(f, "name")?, f.get("type")?.clone())))?,
        },
        "t-union" => Node::TUnion { members: r.list("members")? },
        "t-optional" => Node::TOptional { ty: r.any("type")? },
        "t-bind" => Node::TBind { ty: r.any("type")? },
        other => return Err(format!("`{other}` is not a node op.")),
    };
    r.finish(node)
}
