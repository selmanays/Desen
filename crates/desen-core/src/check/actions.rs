//! Action slots (spec 06 §2): what may stand in them, lvalues and writes,
//! `let` scopes, narrowing across action lists, `emit`, `stop` and
//! `prevent`.

use std::rc::Rc;

use super::expr::{drop_facts, narrow_path};
use super::members::is_declaration_value;
use super::model::DeclKind;
use super::names::Binding;
use super::{At, Checker, Cx, LocalKind, Slot};
use crate::schema;
use crate::syntax::node::{MatchSubject, NameOrHole, Node, TimerOp};
use crate::types::{Type, TypeName};
use crate::value::Value;

impl Checker<'_> {
    /// Checks a handler key's whole value: an action or an action list. A
    /// declaration value is only a declaration key's (01 §7.4 item 5).
    pub fn action_value(&mut self, value: &Value, slot: Slot, cx: &Cx) {
        if is_declaration_value(value) {
            self.report(
                "D2406",
                "A declaration value belongs to a declaration key; a handler key holds actions.",
                At::Value(value),
            );
            return;
        }
        let mut cx = cx.clone();
        cx.reactive = false;
        self.action(value, slot, &mut cx, false);
    }

    /// One item of an action slot. `in_list` says the item is an item of an
    /// action list (a list there is D2707). Facts left by the item for the
    /// items after it are written into `cx`.
    fn action(&mut self, value: &Value, slot: Slot, cx: &mut Cx, in_list: bool) {
        self.observe_scope(value, Some(&Type::Action), cx, Some(slot));
        self.depth += 1;
        if self.depth > super::MAX_DEPTH {
            self.depth -= 1;
            return;
        }
        self.action_inner(value, slot, cx, in_list);
        self.depth -= 1;
    }

    fn action_inner(&mut self, value: &Value, slot: Slot, cx: &mut Cx, in_list: bool) {
        match value {
            Value::Symbol(name) => match &**name {
                "stop" => {
                    if !slot.stop || slot.deferred {
                        self.report(
                            "D3701",
                            "`stop` only stands in a handler of a bubbling event, outside deferred bodies.",
                            At::Value(value),
                        );
                    }
                }
                "prevent" => {
                    if !slot.prevent || slot.deferred {
                        self.report(
                            "D3702",
                            "`prevent` only stands in a handler of an event with built-in behaviors, outside deferred bodies.",
                            At::Value(value),
                        );
                    }
                }
                "close" => {}
                other => self.report("D2707", format!("`{other}` is not an action."), At::Value(value)),
            },
            Value::List(items) => self.action_list(value, items, slot, cx, in_list),
            Value::Expr(node) => match &**node {
                Node::List { items } => self.action_list(value, items, slot, cx, in_list),
                Node::Hole => self.report("D6203", "Fill the hole `?` with an action.", At::Value(value)),
                Node::Match { subject, arms } => {
                    let arm_cxs =
                        self.match_arms(value, subject, arms, cx, !matches!(subject, MatchSubject::Guard));
                    for (arm, arm_cx) in arms.iter().zip(arm_cxs) {
                        let mut arm_cx = arm_cx;
                        // An empty list is a deliberate empty arm (06 §2.2 item 4).
                        if is_empty_list(&arm.value) {
                            continue;
                        }
                        self.action(&arm.value, slot, &mut arm_cx, false);
                    }
                }
                n if n.is_action() => self.action_node(value, n, slot, cx, in_list),
                _ => {
                    let what = if value.is_none() { "`none`" } else { "A value" };
                    self.report(
                        "D2707",
                        format!("{what} is not an action; an action slot holds actions."),
                        At::Value(value),
                    );
                }
            },
            Value::None => {
                self.report("D2707", "`none` is not an action; leave the line out instead.", At::Value(value))
            }
            _ => self.report(
                "D2707",
                "A value is not an action; an action slot holds actions.",
                At::Value(value),
            ),
        }
    }

    fn action_list(&mut self, at: &Value, items: &[Value], slot: Slot, cx: &mut Cx, in_list: bool) {
        if in_list {
            self.report("D2707", "A list cannot stand directly inside an action list.", At::Value(at));
            return;
        }
        if items.is_empty() {
            self.report("D3306", "An empty action list does nothing.", At::Value(at));
            return;
        }
        let mark = self.locals.len();
        let mut inner = cx.clone();
        for item in items {
            self.action(item, slot, &mut inner, true);
        }
        self.close_lets(mark, at);
        // Lets end with the list; facts written in it stay dropped.
        cx.facts = inner.facts;
    }

    /// Reports `let`s never read (D2105) and drops them.
    fn close_lets(&mut self, mark: usize, _at: &Value) {
        let closed: Vec<super::Local> = self.locals.drain(mark.min(self.locals.len())..).collect();
        for local in closed {
            if local.kind == LocalKind::Let && !local.read {
                let at = local.at.map_or(At::Line, At::Here);
                self.report("D2105", format!("`${}` is never read.", local.name), at);
            }
        }
    }

    fn action_node(&mut self, at: &Value, node: &Node, slot: Slot, cx: &mut Cx, in_list: bool) {
        match node {
            Node::Set { target, value } => {
                let ty = self.lvalue(target, cx);
                self.write_value(value, &ty, cx);
                self.invalidate(target, cx);
            }
            Node::Let { name, value } => {
                self.declare_local(name, at, cx);
                let before = self.unresolved;
                let ty = self.write_value(value, &Type::Any, cx);
                let unresolved = self.unresolved != before;
                let ty = if matches!(ty, Type::Never) { Type::Any } else { ty };
                if in_list {
                    self.push_local(name.clone(), ty, LocalKind::Let, unresolved);
                    let location = self.locate(At::Value(at));
                    if let Some(local) = self.locals.last_mut() {
                        local.at = location;
                    }
                } else {
                    // A `let` that is no list item is visible nowhere (06 §2.2 item 3).
                    self.report(
                        "D2105",
                        format!("`${name}` is never read: a `let` outside a list is visible nowhere."),
                        At::Value(at),
                    );
                }
            }
            Node::Toggle { target, item } => {
                let ty = self.lvalue(target, cx);
                match item {
                    None => {
                        if ty != Type::Any && !self.assignable(&Type::Boolean, &ty) {
                            self.report(
                                "D2406",
                                format!("`toggle` flips a `boolean`, not a `{ty}`."),
                                At::Value(target),
                            );
                        }
                    }
                    Some(item) => match self.list_element(&ty.non_optional()) {
                        Some(element) => {
                            self.expr(item, Some(&element), cx);
                        }
                        None => {
                            self.expr(item, None, cx);
                            if ty != Type::Any {
                                self.report(
                                    "D2406",
                                    format!("`toggle … in` needs a list, not a `{ty}`."),
                                    At::Value(target),
                                );
                            }
                        }
                    },
                }
                self.invalidate(target, cx);
            }
            Node::Increment { target, by } => {
                let ty = self.lvalue(target, cx);
                let base = ty.non_optional();
                match &base {
                    Type::Any => {}
                    Type::Number | Type::Length | Type::Angle => {
                        if let Some(by) = by {
                            self.expr(by, Some(&base), cx);
                        }
                    }
                    Type::Duration | Type::Time => match by {
                        Some(by) => {
                            self.expr(by, Some(&Type::Duration), cx);
                        }
                        None => self.report(
                            "D2501",
                            format!("`increment` of a `{base}` needs `by` a duration."),
                            At::Value(at),
                        ),
                    },
                    other => self.report(
                        "D2501",
                        format!("`increment` does not apply to `{other}`."),
                        At::Value(target),
                    ),
                }
                self.invalidate(target, cx);
            }
            Node::Add { value, target, at: position } => {
                let ty = self.lvalue(target, cx);
                match self.expand(&ty.non_optional()) {
                    Type::Any => {
                        self.expr(value, None, cx);
                    }
                    Type::List(element) => {
                        self.expr(value, Some(&element), cx);
                    }
                    Type::Text => {
                        self.expr(value, Some(&Type::Text), cx);
                    }
                    other => {
                        self.expr(value, None, cx);
                        self.report(
                            "D2406",
                            format!("`add` needs a list or a text, not a `{other}`."),
                            At::Value(target),
                        );
                    }
                }
                if let Some(position) = position {
                    self.expr(position, Some(&Type::Number), cx);
                }
                self.invalidate(target, cx);
            }
            Node::Remove { value, target } => {
                let ty = self.lvalue(target, cx);
                match self.expand(&ty.non_optional()) {
                    Type::Any => {
                        self.expr(value, None, cx);
                    }
                    Type::List(element) => {
                        self.expr(value, Some(&element), cx);
                    }
                    Type::Map(_) => {
                        self.expr(value, Some(&Type::Text), cx);
                    }
                    other => {
                        self.expr(value, None, cx);
                        self.report(
                            "D2406",
                            format!("`remove` needs a list or a map, not a `{other}`."),
                            At::Value(target),
                        );
                    }
                }
                self.invalidate(target, cx);
            }
            Node::Show { thing } | Node::Hide { thing } | Node::Focus { thing } => {
                if !thing.is_none() {
                    self.expr(thing, None, cx);
                }
            }
            Node::Scroll { thing, to, .. } => {
                self.expr(thing, None, cx);
                let ty = self.expr(to, None, cx);
                let ok = matches!(to, Value::Symbol(s) if matches!(&**s, "start" | "end"))
                    || ty == Type::Any
                    || self.is_thing(&ty)
                    || self.assignable(&ty, &Type::Named(TypeName::engine("Point")))
                    || ty == Type::Number;
                if !ok {
                    self.report(
                        "D2406",
                        format!(
                            "`scroll … to` takes `start`, `end`, a thing, a point or a number, not `{ty}`."
                        ),
                        At::Value(to),
                    );
                }
            }
            Node::Navigate { screen, arguments, .. } => {
                self.screen_target(at, screen.as_ref(), arguments.as_ref(), cx);
            }
            Node::Open { url, target, arguments } => {
                if *url {
                    self.expr(target, Some(&Type::Text), cx);
                } else {
                    let name = match target {
                        Value::Text(t) => Some(NameOrHole::Name(t.clone())),
                        Value::Expr(n) if matches!(&**n, Node::Hole) => Some(NameOrHole::Hole),
                        _ => None,
                    };
                    self.screen_target(at, name.as_ref(), arguments.as_ref(), cx);
                }
            }
            Node::Copy { value } => {
                let ty = self.expr(value, None, cx);
                let mut expanded = ty.clone();
                for _ in 0..16 {
                    let next = self.expand(&expanded.non_optional());
                    if next == expanded {
                        break;
                    }
                    expanded = next;
                }
                let copied = if let Type::Handle(inner) = &expanded { &**inner } else { &ty };
                let deferred = matches!(expanded, Type::Handle(_));
                self.record_copy(at, deferred);
                if !self.is_data_type(copied) {
                    self.report("D2705", format!("A `{ty}` value cannot be copied."), At::Value(value));
                }
            }
            Node::Invoke { target, arguments } => {
                self.invoke(at, target, arguments, cx);
            }
            Node::Cancel { handle } => {
                let ty = self.expr(handle, None, cx);
                if ty != Type::Any
                    && !matches!(self.expand(&ty.non_optional()), Type::Handle(_))
                    && ty != Type::None
                {
                    self.report(
                        "D2406",
                        format!("`cancel` takes a handle, not a `{ty}`."),
                        At::Value(handle),
                    );
                }
            }
            Node::Reload { source } => {
                if let NameOrHole::Name(name) = source
                    && !self.loose
                {
                    let ok =
                        matches!(self.lookup(name, cx), Some(Binding::Decl { kind: DeclKind::Source, .. }));
                    if !ok {
                        self.report(
                            "D2406",
                            format!("`reload` takes a `data.binding` source; `${name}` is not one."),
                            At::Value(at),
                        );
                    }
                }
            }
            Node::Emit { event, payload } => self.emit(at, event, payload.as_ref(), cx),
            Node::Undo { state } | Node::Redo { state } | Node::ClearHistory { state } => {
                if let NameOrHole::Name(name) = state {
                    self.history_target(at, name, cx);
                } else {
                    self.report("D6203", "Fill the hole `?` with a history state.", At::Value(at));
                }
            }
            Node::GroupHistory { state, key } => {
                if let NameOrHole::Name(name) = state {
                    self.history_target(at, name, cx);
                } else {
                    self.report("D6203", "Fill the hole `?` with a history state.", At::Value(at));
                }
                self.expr(key, None, cx);
            }
            Node::If { test, then, otherwise } => {
                self.test(test, cx);
                let facts = self.facts(test, cx);
                let mut then_cx = cx.with_facts(&facts.pos);
                self.action(then, slot, &mut then_cx, false);
                let mut after = merge_dropped(&cx.facts, &then_cx.facts);
                if let Some(otherwise) = otherwise {
                    let mut else_cx = cx.with_facts(&facts.neg);
                    self.action(otherwise, slot, &mut else_cx, false);
                    after = merge_dropped(&after, &else_cx.facts);
                }
                // Writes in either branch drop facts for the items after.
                cx.facts = after;
            }
            Node::Each { source, item, index, body } => {
                let before = self.unresolved;
                let ty = self.expr(source, None, cx);
                let (item_ty, index_ty) = match self.expand(&ty.non_optional()) {
                    Type::List(e) => (*e, Type::Number),
                    Type::Map(e) => (*e, Type::Text),
                    Type::Any => (Type::Any, Type::Any),
                    other => {
                        self.report(
                            "D2406",
                            format!("`each` needs a list or a map, not a `{other}`."),
                            At::Value(source),
                        );
                        (Type::Any, Type::Any)
                    }
                };
                let unresolved = self.unresolved != before;
                let mark = self.locals.len();
                self.declare_local(item, at, cx);
                self.push_local(item.clone(), item_ty, LocalKind::Each, unresolved);
                if let Some(index) = index {
                    self.declare_local(index, at, cx);
                    self.push_local(index.clone(), index_ty, LocalKind::Each, unresolved);
                }
                // Facts about paths the body writes do not hold in it.
                let mut body_cx = cx.clone();
                self.quiet += 1;
                let mut probe = cx.clone();
                self.action(body, slot, &mut probe, false);
                self.quiet -= 1;
                body_cx.facts = merge_dropped(&cx.facts, &probe.facts);
                self.action(body, slot, &mut body_cx, false);
                self.locals.truncate(mark);
                cx.facts = body_cx.facts;
            }
            Node::Timer { op, delay, body } => {
                self.expr(delay, Some(&Type::Duration), cx);
                let mut body_cx = cx.clone();
                body_cx.facts = Rc::new(Default::default());
                let deferred = Slot { deferred: true, ..slot };
                self.action(body, deferred, &mut body_cx, false);
                let _ = op;
            }
            _ => {}
        }
    }

    /// The right side of `set` and `let`: a value, or `invoke`, `after` and
    /// `every`, which give handles (06 §2.1 item 4).
    fn write_value(&mut self, value: &Value, target: &Type, cx: &mut Cx) -> Type {
        match value.as_node() {
            Some(Node::Invoke { target: t, arguments }) => {
                let ty = self.invoke(value, t, arguments, cx);
                self.fit(&ty, target, value)
            }
            Some(Node::Timer { op: TimerOp::After | TimerOp::Every, delay, body }) => {
                self.expr(delay, Some(&Type::Duration), cx);
                let mut body_cx = cx.clone();
                body_cx.facts = Rc::new(Default::default());
                self.action(body, Slot { deferred: true, ..Slot::default() }, &mut body_cx, false);
                let ty = Type::Handle(Box::new(Type::None));
                self.fit(&ty, target, value)
            }
            Some(n) if n.is_action() => {
                self.report(
                    "D2707",
                    "The right side of `set` or `let` is a value, or `invoke`, `after` or `every`.",
                    At::Value(value),
                );
                Type::Any
            }
            _ => {
                if matches!(target, Type::Any) {
                    self.expr(value, None, cx)
                } else {
                    self.expr(value, Some(target), cx)
                }
            }
        }
    }

    /// Drops the facts a write to `target` breaks (05 §8.5 item 4).
    fn invalidate(&mut self, target: &Value, cx: &mut Cx) {
        if let Some(path) = lvalue_root_path(target) {
            cx.facts = drop_facts(&cx.facts, &path);
        }
    }

    /// Checks a write target and returns the type written there.
    pub(crate) fn lvalue(&mut self, target: &Value, cx: &Cx) -> Type {
        let mut root = target;
        while let Some(
            Node::Member { target: t, .. } | Node::Index { target: t, .. } | Node::Select { target: t, .. },
        ) = root.as_node()
        {
            root = t;
        }
        let mut writable = true;
        match root.as_node() {
            Some(Node::Hole) => {
                self.report("D6203", "Fill the hole `?` with a target.", At::Value(root));
                return Type::Any;
            }
            Some(Node::Var { name }) => {
                if let Some(binding) = self.lookup(name, cx) {
                    let why = match binding {
                        Binding::Local { kind: LocalKind::Let, .. } => Some("a `let` local is immutable"),
                        Binding::Local { kind: LocalKind::Lambda, .. } => {
                            Some("a lambda parameter cannot be written")
                        }
                        Binding::Local { kind: LocalKind::Each, .. } => {
                            Some("an `each` alias cannot be written")
                        }
                        Binding::Alias { .. } => Some("a `structure.each` alias cannot be written"),
                        Binding::Decl { kind: DeclKind::Derived, .. } => {
                            Some("a derived state is computed, not written")
                        }
                        Binding::Decl { kind: DeclKind::Parameter, bind: false, .. } => {
                            Some("a parameter without `bind` is read-only")
                        }
                        Binding::Decl { kind: DeclKind::Source, .. } => {
                            let writes_value = source_value_write(target);
                            (!writes_value).then_some("a source is written only through its `.value`")
                        }
                        _ => None,
                    };
                    if let Some(why) = why {
                        writable = false;
                        self.report(
                            "D2706",
                            format!("`${name}` cannot be written: {why}."),
                            At::Value(target),
                        );
                    }
                }
            }
            _ => {}
        }
        // The type written is the last step's declared type, through
        // optional links (05 §9 item 4); narrowing never applies to it.
        let declared = Cx { facts: Rc::new(Default::default()), ..cx.clone() };
        self.lvalue_type(target, &declared, cx, writable)
    }

    fn lvalue_type(&mut self, target: &Value, declared: &Cx, read: &Cx, writable: bool) -> Type {
        match target.as_node() {
            Some(Node::Member { target: t, name }) => {
                let base = self.lvalue_type(t, declared, read, writable);
                let Some(view) = base.receiver_in(self.types) else {
                    self.note_unresolved();
                    return Type::Any;
                };
                let source_value = name.as_ref() == "value"
                    && matches!(t.as_node(), Some(Node::Var { name })
                    if matches!(self.lookup(name, declared), Some(Binding::Decl { kind: DeclKind::Source, .. })));
                if writable
                    && (matches!(view.base, Type::File | Type::Handle(_))
                        || matches!(view.base, Type::Source(_)) && !source_value)
                {
                    self.report(
                        "D2706",
                        "This reference's fields are read-only; write its owning cell instead.",
                        At::Value(target),
                    );
                    return Type::Any;
                }
                // Writes use the last declared field/element type; the
                // receiver's optional links never make it optional.
                match view.base {
                    Type::Map(element) => *element,
                    _ => self.field(target, &view.present, name),
                }
            }
            Some(Node::Index { target: t, index }) => {
                let base = self.lvalue_type(t, declared, read, writable);
                let Some(view) = base.receiver_in(self.types) else {
                    self.note_unresolved();
                    self.expr(index, None, read);
                    return Type::Any;
                };
                match view.base {
                    Type::List(e) => {
                        self.index_operand(index, &Type::Number, read);
                        *e
                    }
                    Type::Map(e) => {
                        self.index_operand(index, &Type::Text, read);
                        *e
                    }
                    Type::Any => {
                        self.expr(index, None, read);
                        Type::Any
                    }
                    other => {
                        self.expr(index, None, read);
                        self.report(
                            "D2506",
                            format!("A `{other}` value cannot be indexed."),
                            At::Value(target),
                        );
                        Type::Any
                    }
                }
            }
            Some(Node::Select { target: base, field, value, tree }) => {
                let ty = self.lvalue_type(base, declared, read, writable);
                self.select_from_type(target, &ty, field, value, *tree, read).non_optional()
            }
            _ => self.expr(target, None, declared),
        }
    }

    fn screen_target(&mut self, at: &Value, screen: Option<&NameOrHole>, arguments: Option<&Value>, cx: &Cx) {
        let Some(NameOrHole::Name(name)) = screen else {
            if let Some(args) = arguments {
                self.expr(args, None, cx);
            }
            return;
        };
        if self.loose {
            if let Some(args) = arguments {
                self.expr(args, None, cx);
            }
            return;
        }
        let in_screen = cx
            .site
            .and_then(|s| self.model?.tree(s.tree))
            .is_some_and(|t| t.kind == crate::syntax::document::FileKind::Screen);
        if !in_screen {
            self.report("D3006", format!("Only a screen subtree can name screen `{name}`."), At::Value(at));
        }
        let Some(index) = self.model.and_then(|m| m.screen(name)) else {
            if !self.model.is_some_and(|m| m.template(name).is_none() && m.screen_may_be_unparsed(name)) {
                self.report("D2406", format!("`{name}` is not a screen of this package."), At::Value(at));
            }
            if let Some(args) = arguments {
                self.expr(args, None, cx);
            }
            return;
        };
        self.arguments_record(at, index, arguments, cx);
    }

    /// `invoke`; returns the type of its handle (06 §2.6).
    fn invoke(&mut self, at: &Value, target: &NameOrHole, arguments: &[(Rc<str>, Value)], cx: &Cx) -> Type {
        let NameOrHole::Name(name) = target else {
            if matches!(target, NameOrHole::Hole) {
                self.report("D6203", "Fill the hole `?` with what to invoke.", At::Value(at));
            }
            for (_, v) in arguments {
                self.expr(v, None, cx);
            }
            return Type::Any;
        };
        if name.starts_with("system.") {
            let Some(entry) = schema::request(name) else {
                self.report("D2102", format!("`{name}` is not a system request."), At::Value(at));
                return Type::Any;
            };
            let Some(overload) = entry.ty.and_then(super::sig::signatures).and_then(|mut o| o.pop()) else {
                return Type::Any;
            };
            for (arg, value) in arguments {
                match overload.params.iter().find(|p| p.name == *arg) {
                    Some(p) => {
                        if let super::sig::SigType::Plain(t) = &p.ty {
                            self.expr(value, Some(t), cx);
                        }
                    }
                    None => {
                        self.report("D3009", format!("`{name}` has no parameter `{arg}`."), At::Value(value));
                        self.expr(value, None, cx);
                    }
                }
            }
            for p in &overload.params {
                if p.default.is_none() && !arguments.iter().any(|(a, _)| *a == p.name) {
                    let optional = matches!(&p.ty, super::sig::SigType::Plain(t) if t.is_optional());
                    if !optional {
                        self.report(
                            "D3001",
                            format!("`{name}` needs the argument `{}`.", p.name),
                            At::Value(at),
                        );
                    }
                }
            }
            return Type::Handle(Box::new(overload.result.clone()));
        }
        let in_screen = cx
            .site
            .and_then(|s| self.model?.tree(s.tree))
            .is_some_and(|t| t.kind == crate::syntax::document::FileKind::Screen);
        if !self.loose && !in_screen {
            self.report(
                "D3006",
                format!("Only a screen subtree can invoke contract member `{name}`."),
                At::Value(at),
            );
        }
        // The member (D4009), its arguments (D4010 and their types) and its
        // result type, when the contract declares it.
        match self.contract_call(at, name, arguments, false, cx) {
            Some(result) if result != Type::Any => Type::Handle(Box::new(result)),
            _ => Type::Any,
        }
    }

    fn emit(&mut self, at: &Value, event: &NameOrHole, payload: Option<&Value>, cx: &Cx) {
        let NameOrHole::Name(name) = event else {
            self.report("D6203", "Fill the hole `?` with an event.", At::Value(at));
            if let Some(p) = payload {
                self.expr(p, None, cx);
            }
            return;
        };
        let resolved = match (self.loose, cx.site) {
            (false, Some(site)) => self.custom_event(site, name, false, At::Value(at)),
            _ => None,
        };
        let Some(resolved) = resolved else {
            if let Some(p) = payload {
                self.expr(p, None, cx);
            }
            return;
        };
        match (self.event_payload(&resolved), payload) {
            (Some(ty), Some(p)) => {
                if let (Some(fields), Some(entries)) = (self.record_fields(&ty), record_entries(p)) {
                    self.record_fields_check(p, &entries, &fields, &ty, cx);
                } else {
                    self.expr(p, Some(&ty), cx);
                }
            }
            (Some(ty), None) => {
                if self.record_fields(&ty).is_some_and(|f| f.iter().any(|f| !f.ty.is_optional_in(self.types)))
                {
                    self.report(
                        "D2407",
                        format!("`{name}` carries a `{ty}` payload; write it after the name."),
                        At::Value(at),
                    );
                }
            }
            (None, Some(p)) => {
                self.report("D2406", format!("`{name}` has no payload."), At::Value(p));
                self.expr(p, None, cx);
            }
            (None, None) => {}
        }
    }

    fn history_target(&mut self, at: &Value, name: &str, cx: &Cx) {
        if self.loose {
            return;
        }
        let binding = self.lookup(name, cx);
        self.record_binding(at, binding.as_ref());
        let Some(Binding::Decl { site, kind: DeclKind::Local, .. }) = binding else {
            self.report(
                "D3112",
                format!("`${name}` is not a `state.local` in a `state.history`."),
                At::Value(at),
            );
            return;
        };
        let listed = self
            .model
            .and_then(|m| m.thing(site.tree, site.thing))
            .and_then(|t| t.thing.property("state.history"))
            .and_then(|m| m.value.as_node())
            .is_some_and(
                |n| matches!(n, Node::Declarations { entries } if entries.iter().any(|e| &*e.name == name)),
            );
        if !listed {
            self.report("D3112", format!("`${name}` is in no `state.history` value."), At::Value(at));
        }
    }
}

