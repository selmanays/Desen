//! Items, actions, expressions, patterns, types and declaration values
//! (spec 01 §6.8–§6.11, §7.4–§7.12).

use std::rc::Rc;

use super::{PResult, Parser, loc};
use crate::diag::{Location, Related};
use crate::syntax::BoxedDiagnostic;
use crate::syntax::lexer::{Pos, Punct, Tok, Token, Unit};
use crate::syntax::node::{
    BinaryOp, DeclEntry, EventDecl, MatchArm, MatchSubject, NameOrHole, Node, TimerOp, UnaryOp, expr, hole,
};
use crate::syntax::normal::{
    fold_binary, fold_negation, fold_percent, list_value, make_optional, make_union, record_value,
};
use crate::value::Value;

/// The 27 action words (01 §4.2).
pub(crate) const ACTION_WORDS: [&str; 27] = [
    "set",
    "let",
    "toggle",
    "increment",
    "add",
    "remove",
    "show",
    "hide",
    "focus",
    "scroll",
    "navigate",
    "open",
    "copy",
    "invoke",
    "cancel",
    "reload",
    "emit",
    "undo",
    "redo",
    "clear-history",
    "group-history",
    "if",
    "each",
    "after",
    "every",
    "debounce",
    "throttle",
];

/// Built-in type names (01 §4.3).
pub(crate) const GENERIC_TYPES: [&str; 5] = ["list", "map", "source", "handle", "stream"];
pub(crate) const SIMPLE_TYPES: [&str; 20] = [
    "action", "any", "angle", "boolean", "color", "datapath", "duration", "expr", "file", "font", "image",
    "length", "none", "number", "path", "symbol", "text", "thing", "time", "vector",
];

pub(crate) fn is_builtin_type(name: &str) -> bool {
    GENERIC_TYPES.contains(&name) || SIMPLE_TYPES.contains(&name)
}

// Binding powers of the binary levels (01 §6.10 item 1).
pub(crate) const OR: u8 = 1;
pub(crate) const AND: u8 = 2;
pub(crate) const NOT: u8 = 3;
pub(crate) const CMP: u8 = 4;
pub(crate) const COAL: u8 = 5;
pub(crate) const SUM: u8 = 6;
pub(crate) const PROD: u8 = 7;

/// The value of a numeric or color literal token.
fn literal_value(tok: &Tok) -> Option<Value> {
    match tok {
        Tok::Number { value, unit, .. } => match unit {
            Unit::None => Value::number(*value),
            Unit::Percent => Value::length(0.0, *value),
            Unit::Fraction => Value::flex(*value),
            Unit::Duration => Value::duration(*value),
            Unit::Angle => Value::angle(*value),
        },
        Tok::Color(color) => Some(Value::Color(*color)),
        _ => None,
    }
}

fn is_lvalue(value: &Value, top: bool) -> bool {
    match value.as_node() {
        Some(Node::Var { .. }) => true,
        Some(Node::Hole) => top,
        Some(Node::Member { target, .. } | Node::Index { target, .. } | Node::Select { target, .. }) => {
            is_lvalue(target, false)
        }
        _ => false,
    }
}

