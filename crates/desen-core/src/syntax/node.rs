//! `expr` document nodes: the op table of spec 08 §2.3–§2.6.
//!
//! A field typed `any` in the spec is a `Value`: a plain value or another
//! node. Stored names never carry `$` (08 §2.1).

use std::rc::Rc;

use crate::value::Value;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnaryOp {
    Minus,
    Not,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BinaryOp {
    Add,
    Sub,
    Mul,
    Div,
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    In,
    NotIn,
    And,
    Or,
    Coalesce,
}

impl BinaryOp {
    pub fn text(self) -> &'static str {
        match self {
            BinaryOp::Add => "+",
            BinaryOp::Sub => "-",
            BinaryOp::Mul => "*",
            BinaryOp::Div => "/",
            BinaryOp::Eq => "==",
            BinaryOp::Ne => "!=",
            BinaryOp::Lt => "<",
            BinaryOp::Le => "<=",
            BinaryOp::Gt => ">",
            BinaryOp::Ge => ">=",
            BinaryOp::In => "in",
            BinaryOp::NotIn => "not in",
            BinaryOp::And => "and",
            BinaryOp::Or => "or",
            BinaryOp::Coalesce => "??",
        }
    }

    pub fn is_comparison(self) -> bool {
        matches!(
            self,
            BinaryOp::Eq
                | BinaryOp::Ne
                | BinaryOp::Lt
                | BinaryOp::Le
                | BinaryOp::Gt
                | BinaryOp::Ge
                | BinaryOp::In
                | BinaryOp::NotIn
        )
    }
}

/// The three forms of `match` (08 §2.3 item 1).
#[derive(Debug, Clone, PartialEq)]
pub enum MatchSubject {
    /// `match s { … }`.
    Subject(Value),
    /// `match (a, b) { … }`.
    Tuple(Vec<Value>),
    /// `match { … }`.
    Guard,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MatchArm {
    /// A pattern, or in a guard match an expression or `wild`.
    pub pattern: Value,
    pub value: Value,
}

/// A name written in an action, or a hole `?` where the grammar allows one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameOrHole {
    Name(Rc<str>),
    Hole,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimerOp {
    After,
    Every,
    Debounce,
    Throttle,
}

impl TimerOp {
    pub fn text(self) -> &'static str {
        match self {
            TimerOp::After => "after",
            TimerOp::Every => "every",
            TimerOp::Debounce => "debounce",
            TimerOp::Throttle => "throttle",
        }
    }
}

/// An entry of a `declarations` node: `$name: type = value key "key"`.
#[derive(Debug, Clone, PartialEq)]
pub struct DeclEntry {
    pub name: Rc<str>,
    pub ty: Option<Value>,
    /// A parameter's `range "R"` (04 §1.2), in schema/00 §13.1 notation.
    pub range: Option<Rc<str>>,
    pub value: Option<Value>,
    pub key: Option<Rc<str>>,
}

/// An entry of an `event-declarations` node: `name` or `name: Payload`.
#[derive(Debug, Clone, PartialEq)]
pub struct EventDecl {
    pub name: Rc<str>,
    pub payload: Option<Value>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    // Expressions (08 §2.3).
    Var {
        name: Rc<str>,
    },
    Thing {
        name: Rc<str>,
        keys: Vec<Value>,
    },
    ThingId {
        id: Value,
    },
    SelfRef,
    Parent,
    Event,
    Variable {
        collection: Rc<str>,
        entry: Rc<str>,
    },
    VariablePart {
        variable: Value,
        path: Value,
    },
    Qualified {
        package: Rc<str>,
        name: Rc<str>,
    },
    Call {
        function: Rc<str>,
        args: Vec<Value>,
    },
    MemberCall {
        member: Rc<str>,
        args: Vec<(Rc<str>, Value)>,
    },
    Member {
        target: Value,
        name: Rc<str>,
    },
    StateOf {
        target: Value,
        name: Rc<str>,
    },
    Apply {
        target: Value,
        args: Vec<Value>,
    },
    Index {
        target: Value,
        index: Value,
    },
    Select {
        target: Value,
        field: Rc<str>,
        value: Value,
        tree: bool,
    },
    Unary {
        operator: UnaryOp,
        operand: Value,
    },
    Binary {
        operator: BinaryOp,
        left: Value,
        right: Value,
    },
    Cond {
        test: Value,
        then: Value,
        otherwise: Value,
    },
    Match {
        subject: MatchSubject,
        arms: Vec<MatchArm>,
    },
    List {
        items: Vec<Value>,
    },
    Record {
        entries: Vec<(Rc<str>, Value)>,
    },
    Text {
        parts: Vec<Value>,
    },
    Lambda {
        params: Vec<Rc<str>>,
        body: Value,
    },
    Wild,
    Alt {
        options: Vec<Value>,
    },
    Tuple {
        items: Vec<Value>,
    },
    TypeTest {
        ty: Value,
    },
    Hole,