fn is_empty_list(value: &Value) -> bool {
    match value {
        Value::List(items) => items.is_empty(),
        Value::Expr(node) => matches!(&**node, Node::List { items } if items.is_empty()),
        _ => false,
    }
}

fn record_entries(value: &Value) -> Option<Vec<(Rc<str>, Value)>> {
    match value {
        Value::Record(record) => Some(record.entries().to_vec()),
        Value::Expr(node) => match &**node {
            Node::Record { entries } => Some(entries.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// The narrowable path an lvalue writes under (`$a.b` of `$a.b[0].c`).
fn lvalue_root_path(target: &Value) -> Option<String> {
    let mut at = target;
    loop {
        if let Some(path) = narrow_path(at) {
            return Some(path);
        }
        match at.as_node()? {
            Node::Index { target, .. } | Node::Select { target, .. } | Node::Member { target, .. } => {
                at = target
            }
            _ => return None,
        }
    }
}

/// Whether a write to a source goes through its `.value`.
fn source_value_write(target: &Value) -> bool {
    let mut at = target;
    let mut last_member: Option<&str> = None;
    while let Some(node) = at.as_node() {
        match node {
            Node::Member { target, name } => {
                last_member = Some(name);
                at = target;
            }
            Node::Index { target, .. } | Node::Select { target, .. } => {
                last_member = None;
                at = target;
            }
            _ => break,
        }
    }
    last_member == Some("value")
}

/// The facts of `base` that `after` no longer has: a write in a branch
/// drops them after the branch too.
fn merge_dropped(base: &super::Facts, after: &super::Facts) -> super::Facts {
    let kept: std::collections::BTreeMap<String, super::Narrow> =
        base.iter().filter(|(k, _)| after.contains_key(*k)).map(|(k, v)| (k.clone(), v.clone())).collect();
    Rc::new(kept)
}