impl Parser<'_> {
    // ---- Items and actions -------------------------------------------------

    /// R3 (01 §7.5): an action word followed by a unit that can start an
    /// operand.
    fn starts_action(&self) -> bool {
        let Some(word) = self.word_at(0) else {
            return false;
        };
        if !ACTION_WORDS.contains(&word) {
            return false;
        }
        let next = self.peek_n(1);
        match &next.tok {
            Tok::Var(_) => true,
            Tok::Name(name) => {
                let operator = matches!(&**name, "else" | "and" | "or" | "in");
                let not_in = &**name == "not" && self.word_at(2) == Some("in");
                !operator && !not_in
            }
            Tok::Number { .. } | Tok::Color(_) | Tok::Text(_) | Tok::TextHead(_) => true,
            Tok::P(
                Punct::At
                | Punct::AtBrace
                | Punct::LParen
                | Punct::LBracket
                | Punct::LBrace
                | Punct::Question,
            ) => true,
            Tok::P(Punct::Minus) => !next.space_after,
            _ => false,
        }
    }

    /// R3 for the printer, which asks it of a printed expression.
    pub(crate) fn starts_action_probe(&self) -> bool {
        self.starts_action()
    }

    pub(crate) fn item(&mut self) -> PResult<Value> {
        if self.starts_action() { self.nested(|p| p.action()) } else { self.expr() }
    }

    /// D0120 (01 §7.16 item 3) for a written operand whose value is `none`;
    /// the fix deletes it with its connector from `from`.
    fn check_written_none(&self, value: &Value, from: Pos, what: &str, fix: bool) -> PResult<()> {
        if !value.is_none() {
            return Ok(());
        }
        let end = self.prev().end;
        let d = self.error("D0120", format!("Leave out `{what}` instead of writing `none`."), from.to(end));
        if !fix {
            return Err(d);
        }
        // Delete the space before the connector as well.
        let start = Pos { line: from.line, col: from.col.saturating_sub(1).max(1) };
        Err(d.with_fix(self.fix(format!("Delete `{what}`"), vec![(start.to(end), String::new())])))
    }

    fn action(&mut self) -> PResult<Value> {
        let word_token = self.bump();
        let Tok::Name(word) = &word_token.tok else {
            return Err(self.unexpected("an action"));
        };
        let node = match &**word {
            "set" => {
                let target = self.lvalue()?;
                self.expect(Punct::Assign)?;
                Node::Set { target, value: self.item()? }
            }
            "let" => {
                let (name, _) = self.expect_var()?;
                self.expect(Punct::Assign)?;
                Node::Let { name, value: self.item()? }
            }
            "toggle" => self.toggle()?,
            "increment" => {
                let target = self.lvalue()?;
                let by = if self.at_word("by") {
                    let connector = self.bump();
                    let by = self.expr()?;
                    self.check_written_none(&by, connector.start, "by none", true)?;
                    Some(by)
                } else {
                    None
                };
                Node::Increment { target, by }
            }
            "add" => {
                let value = self.expr()?;
                self.expect_word("to")?;
                let target = self.lvalue()?;
                let at = if self.at_word("at") {
                    let connector = self.bump();
                    let at = self.expr()?;
                    self.check_written_none(&at, connector.start, "at none", true)?;
                    Some(at)
                } else {
                    None
                };
                Node::Add { value, target, at }
            }
            "remove" => {
                let value = self.expr()?;
                self.expect_word("from")?;
                Node::Remove { value, target: self.lvalue()? }
            }
            "show" => Node::Show { thing: self.thingref()? },
            "hide" => Node::Hide { thing: self.thingref()? },
            "focus" => {
                if self.at_word("none") {
                    self.bump();
                    Node::Focus { thing: Value::None }
                } else {
                    Node::Focus { thing: self.thingref()? }
                }
            }
            "scroll" => {
                let thing = self.thingref()?;
                self.expect_word("to")?;
                let to = self.expr()?;
                let animated = self.at_word("animated");
                if animated {
                    self.bump();
                }
                Node::Scroll { thing, to, animated }
            }
            "navigate" => {
                if self.at_word("back") {
                    self.bump();
                    Node::Navigate { screen: None, arguments: None, replace: false, back: true }
                } else if self.at(Punct::Question) {
                    self.bump();
                    Node::Navigate {
                        screen: Some(NameOrHole::Hole),
                        arguments: None,
                        replace: false,
                        back: false,
                    }
                } else {
                    let (screen, _) = self.expect_name("a screen name")?;
                    let arguments = if self.at(Punct::LBrace) { Some(self.record()?) } else { None };
                    let replace = self.at_word("replace");
                    if replace {
                        self.bump();
                    }
                    Node::Navigate { screen: Some(NameOrHole::Name(screen)), arguments, replace, back: false }
                }
            }
            "open" => {
                if self.at_word("url") {
                    self.bump();
                    Node::Open { url: true, target: self.expr()?, arguments: None }
                } else if self.at(Punct::Question) {
                    self.bump();
                    Node::Open { url: false, target: hole(), arguments: None }
                } else {
                    let (screen, _) = self.expect_name("a screen name")?;
                    let arguments = if self.at(Punct::LBrace) { Some(self.record()?) } else { None };
                    Node::Open { url: false, target: Value::Text(screen), arguments }
                }
            }
            "copy" => Node::Copy { value: self.expr()? },
            "invoke" => {
                if self.at(Punct::Question) {
                    self.bump();
                    Node::Invoke { target: NameOrHole::Hole, arguments: Vec::new() }
                } else {
                    let (target, _) = self.path()?;
                    if !self.at(Punct::LParen) {
                        return Err(self.unexpected("`(`"));
                    }
                    let arguments = self.named_arguments()?;
                    Node::Invoke { target: NameOrHole::Name(Rc::from(target.as_str())), arguments }
                }
            }
            "cancel" => Node::Cancel { handle: self.expr()? },
            "reload" => Node::Reload { source: self.var_or_hole()? },
            "emit" => {
                let event = if self.at(Punct::Question) {
                    self.bump();
                    NameOrHole::Hole
                } else {
                    NameOrHole::Name(self.expect_name("an event name")?.0)
                };
                let payload = if self.at(Punct::LBrace) { Some(self.record()?) } else { None };
                Node::Emit { event, payload }
            }
            "undo" => Node::Undo { state: self.var_or_hole()? },
            "redo" => Node::Redo { state: self.var_or_hole()? },
            "clear-history" => Node::ClearHistory { state: self.var_or_hole()? },
            "group-history" => {
                let state = self.var_or_hole()?;
                self.expect_word("by")?;
                Node::GroupHistory { state, key: self.expr()? }
            }
            "if" => {
                let test = self.expr()?;
                self.expect_word("then")?;
                let then = self.item()?;
                let otherwise = if self.at_word("else") {
                    let connector = self.bump();
                    let otherwise = self.item()?;
                    self.check_written_none(&otherwise, connector.start, "else none", true)?;
                    Some(otherwise)
                } else {
                    None
                };
                Node::If { test, then, otherwise }
            }
            "each" => {
                let source = self.expr()?;
                self.expect_word("as")?;
                let (item, _) = self.expect_var()?;
                let index = if self.at(Punct::Comma) {
                    self.bump();
                    Some(self.expect_var()?.0)
                } else {
                    None
                };
                self.expect_word("do")?;
                Node::Each { source, item, index, body: self.item()? }
            }
            timer => {
                let op = match timer {
                    "after" => TimerOp::After,
                    "every" => TimerOp::Every,
                    "debounce" => TimerOp::Debounce,
                    _ => TimerOp::Throttle,
                };
                let delay = self.expr()?;
                self.expect_word("do")?;
                Node::Timer { op, delay, body: self.item()? }
            }
        };
        Ok(expr(node))
    }

    /// The `toggle` cover grammar (01 §7.8).
    fn toggle(&mut self) -> PResult<Node> {
        let start = self.peek().clone();
        let first = self.binary(SUM)?;
        if self.at_word("in") {
            let connector = self.bump();
            if first.is_none() {
                return Err(self.error(
                    "D0120",
                    "`toggle none in …` writes `none`; toggle a value instead.",
                    start.start.to(connector.end),
                ));
            }
            let target = self.lvalue()?;
            return Ok(Node::Toggle { target, item: Some(first) });
        }
        if !is_lvalue(&first, true) {
            return Err(self.error(
                "D0112",
                "`toggle` needs a `$` name with `.name` and `[…]` steps, or `toggle value in target`.",
                start.start.to(self.prev().end),
            ));
        }
        Ok(Node::Toggle { target: first, item: None })
    }

    fn var_or_hole(&mut self) -> PResult<NameOrHole> {
        if self.at(Punct::Question) {
            self.bump();
            return Ok(NameOrHole::Hole);
        }
        Ok(NameOrHole::Name(self.expect_var()?.0))
    }

    /// `VAR { .NAME | [expr] | [NAME: expr] | [tree NAME: expr] } | ?`.
    fn lvalue(&mut self) -> PResult<Value> {
        if self.at(Punct::Question) {
            self.bump();
            return self.make_hole();
        }
        let (name, first) = self.expect_var()?;
        let mut value = expr(Node::Var { name });
        loop {
            if self.at(Punct::Dot) {
                let dot = self.bump();
                self.check_dot(&dot)?;
                let (name, _) = self.expect_name("a name after `.`")?;
                value = expr(Node::Member { target: value, name });
            } else if self.at(Punct::LBracket) {
                value = self.selector(value)?;
            } else {
                break;
            }
            self.check_depth(&value, &first)?;
        }
        Ok(value)
    }

    pub(super) fn check_dot(&self, dot: &Token) -> PResult<()> {
        if dot.space_before || dot.space_after {
            return Err(self.error("D0102", "Write a path without spaces next to `.`.", loc(dot)));
        }
        Ok(())
    }

    /// `@NAME {[expr]} | @{expr} | self | parent | ?`.
    fn thingref(&mut self) -> PResult<Value> {
        match &self.peek().tok {
            Tok::P(Punct::At) => self.thing_name(),
            Tok::P(Punct::AtBrace) => self.thing_id(),
            Tok::Name(name) if &**name == "self" => {
                self.bump();
                Ok(expr(Node::SelfRef))
            }
            Tok::Name(name) if &**name == "parent" => {
                self.bump();
                Ok(expr(Node::Parent))
            }
            Tok::P(Punct::Question) => {
                self.bump();
                self.make_hole()
            }
            _ => Err(self.unexpected("a thing: `@name`, `@{…}`, `self` or `parent`")),
        }
    }

    fn thing_name(&mut self) -> PResult<Value> {
        self.bump();
        let (name, _) = self.expect_name("a thing name")?;
        let mut keys = Vec::new();
        while self.at(Punct::LBracket) {
            self.bump();
            keys.push(self.expr()?);
            self.expect(Punct::RBracket)?;
        }
        Ok(expr(Node::Thing { name, keys }))
    }

    fn thing_id(&mut self) -> PResult<Value> {
        self.bump();
        let id = self.expr()?;
        self.expect(Punct::RBrace)?;
        Ok(expr(Node::ThingId { id }))
    }

    fn make_hole(&self) -> PResult<Value> {
        if self.in_key_args {
            return Err(self.error("D0102", "A key argument cannot hold a hole `?`.", loc(self.prev())));
        }
        Ok(hole())
    }

    /// `( [NAME: expr {, NAME: expr} [,]] )`.
    fn named_arguments(&mut self) -> PResult<Vec<(Rc<str>, Value)>> {
        self.expect(Punct::LParen)?;
        let mut arguments: Vec<(Rc<str>, Value, Location)> = Vec::new();
        while !self.at(Punct::RParen) {
            let (name, token) = self.expect_name("an argument name")?;
            self.expect(Punct::Colon)?;
            let value = self.expr()?;
            if let Some((_, _, first)) = arguments.iter().find(|(n, _, _)| *n == name) {
                return Err(self.duplicate("argument", &name, *first, loc(&token)));
            }
            arguments.push((name, value, loc(&token)));
            if self.at(Punct::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(Punct::RParen)?;
        Ok(arguments.into_iter().map(|(n, v, _)| (n, v)).collect())
    }

    // ---- Expressions ---------------------------------------------------------

    pub(crate) fn expr(&mut self) -> PResult<Value> {
        self.nested(|p| {
            let test = p.binary(OR)?;
            if !p.at(Punct::Question) {
                return Ok(test);
            }
            p.bump();
            let then = p.expr()?;
            p.expect(Punct::Colon)?;
            let otherwise = p.expr()?;
            Ok(expr(Node::Cond { test, then, otherwise }))
        })
    }

    pub(crate) fn binary(&mut self, min: u8) -> PResult<Value> {
        self.binary_from(min, None)
    }

    /// Precedence climbing over the binary levels; `first` is an already
    /// read primary that starts the operand, with the index of its first
    /// token.
    fn binary_from(&mut self, min: u8, first: Option<(usize, Value)>) -> PResult<Value> {
        let start = self.peek().clone();
        let operand_from = first.as_ref().map_or(self.pos, |(from, _)| *from);
        let mut left = match first {
            Some((_, head)) => self.postfix_from(head, &start)?,
            None if min <= NOT && self.at_word("not") && self.word_at(1) != Some("in") => {
                self.bump();
                let operand = self.nested(|p| p.binary(NOT))?;
                expr(Node::Unary { operator: UnaryOp::Not, operand })
            }
            None => self.unary()?,
        };
        // A `0%` literal is the number 0 as a value (08 §2.2), so only its
        // tokens tell that it folds with a following number (01 §5.5 item 1).
        let mut zero_percent =
            matches!(left, Value::Number(n) if n == 0.0) && self.is_percent_literal(operand_from);
        let mut after_comparison = false;
        loop {
            let token = self.peek().clone();
            let (op, prec, width) = match &token.tok {
                Tok::Name(name) => match &**name {
                    "or" => (BinaryOp::Or, OR, 1),
                    "and" => (BinaryOp::And, AND, 1),
                    "in" => (BinaryOp::In, CMP, 1),
                    "not" if self.word_at(1) == Some("in") => (BinaryOp::NotIn, CMP, 2),
                    _ => break,
                },
                Tok::P(p) => match p {
                    Punct::EqEq => (BinaryOp::Eq, CMP, 1),
                    Punct::NotEq => (BinaryOp::Ne, CMP, 1),
                    Punct::Lt => (BinaryOp::Lt, CMP, 1),
                    Punct::Le => (BinaryOp::Le, CMP, 1),
                    Punct::Gt => (BinaryOp::Gt, CMP, 1),
                    Punct::Ge => (BinaryOp::Ge, CMP, 1),
                    Punct::QuestionQuestion => (BinaryOp::Coalesce, COAL, 1),
                    Punct::Plus => (BinaryOp::Add, SUM, 1),
                    Punct::Minus => (BinaryOp::Sub, SUM, 1),
                    Punct::Star => (BinaryOp::Mul, PROD, 1),
                    Punct::Slash => (BinaryOp::Div, PROD, 1),
                    _ => break,
                },
                _ => break,
            };
            if prec < min {
                break;
            }
            if prec == CMP && after_comparison {
                return Err(self.error(
                    "D0101",
                    "Comparisons do not chain; combine them with `and`.",
                    loc(&token),
                ));
            }
            if op == BinaryOp::Sub && !(token.space_before && token.space_after) {
                let before = self.prev().end;
                let after = self.peek_n(1).start;
                let d = self.error("D0003", "Write the minus sign with a space on both sides.", loc(&token));
                return Err(d.with_fix(self.fix("Write ` - `", vec![(before.to(after), " - ".to_string())])));
            }
            for _ in 0..width {
                self.bump();
            }
            let right = match prec {
                COAL => self.nested(|p| p.binary(COAL))?,
                CMP => self.binary(COAL)?,
                _ => self.binary(prec + 1)?,
            };
            left = if std::mem::take(&mut zero_percent) {
                fold_percent(op, 0.0, left, right)
            } else {
                fold_binary(op, left, right)
            };
            after_comparison = prec == CMP;
            self.check_depth(&left, &start)?;
        }
        Ok(left)
    }

    fn unary(&mut self) -> PResult<Value> {
        if !self.at(Punct::Minus) {
            return self.postfix();
        }
        let minus = self.bump();
        if minus.space_after {
            let d = self.error("D0003", "Write a unary minus next to its operand.", loc(&minus));
            let after = self.peek().start;
            return Err(d.with_fix(
                self.fix("Write `-` next to the operand", vec![(minus.start.to(after), "-".to_string())]),
            ));
        }
        let operand = self.nested(|p| p.unary())?;
        Ok(fold_negation(operand))
    }

    /// Whether the tokens read since index `from` are a percentage literal,
    /// negated or in parentheses any number of times.
    fn is_percent_literal(&self, from: usize) -> bool {
        let mut toks = self.toks.get(from..self.pos).unwrap_or(&[]);
        loop {
            toks = match toks {
                [only] => return matches!(only.tok, Tok::Number { unit: Unit::Percent, .. }),
                [first, rest @ ..] if first.tok == Tok::P(Punct::Minus) => rest,
                [first, inner @ .., last]
                    if first.tok == Tok::P(Punct::LParen) && last.tok == Tok::P(Punct::RParen) =>
                {
                    inner
                }
                _ => return false,
            };
        }
    }

    fn postfix(&mut self) -> PResult<Value> {
        let start = self.peek().clone();
        if let Tok::Name(name) = &start.tok
            && is_name_value_start(name, &self.peek_n(1).tok)
        {
            return self.name_value();
        }
        let head = self.head()?;
        self.postfix_from(head, &start)
    }

    fn postfix_from(&mut self, mut value: Value, start: &Token) -> PResult<Value> {
        loop {
            match self.peek().tok {
                Tok::P(Punct::Dot) => {
                    let dot = self.bump();
                    self.check_dot(&dot)?;
                    value = match &self.peek().tok {
                        Tok::Name(name) => {
                            let name = name.clone();
                            self.bump();
                            expr(Node::Member { target: value, name })
                        }
                        Tok::Var(name) => {
                            let name = name.clone();
                            self.bump();
                            expr(Node::StateOf { target: value, name })
                        }
                        _ => return Err(self.unexpected("a name after `.`")),
                    };
                }
                Tok::P(Punct::LParen) => {
                    let args = self.arguments(false)?;
                    value = expr(Node::Apply { target: value, args });
                }
                Tok::P(Punct::LBracket) => value = self.selector(value)?,
                _ => break,
            }
            self.check_depth(&value, start)?;
        }
        Ok(value)
    }

    /// `[expr]`, `[NAME: expr]` or `[tree NAME: expr]` after a target.
    fn selector(&mut self, target: Value) -> PResult<Value> {
        self.bump();
        let tree = self.at_word("tree") && matches!(self.peek_n(1).tok, Tok::Name(_));
        let field = matches!(self.peek().tok, Tok::Name(_)) && self.at_n(1, Punct::Colon);
        let node = if tree || field {
            if tree {
                self.bump();
            }
            let (field, _) = self.expect_name("a field name")?;
            self.expect(Punct::Colon)?;
            let value = self.expr()?;
            Node::Select { target, field, value, tree }
        } else {
            Node::Index { target, index: self.expr()? }
        };
        self.expect(Punct::RBracket)?;
        Ok(expr(node))
    }

    /// A bare name: a symbol, a path or `alias::name` (01 §7.10 item 2).
    fn name_value(&mut self) -> PResult<Value> {
        let (first, _) = self.expect_name("a name")?;
        let value = if self.at(Punct::ColonColon) {
            self.bump();
            let (name, _) = self.expect_name("a name after `::`")?;
            expr(Node::Qualified { package: first, name })
        } else {
            let mut path = first.to_string();
            while self.at(Punct::Dot) && matches!(self.peek_n(1).tok, Tok::Name(_)) {
                let dot = self.bump();
                self.check_dot(&dot)?;
                let (segment, _) = self.expect_name("a name")?;
                path.push('.');
                path.push_str(&segment);
            }
            if path.contains('.') { Value::Path(Rc::from(path.as_str())) } else { Value::Symbol(first) }
        };
        if matches!(self.peek().tok, Tok::P(Punct::Dot | Punct::LParen | Punct::LBracket)) {
            return Err(self.error(
                "D0107",
                "A bare name cannot be followed by `.`, `(` or `[`.",
                loc(self.peek()),
            ));
        }
        Ok(value)
    }

    fn head(&mut self) -> PResult<Value> {
        let token = self.peek().clone();
        if let Some(value) = literal_value(&token.tok) {
            self.bump();
            return Ok(value);
        }
        match &token.tok {
            Tok::Text(text) => {
                self.bump();
                Ok(Value::Text(text.clone()))
            }
            Tok::TextHead(_) => self.interpolated_text(),
            Tok::Var(name) => {
                self.bump();
                Ok(expr(Node::Var { name: name.clone() }))
            }
            Tok::Name(name) => match &**name {
                "true" => {
                    self.bump();
                    Ok(Value::Boolean(true))
                }
                "false" => {
                    self.bump();
                    Ok(Value::Boolean(false))
                }
                "none" => {
                    self.bump();
                    Ok(Value::None)
                }
                "self" => {
                    self.bump();
                    Ok(expr(Node::SelfRef))
                }
                "parent" => {
                    self.bump();
                    Ok(expr(Node::Parent))
                }
                "event" => {
                    self.bump();
                    Ok(expr(Node::Event))
                }
                "match" => self.match_expr(),
                "var" => self.variable(),
                "not" | "and" | "or" | "in" => Err(self.unexpected("a value")),
                _ if self.at_n(1, Punct::LParen) => {
                    self.bump();
                    let args = self.arguments(true)?;
                    Ok(expr(Node::Call { function: name.clone(), args }))
                }
                _ => self.name_value(),
            },
            Tok::P(Punct::At) => self.thing_name(),
            Tok::P(Punct::AtBrace) => self.thing_id(),
            Tok::P(Punct::LParen) => {
                self.bump();
                let inner = self.expr()?;
                if self.at(Punct::Comma) {
                    let lambda = inner.as_node().is_some_and(|n| matches!(n, Node::Var { .. }));
                    let code = if lambda { "D0109" } else { "D0102" };
                    let message = if lambda {
                        "A lambda is only written as a direct argument of a function call."
                    } else {
                        "Parentheses hold one expression."
                    };
                    return Err(self.error(code, message, loc(self.peek())));
                }
                self.expect(Punct::RParen)?;
                Ok(inner)
            }
            Tok::P(Punct::LBracket) => self.list(),
            Tok::P(Punct::LBrace) => self.record(),
            Tok::P(Punct::Question) => {
                self.bump();
                self.make_hole()
            }
            _ => Err(self.unexpected("a value")),
        }
    }

    fn interpolated_text(&mut self) -> PResult<Value> {
        let mut parts = Vec::new();
        let head = self.bump();
        if let Tok::TextHead(text) = &head.tok {
            parts.push(Value::Text(text.clone()));
        }
        loop {
            parts.push(self.expr()?);
            let token = self.peek().clone();
            match &token.tok {
                Tok::TextMid(text) => {
                    self.bump();
                    parts.push(Value::Text(text.clone()));
                }
                Tok::TextTail(text) => {
                    self.bump();
                    parts.push(Value::Text(text.clone()));
                    break;
                }
                _ => return Err(self.unexpected("`}` closing the interpolation")),
            }
        }
        Ok(crate::syntax::normal::text_value(parts))
    }

    /// `var(collection.entry)` (01 §6.10 item 6).
    fn variable(&mut self) -> PResult<Value> {
        let var = self.bump();
        let malformed = |p: &Self| {
            p.error(
                "D0102",
                "`var(…)` takes `collection.entry` and an optional literal data path.",
                loc(&var),
            )
        };
        if !self.at(Punct::LParen) {
            return Err(malformed(self));
        }
        self.bump();
        let Tok::Name(collection) = self.peek().tok.clone() else {
            return Err(malformed(self));
        };
        self.bump();
        if !self.at(Punct::Dot) {
            return Err(malformed(self));
        }
        let dot = self.bump();
        self.check_dot(&dot)?;
        // An entry path (02 §8.4): names joined by `.`, an INT allowed last.
        let mut entry = String::new();
        loop {
            match &self.peek().tok {
                Tok::Name(name) => entry.push_str(name),
                Tok::Number { int: true, text, .. } => {
                    entry.push_str(text);
                    self.bump();
                    break;
                }
                _ => return Err(malformed(self)),
            }
            self.bump();
            if !self.at(Punct::Dot) {
                break;
            }
            let dot = self.bump();
            self.check_dot(&dot)?;
            entry.push('.');
        }
        let entry: Rc<str> = Rc::from(entry.as_str());
        let variable = expr(Node::Variable { collection, entry });
        let value = if self.at(Punct::Comma) {
            self.bump();
            let path = self.item()?;
            if !crate::syntax::node::variable_path(&path) {
                return Err(malformed(self));
            }
            expr(Node::VariablePart { variable, path })
        } else {
            variable
        };
        if !self.at(Punct::RParen) {
            return Err(malformed(self));
        }
        self.bump();
        Ok(value)
    }

    /// Call arguments; lambdas only in a function call (01 §7.9).
    fn arguments(&mut self, function: bool) -> PResult<Vec<Value>> {
        self.expect(Punct::LParen)?;
        let mut args = Vec::new();
        while !self.at(Punct::RParen) {
            let one_param = matches!(self.peek().tok, Tok::Var(_)) && self.at_n(1, Punct::Arrow);
            let two_params = self.at(Punct::LParen)
                && matches!(self.peek_n(1).tok, Tok::Var(_))
                && self.at_n(2, Punct::Comma);
            if one_param || two_params {
                if !function {
                    return Err(self.error(
                        "D0109",
                        "A lambda is only written as a direct argument of a function call.",
                        loc(self.peek()),
                    ));
                }
                args.push(self.lambda(two_params)?);
            } else {
                if matches!(self.peek().tok, Tok::Name(_)) && self.at_n(1, Punct::Colon) {
                    return Err(self.error(
                        "D0108",
                        "Function arguments are positional; write the value only.",
                        loc(self.peek()),
                    ));
                }
                args.push(self.expr()?);
            }
            if self.at(Punct::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(Punct::RParen)?;
        Ok(args)
    }

    fn lambda(&mut self, two: bool) -> PResult<Value> {
        let start = self.peek().clone();
        let malformed = |p: &Self| {
            p.error("D0109", "A lambda is `$x -> e` or `($a, $b) -> e`.", start.start.to(p.peek().end))
        };
        let mut params = Vec::new();
        if two {
            self.bump();
            params.push(self.expect_var()?.0);
            self.bump();
            match &self.peek().tok {
                Tok::Var(name) => {
                    params.push(name.clone());
                    self.bump();
                }
                _ => return Err(malformed(self)),
            }
            if self.at(Punct::Comma) {
                self.bump();
            }
            if !self.at(Punct::RParen) {
                return Err(malformed(self));
            }
            self.bump();
            if !self.at(Punct::Arrow) {
                return Err(malformed(self));
            }
        } else {
            params.push(self.expect_var()?.0);
        }
        self.bump();
        let body = self.expr()?;
        Ok(expr(Node::Lambda { params, body }))
    }

    fn list(&mut self) -> PResult<Value> {
        self.bump();
        let mut items = Vec::new();
        while !self.at(Punct::RBracket) {
            items.push(self.item()?);
            if self.at(Punct::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(Punct::RBracket)?;
        Ok(list_value(items))
    }

    /// A record literal (01 §6.10); a VAR first is a declaration record in
    /// an item (01 §7.4 item 3).
    pub(crate) fn record(&mut self) -> PResult<Value> {
        let open = self.bump();
        if matches!(self.peek().tok, Tok::Var(_)) {
            return Err(self
                .error("D0102", "A record's fields start with a name or a text, not a `$` name.", loc(&open))
                .with_related(Related {
                    message: "A declaration record is only ever the whole value of a declaration key."
                        .to_string(),
                    file: String::new(),
                    location: None,
                    identity: None,
                }));
        }
        let mut entries: Vec<(Rc<str>, Value, Location)> = Vec::new();
        while !self.at(Punct::RBrace) {
            let key_token = self.peek().clone();
            let key: Rc<str> = match &key_token.tok {
                Tok::Name(_) => {
                    let (path, _) = self.path()?;
                    Rc::from(path.as_str())
                }
                Tok::Text(_) | Tok::TextHead(_) => self.plain_text()?,
                _ => return Err(self.unexpected("a field name")),
            };
            self.expect(Punct::Colon)?;
            let value = self.expr()?;
            if let Some((_, _, first)) = entries.iter().find(|(k, _, _)| *k == key) {
                return Err(self.duplicate("record key", &key, *first, loc(&key_token)));
            }
            entries.push((key, value, loc(&key_token)));
            if self.at(Punct::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(Punct::RBrace)?;
        Ok(record_value(entries.into_iter().map(|(k, v, _)| (k, v)).collect()))
    }

    // ---- match ----------------------------------------------------------------

    fn match_expr(&mut self) -> PResult<Value> {
        self.bump();
        if self.at(Punct::LBrace) {
            self.bump();
            let mut arms = Vec::new();
            while !self.at(Punct::RBrace) {
                let pattern = if self.at_word("_") && self.at_n(1, Punct::Colon) {
                    self.bump();
                    expr(Node::Wild)
                } else {
                    self.binary(OR)?
                };
                self.expect(Punct::Colon)?;
                let value = self.item()?;
                arms.push(MatchArm { pattern, value });
                if self.at(Punct::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect(Punct::RBrace)?;
            return Ok(expr(Node::Match { subject: MatchSubject::Guard, arms }));
        }
        let subject = if self.at(Punct::LParen) {
            let from = self.pos;
            self.bump();
            let first = self.expr()?;
            if self.at(Punct::Comma) {
                let mut items = vec![first];
                while self.at(Punct::Comma) {
                    self.bump();
                    if self.at(Punct::RParen) {
                        break;
                    }
                    items.push(self.expr()?);
                }
                self.expect(Punct::RParen)?;
                MatchSubject::Tuple(items)
            } else {
                self.expect(Punct::RParen)?;
                MatchSubject::Subject(self.binary_from(COAL, Some((from, first)))?)
            }
        } else {
            MatchSubject::Subject(self.binary(COAL)?)
        };
        self.expect(Punct::LBrace)?;
        let mut arms = Vec::new();
        while !self.at(Punct::RBrace) {
            let pattern = self.nested(|p| p.pattern())?;
            self.expect(Punct::Colon)?;
            let value = self.item()?;
            arms.push(MatchArm { pattern, value });
            if self.at(Punct::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(Punct::RBrace)?;
        Ok(expr(Node::Match { subject, arms }))
    }

    fn pattern(&mut self) -> PResult<Value> {
        let first = self.pat()?;
        if !self.at(Punct::Pipe) {
            return Ok(first);
        }
        let mut options = vec![first];
        while self.at(Punct::Pipe) {
            self.bump();
            options.push(self.pat()?);
        }
        Ok(expr(Node::Alt { options }))
    }

    fn pat(&mut self) -> PResult<Value> {
        let token = self.peek().clone();
        if let Some(value) = literal_value(&token.tok) {
            self.bump();
            return Ok(value);
        }
        match &token.tok {
            Tok::P(Punct::LParen) => {
                self.bump();
                let mut items = vec![self.nested(|p| p.pattern())?];
                if !self.at(Punct::Comma) {
                    return Err(self.unexpected("`,`: a tuple pattern has two or more patterns"));
                }
                while self.at(Punct::Comma) {
                    self.bump();
                    if self.at(Punct::RParen) {
                        break;
                    }
                    items.push(self.nested(|p| p.pattern())?);
                }
                self.expect(Punct::RParen)?;
                Ok(expr(Node::Tuple { items }))
            }
            Tok::P(Punct::Question) => {
                self.bump();
                self.make_hole()
            }
            Tok::P(Punct::Minus) => {
                let minus = self.bump();
                let number = self.peek().clone();
                let value = literal_value(&number.tok).filter(|_| matches!(number.tok, Tok::Number { .. }));
                let Some(value) = value else {
                    return Err(self.unexpected("a number after `-`"));
                };
                if minus.space_after {
                    let d = self.error("D0003", "Write a unary minus next to its operand.", loc(&minus));
                    return Err(d.with_fix(self.fix(
                        "Write `-` next to the operand",
                        vec![(minus.start.to(number.start), "-".to_string())],
                    )));
                }
                self.bump();
                Ok(fold_negation(value))
            }
            Tok::Text(text) => {
                self.bump();
                Ok(Value::Text(text.clone()))
            }
            Tok::TextHead(_) => {
                Err(self.error("D0111", "A pattern text cannot hold an interpolation.", loc(&token)))
            }
            Tok::Name(name) => {
                let name = name.clone();
                match &*name {
                    "_" => {
                        self.bump();
                        Ok(expr(Node::Wild))
                    }
                    "true" => {
                        self.bump();
                        Ok(Value::Boolean(true))
                    }
                    "false" => {
                        self.bump();
                        Ok(Value::Boolean(false))
                    }
                    "none" => {
                        self.bump();
                        Ok(Value::None)
                    }
                    _ if is_builtin_type(&name) => {
                        self.bump();
                        Ok(expr(Node::TypeTest { ty: expr(Node::TBuiltin { name, args: Vec::new() }) }))
                    }
                    _ if self.at_n(1, Punct::ColonColon) => {
                        self.bump();
                        self.bump();
                        let (second, _) = self.expect_name("a name after `::`")?;
                        if crate::syntax::lexer::is_type_name(&second) {
                            Ok(expr(Node::TypeTest {
                                ty: expr(Node::TNamed { package: Some(name), name: second }),
                            }))
                        } else {
                            Ok(expr(Node::Qualified { package: name, name: second }))
                        }
                    }
                    _ if crate::syntax::lexer::is_type_name(&name) => {
                        self.bump();
                        Ok(expr(Node::TypeTest { ty: expr(Node::TNamed { package: None, name }) }))
                    }
                    _ => self.name_value(),
                }
            }
            _ => Err(self.unexpected("a pattern")),
        }
    }

    // ---- Types ----------------------------------------------------------------

    /// A type; `param` allows a leading `bind` (a `param-type`, 01 §6.11).
    pub(crate) fn type_expr(&mut self, param: bool) -> PResult<Value> {
        self.nested(|p| {
            if param && p.at_word("bind") {
                p.bump();
                let inner = p.type_union()?;
                return Ok(expr(Node::TBind { ty: inner }));
            }
            p.type_union()
        })
    }

    fn type_union(&mut self) -> PResult<Value> {
        let mut members = vec![self.type_atom()?];
        while self.at(Punct::Pipe) {
            self.bump();
            members.push(self.type_atom()?);
        }
        if self.at(Punct::QuestionQuestion) {
            return Err(self.error("D0102", "Write an optional type with one `?`.", loc(self.peek())));
        }
        Ok(make_union(members))
    }

    fn type_atom(&mut self) -> PResult<Value> {
        let base = self.type_base()?;
        if self.at(Punct::Question) {
            self.bump();
            return Ok(make_optional(base));
        }
        Ok(base)
    }

    fn type_base(&mut self) -> PResult<Value> {
        let token = self.peek().clone();
        match &token.tok {
            Tok::P(Punct::Question) => {
                self.bump();
                self.make_hole()
            }
            Tok::P(Punct::LParen) => {
                self.bump();
                let inner = self.nested(|p| p.type_union())?;
                self.expect(Punct::RParen)?;
                Ok(inner)
            }
            Tok::P(Punct::LBrace) => {
                self.bump();
                let mut fields: Vec<(Rc<str>, Value)> = Vec::new();
                while !self.at(Punct::RBrace) {
                    let (name, name_token) = self.expect_name("a field name")?;
                    self.expect(Punct::Colon)?;
                    let ty = self.nested(|p| p.type_union())?;
                    if fields.iter().any(|(n, _)| *n == name) {
                        return Err(self.error(
                            "D0106",
                            format!("The field `{name}` is written twice."),
                            loc(&name_token),
                        ));
                    }
                    fields.push((name, ty));
                    if self.at(Punct::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect(Punct::RBrace)?;
                Ok(expr(Node::TRecord { fields }))
            }
            Tok::Name(name) => {
                let name = name.clone();
                if &*name == "bind" {
                    return Err(self.error(
                        "D0118",
                        "`bind` is only written at the start of a parameter's type.",
                        loc(&token),
                    ));
                }
                self.bump();
                if &*name == "var" && self.at(Punct::LParen) {
                    // `var(c)`: the tokens of one collection (01 §6.11).
                    self.bump();
                    let (collection, _) = self.expect_name("a collection name")?;
                    self.expect(Punct::RParen)?;
                    return Ok(expr(Node::TToken { collection }));
                }
                if is_builtin_type(&name) {
                    let generic = super::expr::GENERIC_TYPES.contains(&&*name);
                    if !self.at(Punct::Lt) {
                        if generic {
                            return Err(self.error(
                                "D0116",
                                format!("`{name}` needs a type argument: `{name}<T>`."),
                                loc(&token),
                            ));
                        }
                        return Ok(expr(Node::TBuiltin { name, args: Vec::new() }));
                    }
                    self.bump();
                    let mut args = vec![self.nested(|p| p.type_union())?];
                    while self.at(Punct::Comma) {
                        self.bump();
                        args.push(self.nested(|p| p.type_union())?);
                    }
                    if self.at(Punct::Ge) {
                        let ge = self.peek();
                        return Err(self
                            .error("D0110", "Write a space between `>` and `=`.", loc(ge))
                            .with_fix(self.fix("Write `> =`", vec![(loc(ge), "> =".to_string())])));
                    }
                    self.expect(Punct::Gt)?;
                    return Ok(expr(Node::TBuiltin { name, args }));
                }
                if self.at(Punct::ColonColon) {
                    self.bump();
                    let second = self.peek().clone();
                    return match &second.tok {
                        Tok::Name(type_name) if crate::syntax::lexer::is_type_name(type_name) => {
                            self.bump();
                            Ok(expr(Node::TNamed { package: Some(name), name: type_name.clone() }))
                        }
                        _ => Err(self.unexpected("a type name starting with an uppercase letter")),
                    };
                }
                if crate::syntax::lexer::is_type_name(&name) {
                    return Ok(expr(Node::TNamed { package: None, name }));
                }
                Ok(expr(Node::TSymbol { name }))
            }
            _ => Err(self.unexpected("a type")),
        }
    }

    // ---- Declaration values -----------------------------------------------------

    /// `{ $a: T = e key "k", … }` (01 §6.8).
    pub(crate) fn declarations(&mut self) -> PResult<Value> {
        self.bump();
        let mut entries: Vec<(DeclEntry, Location)> = Vec::new();
        loop {
            let (name, name_token) = self.expect_var()?;
            let ty = if self.at(Punct::Colon) {
                self.bump();
                Some(self.type_expr(true)?)
            } else {
                None
            };
            let range = if self.at_word("range") && matches!(self.peek_n(1).tok, Tok::Text(_)) {
                self.bump();
                Some(self.plain_text()?)
            } else {
                None
            };
            let value = if self.at(Punct::Assign) {
                let assign = self.bump();
                let value = self.expr()?;
                self.check_written_none(&value, assign.start, "= none", true)?;
                Some(value)
            } else {
                None
            };
            let key = if self.at_word("key") {
                self.bump();
                Some(self.plain_text()?)
            } else {
                None
            };
            if let Some((_, first)) = entries.iter().find(|(e, _)| e.name == name) {
                return Err(self.duplicate("entry", &format!("${name}"), *first, loc(&name_token)));
            }
            entries.push((DeclEntry { name, ty, range, value, key }, loc(&name_token)));
            if self.at(Punct::Comma) {
                self.bump();
                if self.at(Punct::RBrace) {
                    break;
                }
            } else {
                break;
            }
        }
        self.expect(Punct::RBrace)?;
        Ok(expr(Node::Declarations { entries: entries.into_iter().map(|(e, _)| e).collect() }))
    }

    /// `data.binding`: `{ $n = member(args) | $n = ?, … }`.
    pub(crate) fn bindings(&mut self) -> PResult<Value> {
        let malformed = |p: &Self| {
            p.error(
                "D0102",
                "A `data.binding` entry is `$name = member(arguments)` or `$name = ?`.",
                loc(p.peek()),
            )
        };
        if !self.at(Punct::LBrace) {
            return Err(malformed(self));
        }
        self.bump();
        if self.at(Punct::RBrace) {
            self.bump();
            return Ok(record_value(Vec::new()));
        }
        let mut entries: Vec<(DeclEntry, Location)> = Vec::new();
        loop {
            let Tok::Var(name) = self.peek().tok.clone() else {
                return Err(malformed(self));
            };
            let name_token = self.bump();
            if !self.at(Punct::Assign) {
                return Err(malformed(self));
            }
            self.bump();
            let value = if self.at(Punct::Question) {
                self.bump();
                hole()
            } else {
                let Tok::Name(member) = self.peek().tok.clone() else {
                    return Err(malformed(self));
                };
                if !self.at_n(1, Punct::LParen) {
                    return Err(malformed(self));
                }
                self.bump();
                let args = self.named_arguments()?;
                expr(Node::MemberCall { member, args })
            };
            if let Some((_, first)) = entries.iter().find(|(e, _)| e.name == name) {
                return Err(self.duplicate("entry", &format!("${name}"), *first, loc(&name_token)));
            }
            entries.push((
                DeclEntry { name, ty: None, range: None, value: Some(value), key: None },
                loc(&name_token),
            ));
            if self.at(Punct::Comma) {
                self.bump();
                if self.at(Punct::RBrace) {
                    break;
                }
            } else {
                break;
            }
        }
        if !self.at(Punct::RBrace) {
            return Err(malformed(self));
        }
        self.bump();
        Ok(expr(Node::Declarations { entries: entries.into_iter().map(|(e, _)| e).collect() }))
    }

    /// `events.custom`: `[ name, name: Payload, … ]`.
    pub(crate) fn event_declarations(&mut self) -> PResult<Value> {
        if !self.at(Punct::LBracket) {
            return Err(self.error(
                "D0102",
                "`events.custom` is a list of event names: `[name, …]`.",
                loc(self.peek()),
            ));
        }
        self.bump();
        let mut entries: Vec<(EventDecl, Location)> = Vec::new();
        while !self.at(Punct::RBracket) {
            let (name, token) = self.expect_name("an event name")?;
            let payload = if self.at(Punct::Colon) {
                self.bump();
                Some(self.type_expr(false)?)
            } else {
                None
            };
            if let Some((_, first)) = entries.iter().find(|(e, _)| e.name == name) {
                return Err(self.duplicate("event", &name, *first, loc(&token)));
            }
            entries.push((EventDecl { name, payload }, loc(&token)));
            if self.at(Punct::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect(Punct::RBracket)?;
        if entries.is_empty() {
            return Ok(list_value(Vec::new()));
        }
        Ok(expr(Node::EventDeclarations { entries: entries.into_iter().map(|(e, _)| e).collect() }))
    }

    /// `structure.each`: `source [as $x [, $i]] [key e]`.
    pub(crate) fn repeat(&mut self) -> PResult<Value> {
        let source = self.expr()?;
        let (mut item, mut index) = (None, None);
        if self.at_word("as") {
            self.bump();
            item = Some(self.expect_var()?.0);
            if self.at(Punct::Comma) {
                self.bump();
                index = Some(self.expect_var()?.0);
            }
        }
        let key = if self.at_word("key") {
            let connector = self.bump();
            let key = self.expr()?;
            self.check_written_none(&key, connector.start, "key none", true)?;
            Some(key)
        } else {
            None
        };
        Ok(expr(Node::Repeat { source, item, index, key }))
    }
}

/// True when a NAME starts a bare name value rather than a call or keyword.
fn is_name_value_start(name: &str, next: &Tok) -> bool {
    !matches!(
        name,
        "true"
            | "false"
            | "none"
            | "self"
            | "parent"
            | "event"
            | "match"
            | "var"
            | "not"
            | "and"
            | "or"
            | "in"
    ) && *next != Tok::P(Punct::LParen)
}