    // Actions (08 §2.4).
    Set {
        target: Value,
        value: Value,
    },
    Let {
        name: Rc<str>,
        value: Value,
    },
    Toggle {
        target: Value,
        item: Option<Value>,
    },
    Increment {
        target: Value,
        by: Option<Value>,
    },
    Add {
        value: Value,
        target: Value,
        at: Option<Value>,
    },
    Remove {
        value: Value,
        target: Value,
    },
    Show {
        thing: Value,
    },
    Hide {
        thing: Value,
    },
    /// `focus none` keeps a plain `none` in `thing`.
    Focus {
        thing: Value,
    },
    Scroll {
        thing: Value,
        to: Value,
        animated: bool,
    },
    Navigate {
        screen: Option<NameOrHole>,
        arguments: Option<Value>,
        replace: bool,
        back: bool,
    },
    /// With `url` the target is an expression; otherwise it is the screen
    /// name as text, or a hole.
    Open {
        url: bool,
        target: Value,
        arguments: Option<Value>,
    },
    Copy {
        value: Value,
    },
    /// The target is a member name or a `system.*` path, as text.
    Invoke {
        target: NameOrHole,
        arguments: Vec<(Rc<str>, Value)>,
    },
    Cancel {
        handle: Value,
    },
    Reload {
        source: NameOrHole,
    },
    Emit {
        event: NameOrHole,
        payload: Option<Value>,
    },
    Undo {
        state: NameOrHole,
    },
    Redo {
        state: NameOrHole,
    },
    ClearHistory {
        state: NameOrHole,
    },
    /// `group-history $s by k`: the task's step joins the group keyed `k`
    /// (04 §4.3 item 5).
    GroupHistory {
        state: NameOrHole,
        key: Value,
    },
    If {
        test: Value,
        then: Value,
        otherwise: Option<Value>,
    },
    Each {
        source: Value,
        item: Rc<str>,
        index: Option<Rc<str>>,
        body: Value,
    },
    Timer {
        op: TimerOp,
        delay: Value,
        body: Value,
    },

    // Declaration, event list and repeat nodes (08 §2.5).
    Declarations {
        entries: Vec<DeclEntry>,
    },
    EventDeclarations {
        entries: Vec<EventDecl>,
    },
    Repeat {
        source: Value,
        item: Option<Rc<str>>,
        index: Option<Rc<str>>,
        key: Option<Value>,
    },

    // Types (08 §2.6).
    TBuiltin {
        name: Rc<str>,
        args: Vec<Value>,
    },
    TNamed {
        package: Option<Rc<str>>,
        name: Rc<str>,
    },
    TSymbol {
        name: Rc<str>,
    },
    /// `var(c)`: the type of the tokens of the collection `c` (05 §3.1).
    TToken {
        collection: Rc<str>,
    },
    TRecord {
        fields: Vec<(Rc<str>, Value)>,
    },
    TUnion {
        members: Vec<Value>,
    },
    TOptional {
        ty: Value,
    },
    TBind {
        ty: Value,
    },
}

