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

/// A borrowed view of the same native field representation used by get/put
/// and persistence. Reading it does not materialize large field collections.
#[derive(Clone, Copy)]
pub(crate) enum FieldValue<'a> {
    Native(&'a Value),
    Text(&'a Rc<str>),
    StaticText(&'static str),
    Symbol(&'static str),
    Boolean(bool),
    None,
    Hole,
    List(FieldList<'a>),
    Map(FieldMap<'a>),
}

#[derive(Clone, Copy)]
pub(crate) enum FieldList<'a> {
    Values(&'a [Value]),
    Names(&'a [Rc<str>]),
    Arms(&'a [MatchArm]),
    Pairs(&'a [(Rc<str>, Value)], &'static str, &'static str),
    Declarations(&'a [DeclEntry]),
    Events(&'a [EventDecl]),
}

#[derive(Clone, Copy)]
pub(crate) enum FieldMap<'a> {
    Node(&'a Node),
    Pairs(&'a [(Rc<str>, Value)]),
    Arm(&'a MatchArm),
    Pair(&'a Rc<str>, &'a Value, &'static str, &'static str),
    Declaration(&'a DeclEntry),
    Event(&'a EventDecl),
}

fn field_opt(value: &Option<Value>) -> FieldValue<'_> {
    value.as_ref().map_or(FieldValue::None, FieldValue::Native)
}
fn field_text(value: &Option<Rc<str>>) -> FieldValue<'_> {
    value.as_ref().map_or(FieldValue::None, FieldValue::Text)
}
fn field_name(value: &NameOrHole) -> FieldValue<'_> {
    match value {
        NameOrHole::Name(name) => FieldValue::Text(name),
        NameOrHole::Hole => FieldValue::Hole,
    }
}

impl<'a> FieldList<'a> {
    pub(crate) fn entry_count(self) -> usize {
        match self {
            Self::Values(items) => items.len(),
            Self::Names(items) => items.len(),
            Self::Arms(items) => items.len(),
            Self::Pairs(items, ..) => items.len(),
            Self::Declarations(items) => items.len(),
            Self::Events(items) => items.len(),
        }
    }
    pub(crate) fn at(self, index: usize) -> FieldValue<'a> {
        match self {
            Self::Values(items) => FieldValue::Native(&items[index]),
            Self::Names(items) => FieldValue::Text(&items[index]),
            Self::Arms(items) => FieldValue::Map(FieldMap::Arm(&items[index])),
            Self::Pairs(items, key, value) => {
                FieldValue::Map(FieldMap::Pair(&items[index].0, &items[index].1, key, value))
            }
            Self::Declarations(items) => FieldValue::Map(FieldMap::Declaration(&items[index])),
            Self::Events(items) => FieldValue::Map(FieldMap::Event(&items[index])),
        }
    }
}

impl<'a> FieldMap<'a> {
    pub(crate) fn visit<E>(
        self,
        visit: &mut dyn FnMut(&str, FieldValue<'a>) -> Result<(), E>,
    ) -> Result<(), E> {
        use FieldValue::{Native as V, Text as T};
        match self {
            Self::Node(node) => visit_node_fields(node, visit),
            Self::Pairs(items) => {
                for (name, value) in items {
                    visit(name, V(value))?;
                }
                Ok(())
            }
            Self::Arm(arm) => {
                visit("pattern", V(&arm.pattern))?;
                visit("value", V(&arm.value))
            }
            Self::Pair(name, value, name_field, value_field) => {
                visit(name_field, T(name))?;
                visit(value_field, V(value))
            }
            Self::Declaration(entry) => {
                visit("name", T(&entry.name))?;
                visit("type", field_opt(&entry.ty))?;
                visit("value", field_opt(&entry.value))?;
                visit("key", field_text(&entry.key))?;
                visit("range", field_text(&entry.range))
            }
            Self::Event(event) => {
                visit("name", T(&event.name))?;
                visit("payload", field_opt(&event.payload))
            }
        }
    }
    pub(crate) fn entry_count(self) -> usize {
        if let Self::Pairs(items) = self {
            return items.len();
        }
        let mut count = 0;
        let never: Result<(), std::convert::Infallible> = self.visit(&mut |_, _| {
            count += 1;
            Ok(())
        });
        match never {
            Ok(()) => count,
            Err(never) => match never {},
        }
    }
    fn owned(self) -> Record {
        let mut record = Record::with_capacity(self.entry_count());
        let never: Result<(), std::convert::Infallible> = self.visit(&mut |name, value| {
            record.insert(Rc::from(name), value.owned());
            Ok(())
        });
        match never {
            Ok(()) => record,
            Err(never) => match never {},
        }
    }
}

impl FieldValue<'_> {
    fn owned(self) -> Value {
        match self {
            Self::Native(value) => value.clone(),
            Self::Text(text) => Value::Text(text.clone()),
            Self::StaticText(text) => Value::text(text),
            Self::Symbol(symbol) => Value::symbol(symbol),
            Self::Boolean(value) => Value::Boolean(value),
            Self::None => Value::None,
            Self::Hole => expr(Node::Hole),
            Self::Map(map) => Value::record(map.owned()),
            Self::List(list) => Value::list((0..list.entry_count()).map(|i| list.at(i).owned()).collect()),
        }
    }
}

/// The one canonical native field layout. Both the owned producer and bounded
/// validators use this visitor, including metadata and each real collection.
fn visit_node_fields<'a, E>(
    node: &'a Node,
    visit: &mut dyn FnMut(&str, FieldValue<'a>) -> Result<(), E>,
) -> Result<(), E> {
    use FieldValue::{Boolean as B, List as L, Map as M, Native as V, StaticText as S, Text as T};
    visit("op", S(node.op()))?;
    match node {
        Node::Var { name } => visit("name", T(name))?,
        Node::Thing { name, keys } => {
            visit("name", T(name))?;
            visit("keys", L(FieldList::Values(keys)))?;
        }
        Node::ThingId { id } => visit("id", V(id))?,
        Node::SelfRef | Node::Parent | Node::Event | Node::Wild | Node::Hole => {}
        Node::Variable { collection, entry } => {
            visit("collection", T(collection))?;
            visit("entry", T(entry))?;
        }
        Node::VariablePart { variable, path } => {
            visit("variable", V(variable))?;
            visit("path", V(path))?;
        }
        Node::Qualified { package, name } => {
            visit("package", T(package))?;
            visit("name", T(name))?;
        }
        Node::Call { function, args } => {
            visit("fn", T(function))?;
            visit("args", L(FieldList::Values(args)))?;
        }
        Node::MemberCall { member, args } => {
            visit("member", T(member))?;
            visit("args", M(FieldMap::Pairs(args)))?;
        }
        Node::Member { target, name } | Node::StateOf { target, name } => {
            visit("target", V(target))?;
            visit("name", T(name))?;
        }
        Node::Apply { target, args } => {
            visit("target", V(target))?;
            visit("args", L(FieldList::Values(args)))?;
        }
        Node::Index { target, index } => {
            visit("target", V(target))?;
            visit("index", V(index))?;
        }
        Node::Select { target, field, value, tree } => {
            visit("target", V(target))?;
            visit("field", T(field))?;
            visit("value", V(value))?;
            visit("tree", B(*tree))?;
        }
        Node::Unary { operator, operand } => {
            visit("operator", S(unary_text(*operator)))?;
            visit("operand", V(operand))?;
        }
        Node::Binary { operator, left, right } => {
            visit("operator", S(operator.text()))?;
            visit("left", V(left))?;
            visit("right", V(right))?;
        }
        Node::Cond { test, then, otherwise } => {
            visit("test", V(test))?;
            visit("then", V(then))?;
            visit("else", V(otherwise))?;
        }
        Node::Match { subject, arms } => {
            let (form, subject) = match subject {
                MatchSubject::Subject(value) => ("subject", V(value)),
                MatchSubject::Tuple(items) => ("tuple", L(FieldList::Values(items))),
                MatchSubject::Guard => ("guard", FieldValue::None),
            };
            visit("form", FieldValue::Symbol(form))?;
            visit("subject", subject)?;
            visit("arms", L(FieldList::Arms(arms)))?;
        }
        Node::List { items } | Node::Tuple { items } => visit("items", L(FieldList::Values(items)))?,
        Node::Record { entries } => visit("entries", L(FieldList::Pairs(entries, "key", "value")))?,
        Node::Text { parts } => visit("parts", L(FieldList::Values(parts)))?,
        Node::Lambda { params, body } => {
            visit("params", L(FieldList::Names(params)))?;
            visit("body", V(body))?;
        }
        Node::Alt { options } => visit("options", L(FieldList::Values(options)))?,
        Node::TypeTest { ty } => visit("type", V(ty))?,
        Node::Set { target, value } => {
            visit("target", V(target))?;
            visit("value", V(value))?;
        }
        Node::Let { name, value } => {
            visit("name", T(name))?;
            visit("value", V(value))?;
        }
        Node::Toggle { target, item } => {
            visit("target", V(target))?;
            visit("item", field_opt(item))?;
        }
        Node::Increment { target, by } => {
            visit("target", V(target))?;
            visit("by", field_opt(by))?;
        }
        Node::Add { value, target, at } => {
            visit("value", V(value))?;
            visit("target", V(target))?;
            visit("at", field_opt(at))?;
        }
        Node::Remove { value, target } => {
            visit("value", V(value))?;
            visit("target", V(target))?;
        }
        Node::Show { thing } | Node::Hide { thing } | Node::Focus { thing } => visit("thing", V(thing))?,
        Node::Scroll { thing, to, animated } => {
            visit("thing", V(thing))?;
            visit("to", V(to))?;
            visit("animated", B(*animated))?;
        }
        Node::Navigate { screen, arguments, replace, back } => {
            visit("screen", screen.as_ref().map_or(FieldValue::None, field_name))?;
            visit("arguments", field_opt(arguments))?;
            visit("replace", B(*replace))?;
            visit("back", B(*back))?;
        }
        Node::Open { url, target, arguments } => {
            visit("url", B(*url))?;
            visit("target", V(target))?;
            visit("arguments", field_opt(arguments))?;
        }
        Node::Copy { value } => visit("value", V(value))?,
        Node::Invoke { target, arguments } => {
            visit("target", field_name(target))?;
            visit("arguments", M(FieldMap::Pairs(arguments)))?;
        }
        Node::Cancel { handle } => visit("handle", V(handle))?,
        Node::Reload { source } => visit("source", field_name(source))?,
        Node::Emit { event, payload } => {
            visit("event", field_name(event))?;
            visit("payload", field_opt(payload))?;
        }
        Node::Undo { state } | Node::Redo { state } | Node::ClearHistory { state } => {
            visit("state", field_name(state))?
        }
        Node::GroupHistory { state, key } => {
            visit("state", field_name(state))?;
            visit("key", V(key))?;
        }
        Node::If { test, then, otherwise } => {
            visit("test", V(test))?;
            visit("then", V(then))?;
            visit("else", field_opt(otherwise))?;
        }
        Node::Each { source, item, index, body } => {
            visit("source", V(source))?;
            visit("item", T(item))?;
            visit("index", field_text(index))?;
            visit("body", V(body))?;
        }
        Node::Timer { delay, body, .. } => {
            visit("delay", V(delay))?;
            visit("body", V(body))?;
        }
        Node::Declarations { entries } => visit("entries", L(FieldList::Declarations(entries)))?,
        Node::EventDeclarations { entries } => visit("entries", L(FieldList::Events(entries)))?,
        Node::Repeat { source, item, index, key } => {
            visit("source", V(source))?;
            visit("item", field_text(item))?;
            visit("index", field_text(index))?;
            visit("key", field_opt(key))?;
        }
        Node::TBuiltin { name, args } => {
            visit("name", T(name))?;
            visit("args", L(FieldList::Values(args)))?;
        }
        Node::TNamed { package, name } => {
            visit("package", field_text(package))?;
            visit("name", T(name))?;
        }
        Node::TSymbol { name } => visit("name", T(name))?,
        Node::TToken { collection } => visit("collection", T(collection))?,
        Node::TRecord { fields } => visit("fields", L(FieldList::Pairs(fields, "name", "type")))?,
        Node::TUnion { members } => visit("members", L(FieldList::Values(members)))?,
        Node::TOptional { ty } | Node::TBind { ty } => visit("type", V(ty))?,
    }
    Ok(())
}

/// The field map of a node: `op` and then its fields in table order.
pub fn node_fields(node: &Node) -> Record {
    FieldMap::Node(node).owned()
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