impl Node {
    /// The node's `op` in the document encoding (08 §2).
    pub fn op(&self) -> &'static str {
        match self {
            Node::Var { .. } => "var",
            Node::Thing { .. } => "thing",
            Node::ThingId { .. } => "thing-id",
            Node::SelfRef => "self",
            Node::Parent => "parent",
            Node::Event => "event",
            Node::Variable { .. } => "variable",
            Node::VariablePart { .. } => "variable-part",
            Node::Qualified { .. } => "qualified",
            Node::Call { .. } => "call",
            Node::MemberCall { .. } => "member-call",
            Node::Member { .. } => "member",
            Node::StateOf { .. } => "state-of",
            Node::Apply { .. } => "apply",
            Node::Index { .. } => "index",
            Node::Select { .. } => "select",
            Node::Unary { .. } => "unary",
            Node::Binary { .. } => "binary",
            Node::Cond { .. } => "cond",
            Node::Match { .. } => "match",
            Node::List { .. } => "list",
            Node::Record { .. } => "record",
            Node::Text { .. } => "text",
            Node::Lambda { .. } => "lambda",
            Node::Wild => "wild",
            Node::Alt { .. } => "alt",
            Node::Tuple { .. } => "tuple",
            Node::TypeTest { .. } => "type-test",
            Node::Hole => "hole",
            Node::Set { .. } => "set",
            Node::Let { .. } => "let",
            Node::Toggle { .. } => "toggle",
            Node::Increment { .. } => "increment",
            Node::Add { .. } => "add",
            Node::Remove { .. } => "remove",
            Node::Show { .. } => "show",
            Node::Hide { .. } => "hide",
            Node::Focus { .. } => "focus",
            Node::Scroll { .. } => "scroll",
            Node::Navigate { .. } => "navigate",
            Node::Open { .. } => "open",
            Node::Copy { .. } => "copy",
            Node::Invoke { .. } => "invoke",
            Node::Cancel { .. } => "cancel",
            Node::Reload { .. } => "reload",
            Node::Emit { .. } => "emit",
            Node::Undo { .. } => "undo",
            Node::Redo { .. } => "redo",
            Node::ClearHistory { .. } => "clear-history",
            Node::GroupHistory { .. } => "group-history",
            Node::If { .. } => "if",
            Node::Each { .. } => "each",
            Node::Timer { op, .. } => op.text(),
            Node::Declarations { .. } => "declarations",
            Node::EventDeclarations { .. } => "event-declarations",
            Node::Repeat { .. } => "repeat",
            Node::TBuiltin { .. } => "t-builtin",
            Node::TNamed { .. } => "t-named",
            Node::TSymbol { .. } => "t-symbol",
            Node::TToken { .. } => "t-token",
            Node::TRecord { .. } => "t-record",
            Node::TUnion { .. } => "t-union",
            Node::TOptional { .. } => "t-optional",
            Node::TBind { .. } => "t-bind",
        }
    }

    /// True for the action ops of 08 §2.4.
    pub fn is_action(&self) -> bool {
        matches!(
            self,
            Node::Set { .. }
                | Node::Let { .. }
                | Node::Toggle { .. }
                | Node::Increment { .. }
                | Node::Add { .. }
                | Node::Remove { .. }
                | Node::Show { .. }
                | Node::Hide { .. }
                | Node::Focus { .. }
                | Node::Scroll { .. }
                | Node::Navigate { .. }
                | Node::Open { .. }
                | Node::Copy { .. }
                | Node::Invoke { .. }
                | Node::Cancel { .. }
                | Node::Reload { .. }
                | Node::Emit { .. }
                | Node::Undo { .. }
                | Node::Redo { .. }
                | Node::ClearHistory { .. }
                | Node::GroupHistory { .. }
                | Node::If { .. }
                | Node::Each { .. }
                | Node::Timer { .. }
        )
    }

    /// True for the type ops of 08 §2.6 (a hole is not counted).
    pub fn is_type(&self) -> bool {
        matches!(
            self,
            Node::TBuiltin { .. }
                | Node::TNamed { .. }
                | Node::TSymbol { .. }
                | Node::TToken { .. }
                | Node::TRecord { .. }
                | Node::TUnion { .. }
                | Node::TOptional { .. }
                | Node::TBind { .. }
        )
    }
}

/// Wraps a node as a value.
pub fn expr(node: Node) -> Value {
    Value::expr(node)
}

/// The hole value `{ op: hole }`.
pub fn hole() -> Value {
    expr(Node::Hole)
}

/// A native token selector is a literal data path, never a computed expression.
pub(crate) fn variable_path(path: &Value) -> bool {
    let Value::List(steps) = path else { return false };
    steps.iter().all(|step| match step {
        Value::Text(_) => true,
        Value::Number(n) => n.is_finite() && *n >= 0.0 && n.fract() == 0.0,
        _ => false,
    })
}

/// Missing is distinct from a real `none` leaf.
pub(crate) fn variable_part<'a>(mut value: &'a Value, path: &Value) -> Option<&'a Value> {
    if !variable_path(path) {
        return None;
    }
    let Value::List(steps) = path else { return None };
    for step in steps.iter() {
        value = match (value, step) {
            (Value::Record(fields), Value::Text(key)) => fields.get(key)?,
            (Value::List(items), Value::Number(n)) if *n < items.len() as f64 => items.get(*n as usize)?,
            _ => return None,
        };
    }
    Some(value)
}
