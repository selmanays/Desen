//! Action values (spec 06 §2): items run in order and every write is seen at
//! once by the next item. A failure returns the error; the caller rolls the
//! savepoint back (07 §4.3).

use std::collections::BTreeMap;
use std::rc::Rc;

use super::dispatch;
use super::evaluate::{self, Step};
use super::scope::{Cx, Scope, VarRef};
use super::world::{CopyId, G, LayerKind, NodeKind, Payload, Rename, Site};
use crate::compile::Program;
use crate::eval::select::{self, LocationStep};
use crate::eval::{EvalError, EvalResult, Locals};
use crate::reactive::NodeId;
use crate::syntax::node::Node;
use crate::types::Type;
use crate::value::{Record, Value};

/// Nesting of action values and lvalues the interpreter follows.
const MAX_DEPTH: u32 = 256;

#[derive(Clone, Copy, PartialEq, Eq)]
enum WriteOrigin {
    Authored,
    Synchronization,
}

pub(crate) struct Run<'p> {
    pub site: Site,
    pub event: Option<&'p Payload>,
}

/// The `invoke`, `after` or `every` node on the right side of `set` or
/// `let`.
fn handle_maker(value: &Value) -> Option<&Node> {
    value.as_node().filter(|n| matches!(n, Node::Invoke { .. } | Node::Timer { .. }))
}

/// An action this engine build does not run. Loading rejects a package
/// whose code has one (`compile::support`), so a program never gets here.
fn not_implemented(action: &str) -> EvalError {
    EvalError::not_implemented(&format!("The action `{action}`"))
}

impl Run<'_> {
    fn scope<'s, 'a>(&'s self, cx: &'s mut Cx<'a>, g: &'s mut G) -> Scope<'s, 'a> {
        Scope { cx, g, site: self.site, event: self.event, tokens: Default::default() }
    }

    fn eval(&self, cx: &mut Cx<'_>, g: &mut G, locals: &mut Locals, value: &Value) -> EvalResult<Value> {
        if let Some(Node::Invoke { target, arguments }) = handle_maker(value) {
            cx.w.step(1)?;
            return self.invoke(cx, g, locals, target, arguments);
        }
        if let Some(node @ Node::Timer { .. }) = handle_maker(value) {
            cx.w.step(1)?;
            return self.timer(cx, g, locals, node, 0);
        }
        if !matches!(value, Value::Expr(_)) {
            return Ok(value.clone());
        }
        let mut scope = self.scope(cx, g);
        evaluate::value(value, locals, &mut scope)
    }

    fn invoke(
        &self,
        cx: &mut Cx<'_>,
        g: &mut G,
        locals: &mut Locals,
        target: &crate::syntax::node::NameOrHole,
        arguments: &[(Rc<str>, Value)],
    ) -> EvalResult<Value> {
        let mut args = Record::new();
        for (name, argument) in arguments.iter() {
            args.insert(name.clone(), self.eval(cx, g, locals, argument)?);
        }
        super::requests::invoke(cx, g, self.site, target, args)
    }

    fn timer(
        &self,
        cx: &mut Cx<'_>,
        g: &mut G,
        locals: &mut Locals,
        node: &Node,
        depth: u32,
    ) -> EvalResult<Value> {
        let Node::Timer { op, delay, body } = node else {
            return Err(EvalError::new("R7005", "The deferred action has no timer body."));
        };
        let Value::Duration(delay) = self.eval(cx, g, locals, delay)? else {
            return Err(EvalError::new("R7006", "A timer delay must be a duration."));
        };
        let key = if matches!(
            op,
            crate::syntax::node::TimerOp::Debounce | crate::syntax::node::TimerOp::Throttle
        ) {
            Some(super::clocks::timer_key(cx, self.site, node)?)
        } else {
            None
        };
        let action = super::clocks::TimerAction {
            site: self.site,
            op: *op,
            delay,
            key,
            body: body.clone(),
            locals: locals.clone(),
            event: self.event.cloned(),
        };
        let (value, inline) = super::clocks::schedule(cx, g, action)?;
        if inline {
            let mut captured = locals.clone();
            self.run(cx, g, &mut captured, body, depth + 1)?;
        }
        Ok(value)
    }

    /// Runs an action slot's value.
    pub fn run(
        &self,
        cx: &mut Cx<'_>,
        g: &mut G,
        locals: &mut Locals,
        value: &Value,
        depth: u32,
    ) -> EvalResult<()> {
        if depth > MAX_DEPTH {
            return Err(EvalError::new("R7008", "Actions nest too deeply."));
        }
        match value {
            Value::List(items) => self.list(cx, g, locals, items, depth),
            Value::Symbol(word) => {
                match &**word {
                    "stop" => cx.w.flags.stop = true,
                    "prevent" => cx.w.flags.prevent = true,
                    "close" => super::navigation::close(cx, self.site),
                    _ => return Err(EvalError::new("D2707", format!("`{word}` is not an action."))),
                }
                cx.w.flags.acted = true;
                cx.w.step(1)
            }
            Value::Expr(node) => self.node(cx, g, locals, node, depth),
            // `none` and other plain values are not actions (D2707).
            _ => Ok(()),
        }
    }

    fn list(
        &self,
        cx: &mut Cx<'_>,
        g: &mut G,
        locals: &mut Locals,
        items: &[Value],
        depth: u32,
    ) -> EvalResult<()> {
        let mark = locals.depth();
        locals.push_frame();
        let result = items.iter().try_for_each(|item| self.run(cx, g, locals, item, depth + 1));
        locals.truncate(mark);
        result
    }

    fn node(
        &self,
        cx: &mut Cx<'_>,
        g: &mut G,
        locals: &mut Locals,
        node: &Node,
        depth: u32,
    ) -> EvalResult<()> {
        match node {
            Node::List { items } => return self.list(cx, g, locals, items, depth),
            Node::If { test, then, otherwise } => {
                cx.w.step(1)?;
                let holds = {
                    let mut scope = self.scope(cx, g);
                    evaluate::test(test, locals, &mut scope)?
                };
                return match (holds, otherwise) {
                    (true, _) => self.run(cx, g, locals, then, depth + 1),
                    (false, Some(otherwise)) => self.run(cx, g, locals, otherwise, depth + 1),
                    (false, None) => Ok(()),
                };
            }
            Node::Match { arms, .. } => {
                let arm = {
                    let mut scope = self.scope(cx, g);
                    evaluate::match_arm(node, locals, &mut scope)?
                };
                return match arm.and_then(|i| arms.get(i)) {
                    Some(arm) => self.run(cx, g, locals, &arm.value, depth + 1),
                    None => Ok(()),
                };
            }
            Node::Each { source, item, index, body } => {
                cx.w.step(1)?;
                let items: Vec<(Value, Value)> = match self.eval(cx, g, locals, source)? {
                    Value::None => Vec::new(),
                    Value::List(items) => {
                        items.iter().enumerate().map(|(i, v)| (v.clone(), Value::Number(i as f64))).collect()
                    }
                    Value::Record(map) => {
                        map.iter().map(|(k, v)| (v.clone(), Value::Text(k.clone()))).collect()
                    }
                    other => {
                        return Err(EvalError::new(
                            "R7006",
                            format!("`each` needs a list or map, not {other:?}."),
                        ));
                    }
                };
                for (value, key) in items {
                    cx.w.step(1)?;
                    let mark = locals.depth();
                    locals.push_frame();
                    locals.bind(item.clone(), value);
                    if let Some(index) = index {
                        locals.bind(index.clone(), key);
                    }
                    let result = self.run(cx, g, locals, body, depth + 1);
                    locals.truncate(mark);
                    result?;
                }
                return Ok(());
            }
            _ => {}
        }
        if !node.is_action() {
            // An expression in an action slot is a check error (D2707).
            return Err(EvalError::new("D2707", format!("`{}` is not an action.", node.op())));
        }
        cx.w.step(1)?;
        cx.w.flags.acted = true;
        match node {
            Node::Let { name, value } => {
                let value = self.eval(cx, g, locals, value)?;
                locals.bind(name.clone(), value);
                Ok(())
            }
            Node::Copy { value } => {
                let value = self.eval(cx, g, locals, value)?;
                super::requests::copy(cx, self.site, value)
            }
            Node::Undo { state } | Node::Redo { state } | Node::ClearHistory { state } => {
                let crate::syntax::node::NameOrHole::Name(name) = state else {
                    return Err(EvalError::new("D6203", "An unfilled hole `?` has no value."));
                };
                let cell =
                    self.scope(cx, g).find_var(name).filter(|cell| cx.w.history.contains(*cell)).ok_or_else(
                        || EvalError::new("D3112", format!("`${name}` is in no `state.history` value.")),
                    )?;
                if matches!(node, Node::ClearHistory { .. }) {
                    super::history::clear_cell(cx.w, g, cell);
                } else {
                    super::history::undo_cell(cx.w, g, cell, matches!(node, Node::Redo { .. }));
                }
                Ok(())
            }
            Node::GroupHistory { state, key } => {
                let crate::syntax::node::NameOrHole::Name(name) = state else {
                    return Err(EvalError::new("D6203", "An unfilled hole `?` has no value."));
                };
                let key = self.eval(cx, g, locals, key)?;
                let cell =
                    self.scope(cx, g).find_var(name).filter(|cell| cx.w.history.contains(*cell)).ok_or_else(
                        || EvalError::new("D3112", format!("`${name}` is in no `state.history` value.")),
                    )?;
                super::history::group_cell(cx.w, g, cell, key);
                Ok(())
            }
            Node::Set { target, value } => {
                let target = self.lvalue(cx, g, locals, target)?;
                let value = self.eval(cx, g, locals, value)?;
                let program = cx.w.program.clone();
                let types = program.asset_types(cx.w.site_def(self.site));
                self.write(cx, g, target, WriteOrigin::Authored, &mut |_, ty| match ty {
                    Some(ty) => evaluate::convert(value.clone(), ty, &types),
                    None => Ok(value.clone()),
                })
            }
            Node::Add { value, target, at } => {
                let target = self.lvalue(cx, g, locals, target)?;
                let value = self.eval(cx, g, locals, value)?;
                let at = match at {
                    Some(at) => Some(self.eval(cx, g, locals, at)?),
                    None => None,
                };
                self.write(cx, g, target, WriteOrigin::Authored, &mut |current, _| {
                    add(current, value.clone(), at.as_ref())
                })
            }
            Node::Remove { value, target } => {
                let target = self.lvalue(cx, g, locals, target)?;
                let value = self.eval(cx, g, locals, value)?;
                self.write(cx, g, target, WriteOrigin::Authored, &mut |current, _| remove(current, &value))
            }
            Node::Toggle { target, item } => {
                let target = self.lvalue(cx, g, locals, target)?;
                let item = match item {
                    Some(item) => Some(self.eval(cx, g, locals, item)?),
                    None => None,
                };
                self.write(cx, g, target, WriteOrigin::Authored, &mut |current, _| {
                    toggle(current, item.as_ref())
                })
            }
            Node::Increment { target, by } => {
                let target = self.lvalue(cx, g, locals, target)?;
                let by = match by {
                    Some(by) => Some(self.eval(cx, g, locals, by)?),
                    None => None,
                };
                self.write(cx, g, target, WriteOrigin::Authored, &mut |current, _| {
                    increment(current, by.as_ref())
                })
            }
            Node::Emit { event, payload } => {
                let crate::syntax::node::NameOrHole::Name(name) = event else {
                    return Err(EvalError::new("D6203", "An unfilled hole `?` has no value."));
                };
                let payload = match payload {
                    Some(payload) => self.eval(cx, g, locals, payload)?,
                    None => Value::None,
                };
                dispatch::emit(cx, g, self.site, name, payload)
            }
            Node::Show { thing } | Node::Hide { thing } => {
                let show = matches!(node, Node::Show { .. });
                let target = self.eval(cx, g, locals, thing)?;
                self.visibility(cx, g, &target, show);
                Ok(())
            }
            Node::Invoke { target, arguments } => {
                self.invoke(cx, g, locals, target, arguments)?;
                Ok(())
            }
            Node::Cancel { handle } => {
                let value = self.eval(cx, g, locals, handle)?;
                super::requests::cancel(cx, g, value)
            }
            Node::Focus { thing } => {
                use super::world::{FocusOperand, FocusRequest};
                let target = match thing.as_node() {
                    Some(Node::Thing { name, keys }) => {
                        let keys: EvalResult<Vec<Value>> =
                            keys.iter().map(|key| self.eval(cx, g, locals, key)).collect();
                        super::names::freeze(cx.w, self.site, name, &keys?)
                            .map_or(FocusOperand::Missing, FocusOperand::Named)
                    }
                    Some(Node::ThingId { id }) => match self.eval(cx, g, locals, id)? {
                        Value::Text(id) => {
                            let mut ancestors = Vec::new();
                            let mut at = cx.w.site_thing(self.site);
                            while let Some(thing) = at {
                                ancestors.push(thing);
                                at = cx.w.thing(thing).and_then(|thing| thing.parent);
                            }
                            FocusOperand::Identity { id, ancestors }
                        }
                        _ => FocusOperand::Missing,
                    },
                    _ if thing.is_none() => FocusOperand::Clear,
                    _ => match self.eval(cx, g, locals, thing)? {
                        Value::Thing(thing) => FocusOperand::Thing(thing),
                        _ => FocusOperand::Missing,
                    },
                };
                let request = FocusRequest { target, origin: cx.w.site_origin(self.site) };
                if let Some(task) = cx.w.task.as_mut() {
                    task.effects.push(super::world::Effect::Focus(request));
                }
                Ok(())
            }
            Node::Open { url: false, target, arguments } => {
                let Value::Text(name) = target else {
                    return Err(EvalError::new("D6203", "The overlay target is an unfilled hole."));
                };
                let screen =
                    cx.w.program
                        .screens
                        .get(name)
                        .copied()
                        .ok_or_else(|| EvalError::new("R7101", "No such overlay screen."))?;
                let arguments = match arguments {
                    Some(value) => match self.eval(cx, g, locals, value)? {
                        Value::Record(arguments) => (*arguments).clone(),
                        _ => return Err(EvalError::new("R7006", "Overlay arguments must be a record.")),
                    },
                    None => Record::new(),
                };
                super::navigation::open(cx, g, screen, arguments)
            }
            Node::Open { url: true, target, .. } => {
                let value = self.eval(cx, g, locals, target)?;
                let Value::Text(url) = value else {
                    return Err(EvalError::new("R7006", "An external URL must be text."));
                };
                let allowed = url.split_once(':').is_some_and(|(scheme, _)| {
                    ["https", "mailto", "tel"].iter().any(|s| scheme.eq_ignore_ascii_case(s))
                });
                if cx.w.requests.system_allowed == Some(false) {
                    cx.w.report(
                        "R7102",
                        "The embedded package denies opening external URLs.".into(),
                        Some(cx.w.site_origin(self.site)),
                    );
                } else if !allowed || !super::requests::activation(cx.w) {
                    cx.w.report(
                        "R7102",
                        "Opening this URL requires an allowed scheme and a gesture chain.".into(),
                        Some(cx.w.site_origin(self.site)),
                    );
                } else if let Some(task) = &mut cx.w.task {
                    task.effects.push(super::world::Effect::Request(desen_frame::Request::OpenUrl {
                        url: url.to_string(),
                    }));
                }
                Ok(())
            }
            Node::Navigate { screen, arguments, replace, back } => {
                let target = if *back {
                    None
                } else {
                    match screen {
                        Some(crate::syntax::node::NameOrHole::Name(name)) => {
                            cx.w.program.screens.get(name).copied()
                        }
                        _ => return Err(EvalError::new("R7101", "Navigation has no screen target.")),
                    }
                };
                let args = match arguments {
                    Some(value) => match self.eval(cx, g, locals, value)? {
                        Value::Record(args) => (*args).clone(),
                        _ => return Err(EvalError::new("R7006", "Navigation arguments must be a record.")),
                    },
                    None => Record::new(),
                };
                super::navigation::request(cx, g, target, args, *replace)
            }
            Node::Reload { source: crate::syntax::node::NameOrHole::Name(name) } => {
                let mut scope = super::scope::Scope {
                    cx,
                    g,
                    site: self.site,
                    event: self.event,
                    tokens: Default::default(),
                };
                let cell = scope
                    .find_var(name)
                    .ok_or_else(|| EvalError::new("R7006", "Reload needs a data source."))?;
                super::sources::reload(scope.cx, scope.g, cell)
            }
            // `scroll`, `open` and the timers.
            Node::Timer { .. } => self.timer(cx, g, locals, node, depth).map(|_| ()),
            other => Err(not_implemented(other.op())),
        }
    }

    /// `show t` and `hide t` (06 §2.5): write the target's visibility
    /// override. A missing target (R7104) or one whose visibility is an
    /// expression (R7106) is left alone.
    fn visibility(&self, cx: &mut Cx<'_>, g: &mut G, target: &Value, show: bool) {
        let origin = cx.w.site_origin(self.site);
        let r = match target {
            Value::Thing(r) if cx.w.is_mounted(*r) => *r,
            _ => {
                let word = if show { "show" } else { "hide" };
                cx.w.report("R7104", format!("`{word}` has no mounted target."), Some(origin));
                return;
            }
        };
        if let Some((_, Value::Expr(_))) =
            super::props::winning_line(cx, g, r, crate::leaf!("existence.visible"))
        {
            cx.w.report(
                "R7106",
                "The target's `existence.visible` is an expression, so `show` and `hide` do nothing."
                    .to_string(),
                Some(origin),
            );
            return;
        }
        if let Some(cell) = super::props::visibility_cell(cx, g, r) {
            g.write(cell, Value::Boolean(show));
        }
    }

    /// Resolves an lvalue (06 §2.4): the base `$x` and its steps, with the
    /// index and selector values evaluated left to right.
    fn lvalue(&self, cx: &mut Cx<'_>, g: &mut G, locals: &mut Locals, target: &Value) -> EvalResult<Target> {
        self.lvalue_inner(cx, g, locals, target, 0, true)
    }

    fn lvalue_inner(
        &self,
        cx: &mut Cx<'_>,
        g: &mut G,
        locals: &mut Locals,
        target: &Value,
        depth: u32,
        check_aliases: bool,
    ) -> EvalResult<Target> {
        let mut chain: Vec<&Node> = Vec::new();
        let mut at = target;
        let base = loop {
            let Some(node) = at.as_node() else {
                return Err(EvalError::new("D2706", "Only a `$x` path can be written."));
            };
            match node {
                Node::Var { name } => break name.clone(),
                Node::Member { target, .. } | Node::Index { target, .. } | Node::Select { target, .. } => {
                    chain.push(node);
                    at = target;
                }
                _ => return Err(EvalError::new("D2706", "Only a `$x` path can be written.")),
            }
            if chain.len() as u32 > MAX_DEPTH {
                return Err(EvalError::new("R7008", "The target nests too deeply."));
            }
        };
        let (cell, ty, mut steps) = self.base(cx, g, &base, depth, check_aliases)?;
        let mut path: Vec<Rc<str>> = vec![base.clone()];
        let mut plain_path = true;
        for node in chain.into_iter().rev() {
            let step = match node {
                Node::Member { name, .. } => Step::Field(name.clone()),
                Node::Index { index, .. } => Step::Index(self.eval(cx, g, locals, index)?),
                Node::Select { field, value, tree, .. } => {
                    let value = self.eval(cx, g, locals, value)?;
                    if *tree {
                        Step::Tree { field: field.clone(), value }
                    } else {
                        Step::Select { field: field.clone(), value }
                    }
                }
                _ => continue,
            };
            if plain_path {
                match &step {
                    Step::Field(name) => path.push(name.clone()),
                    _ => plain_path = false,
                }
            }
            steps.push(step);
        }
        if cx.w.requests.sources.contains(cell)
            && !matches!(steps.first(), Some(Step::Field(name)) if &**name == "value")
        {
            return Err(EvalError::new("D2706", "A source write must start at its value field."));
        }
        Ok(Target { cell, ty, steps, path })
    }

    /// The cell a written `$name` names, and the steps before the written
    /// ones for a `bind` parameter (03 §4.3).
    fn base(
        &self,
        cx: &mut Cx<'_>,
        g: &mut G,
        name: &str,
        depth: u32,
        check_aliases: bool,
    ) -> EvalResult<(NodeId, Option<Type>, Vec<Step>)> {
        if depth > MAX_DEPTH {
            return Err(EvalError::new("R7008", "`bind` parameters nest too deeply."));
        }
        let found = self.scope(cx, g).find_decl(name);
        match found {
            Some(VarRef::Local { node, ty }) => Ok((node, Some(ty), Vec::new())),
            Some(VarRef::BindCell { node, ty }) => Ok((node, Some(ty), Vec::new())),
            Some(VarRef::Derived(node)) if cx.w.requests.sources.contains(node) => {
                let ty = super::sources::record_type(cx.w, node);
                Ok((node, ty, Vec::new()))
            }
            Some(VarRef::BindArgument { copy, argument, .. }) => {
                let host = Run { site: Site::Copy(copy, super::world::LayerKind::Own), event: None };
                let mut locals = Locals::new();
                let target = host.lvalue_inner(cx, g, &mut locals, &argument, depth + 1, check_aliases)?;
                if check_aliases {
                    let guard = bind_alias_guard(cx, g, copy);
                    if let Some(guard) = guard {
                        let conflicts = cx.read(g, guard)?;
                        let Value::Record(conflicts) = conflicts else {
                            return Err(alias_error());
                        };
                        if conflicts.get(name) == Some(&Value::Boolean(true)) {
                            return Err(alias_error());
                        }
                    }
                }
                Ok((target.cell, target.ty_at_end(&cx.w.program), target.steps))
            }
            _ => Err(EvalError::new("D2706", format!("`${name}` cannot be written."))),
        }
    }

    /// Writes through a target: `f` gets the current value at the target
    /// (`None` for a map key being created) and its declared type.
    fn write(
        &self,
        cx: &mut Cx<'_>,
        g: &mut G,
        target: Target,
        origin: WriteOrigin,
        f: &mut Rewrite<'_>,
    ) -> EvalResult<()> {
        let program = cx.w.program.clone();
        let root = cx.read(g, target.cell)?;
        let leaf_type = target.ty.as_ref().and_then(|ty| type_along(&program, ty, &target.steps));
        let rename = rename_of(&program, &root, &target);
        let mut source_rename = None;
        let mut written = Value::None;
        let new = evaluate::update(&root, &target.steps, &mut |current| {
            let value = f(current, leaf_type.as_ref())?;
            written = value.clone();
            Ok(value)
        })?;
        if let Some((list, from)) = rename {
            let to = written;
            if to != from {
                // A rename to a key the list already holds is R7002.
                if list
                    .iter()
                    .any(|item| matches!(item, Value::Record(r) if r.get(target.key_field()) == Some(&to)))
                {
                    return Err(EvalError::new("R7002", "The key rename names a key the list already has."));
                }
                source_rename = Some((from.clone(), to.clone()));
                cx.w.rename_seq += 1;
                let seq = cx.w.rename_seq;
                cx.w.renames.push(Rename { seq, cell: target.cell, path: target.list_path(), from, to });
            }
        }
        let observed = if origin == WriteOrigin::Authored {
            super::media::authored_write(cx, g, &target, &root, &new)?
        } else {
            Vec::new()
        };
        // The next commit counts the state cell again by what changed since
        // it was last counted (07 §16): the first write since then keeps the
        // value it replaced.
        if cx.w.requests.sources.contains(target.cell) {
            let Value::Record(fields) = new else {
                return Err(EvalError::new("D2706", "A source is a record."));
            };
            let value = fields
                .get("value")
                .cloned()
                .ok_or_else(|| EvalError::new("R7006", "A data source has no value field."))?;
            super::sources::rewrite(cx, g, target.cell, value, source_rename)?;
            super::media::accept_write(cx, observed);
            return Ok(());
        }
        super::history::record(cx.w, g, target.cell, root.clone(), new.clone());
        cx.w.live.written.entry(target.cell).or_insert(root);
        g.write(target.cell, new);
        super::media::accept_write(cx, observed);
        Ok(())
    }
}

/// A lexical copy address precedes this cache node. Creating it performs
/// no value evaluation, source action, UID or ordering operation.
fn bind_alias_guard(cx: &mut Cx<'_>, g: &mut G, copy: CopyId) -> Option<NodeId> {
    if let Some(node) = cx.w.copy(copy)?.bind_aliases {
        return Some(node);
    }
    let (definition, is_root) = {
        let instance = cx.w.copy(copy)?;
        let slot = cx.w.slot(instance.slot)?;
        (slot.def, slot.parent.is_none())
    };
    super::mount::declared_params(&cx.w.program, definition, is_root)
        .iter()
        .filter(|param| param.bind)
        .nth(1)?;
    let node = cx.derived(g, NodeKind::BindAliases { copy });
    cx.w.copy_mut(copy)?.bind_aliases = Some(node);
    Some(node)
}

fn alias_error() -> EvalError {
    EvalError::new("R7002", "The bind argument overlaps another bind argument in this instance.")
}

/// Computes actual overlapping parameter names once per dependency change.
/// Forwarding resolves to the terminal cell; each write checks every
/// instance boundary on its way there. This computation bypasses its own
/// guard and records ordinary graph dependencies through the native scope.
pub(crate) fn bind_aliases(cx: &mut Cx<'_>, g: &mut G, copy: CopyId) -> EvalResult<Value> {
    let missing = || EvalError::new("R7011", "The bind instance no longer exists.");
    let program = cx.w.program.clone();
    let instance = cx.w.copy(copy).cloned().ok_or_else(missing)?;
    let (def_id, is_root) =
        cx.w.slot(instance.slot).map(|slot| (slot.def, slot.parent.is_none())).ok_or_else(missing)?;
    let def = program.def(def_id).ok_or_else(missing)?;
    let declared = super::mount::declared_params(&program, def_id, is_root);
    let host = Run { site: Site::Copy(copy, LayerKind::Own), event: None };
    let mut arguments = BTreeMap::new();
    for (name, argument) in &def.arguments {
        cx.w.step(1)?;
        arguments.insert(name.as_ref(), argument);
    }
    let mut occupied: BTreeMap<NodeId, BTreeMap<Vec<LocationStep>, usize>> = BTreeMap::new();
    let mut unresolved: BTreeMap<NodeId, usize> = BTreeMap::new();
    crate::eval::limits::check_entries(declared.len())?;
    let mut conflicts = vec![false; declared.len()];
    for (index, param) in declared.iter().enumerate() {
        cx.w.step(1)?;
        if !param.bind {
            continue;
        }
        let argument = arguments.get(param.name.as_ref());
        let (cell, path) = match argument {
            Some(argument) => {
                let target = host.lvalue_inner(cx, g, &mut Locals::new(), argument, 0, false)?;
                let path = if target.steps.is_empty() {
                    Some(Vec::new())
                } else {
                    let root = cx.read(g, target.cell)?;
                    select::location(&root, &target.steps, &mut |cost| cx.w.step(cost))?
                };
                (target.cell, path)
            }
            None => (*instance.params.get(&index).ok_or_else(missing)?, Some(Vec::new())),
        };
        let paths = occupied.entry(cell).or_default();
        if let Some(&owner) = unresolved.get(&cell) {
            conflicts[owner] = true;
            conflicts[index] = true;
            continue;
        }
        let Some(path) = path else {
            // A write to this same cell could create or retarget the
            // missing peer. Keep uncertainty explicit, rather than
            // inventing a physical path or authorizing an unsafe write.
            for &owner in paths.values() {
                cx.w.step(1)?;
                conflicts[owner] = true;
                conflicts[index] = true;
            }
            paths.clear();
            unresolved.insert(cell, index);
            continue;
        };
        let mut covered = false;
        for length in 0..=path.len() {
            cx.w.step(1)?;
            if let Some(&owner) = paths.get(&path[..length]) {
                conflicts[owner] = true;
                conflicts[index] = true;
                covered = true;
                break;
            }
        }
        if covered {
            continue;
        }
        // Retain only minimal prefixes. Previously covered owners are
        // already marked, so each active path is removed at most once.
        let mut descendants = Vec::new();
        cx.w.step(path.len() as u64)?;
        for (other, &owner) in paths.range(path.clone()..) {
            cx.w.step(1)?;
            if !other.starts_with(&path) {
                break;
            }
            cx.w.step(other.len() as u64)?;
            descendants.push(other.clone());
            conflicts[owner] = true;
            conflicts[index] = true;
        }
        for descendant in descendants {
            paths.remove(&descendant);
        }
        paths.insert(path, index);
    }
    let mut result = Record::new();
    for (param, overlaps) in declared.iter().zip(conflicts) {
        cx.w.step(1)?;
        if overlaps {
            result.insert(param.name.clone(), Value::Boolean(true));
        }
    }
    Ok(Value::record(result))
}

/// Whether a line's value is a writable lvalue at its site (schema/00
/// §9.2 item 2).
pub(crate) fn is_lvalue(scope: &Scope<'_, '_>, value: &Value) -> bool {
    let mut at = value;
    let mut first = None;
    loop {
        match at.as_node() {
            Some(Node::Var { name }) => {
                return match scope.find_decl(name) {
                    Some(VarRef::Local { .. } | VarRef::BindCell { .. } | VarRef::BindArgument { .. }) => {
                        true
                    }
                    Some(VarRef::Derived(node)) => {
                        scope.cx.w.requests.sources.contains(node) && first == Some("value")
                    }
                    _ => false,
                };
            }
            Some(Node::Member { target, name }) => {
                first = Some(&**name);
                at = target;
            }
            Some(Node::Index { target, .. } | Node::Select { target, .. }) => {
                first = None;
                at = target;
            }
            _ => return false,
        }
    }
}

/// A built-in write through a line's lvalue (06 §4.5): outside any
/// savepoint, converted to the target's declared type.
pub(crate) fn write_lvalue(
    cx: &mut Cx<'_>,
    g: &mut G,
    site: Site,
    lvalue: &Value,
    value: Value,
) -> EvalResult<bool> {
    write_bound_lvalue(cx, g, site, lvalue, value, WriteOrigin::Authored)
}

/// A recorded external fact uses the same target/cast path without emitting
/// a new authored-write intent into the feedback loop.
pub(crate) fn synchronize_lvalue(
    cx: &mut Cx<'_>,
    g: &mut G,
    site: Site,
    lvalue: &Value,
    value: Value,
) -> EvalResult<bool> {
    write_bound_lvalue(cx, g, site, lvalue, value, WriteOrigin::Synchronization)
}

fn write_bound_lvalue(
    cx: &mut Cx<'_>,
    g: &mut G,
    site: Site,
    lvalue: &Value,
    value: Value,
    origin: WriteOrigin,
) -> EvalResult<bool> {
    let run = Run { site, event: None };
    let mut locals = Locals::new();
    let target = run.lvalue(cx, g, &mut locals, lvalue)?;
    let program = cx.w.program.clone();
    let before = cx.read(g, target.cell)?;
    let types = program.asset_types(cx.w.site_def(site));
    run.write(cx, g, target.clone(), origin, &mut |_, ty| match ty {
        Some(ty) => evaluate::convert(value.clone(), ty, &types),
        None => Ok(value.clone()),
    })?;
    let after = cx.read(g, target.cell)?;
    Ok(!before.same(&after))
}

/// The native resolved binding, including forwarded bind parameters and
/// evaluated selectors. Consumers do not implement a second lvalue grammar.
pub(crate) fn binding_target(cx: &mut Cx<'_>, g: &mut G, site: Site, value: &Value) -> EvalResult<Target> {
    Run { site, event: None }.lvalue(cx, g, &mut Locals::new(), value)
}

/// The final state cell behind a two-way lvalue, including bind parameters.
pub(crate) fn history_target(cx: &mut Cx<'_>, g: &mut G, site: Site, value: &Value) -> Option<NodeId> {
    let run = Run { site, event: None };
    let mut locals = Locals::new();
    run.lvalue(cx, g, &mut locals, value).ok().map(|target| target.cell)
}

/// Computes the value a write stores from the current value at the target
/// (`None` for a map key being created) and the target's declared type.
type Rewrite<'f> = dyn FnMut(Option<&Value>, Option<&Type>) -> EvalResult<Value> + 'f;

/// A resolved lvalue.
#[derive(Debug, Clone)]
pub(crate) struct Target {
    pub cell: NodeId,
    pub ty: Option<Type>,
    pub steps: Vec<Step>,
    /// `$x.f.g`: the base name and the field steps before any other step.
    pub path: Vec<Rc<str>>,
}

impl Target {
    fn ty_at_end(&self, program: &Program) -> Option<Type> {
        self.ty.as_ref().and_then(|ty| type_along(program, ty, &self.steps))
    }

    fn key_field(&self) -> &str {
        match self.steps.last() {
            Some(Step::Field(name)) => name,
            _ => "",
        }
    }

    fn list_path(&self) -> Vec<Rc<str>> {
        self.path.clone()
    }
}

/// The declared type after `steps` (06 §2.4, 05 §9 item 4).
fn type_along(program: &Program, ty: &Type, steps: &[Step]) -> Option<Type> {
    let mut ty = ty.clone();
    for step in steps {
        let current = program.types.unfold(&ty.non_optional());
        ty = match (step, current) {
            (Step::Field(name), Type::Record(fields)) => fields.iter().find(|f| f.name == *name)?.ty.clone(),
            (Step::Field(_) | Step::Index(_), Type::Map(element)) => *element,
            (Step::Index(_) | Step::Select { .. }, Type::List(element)) => *element,
            (Step::Tree { .. }, record @ Type::Record(_)) => {
                let Type::Record(fields) = record else { return None };
                let children = fields.iter().find(|f| &*f.name == "children")?;
                match program.types.unfold(&children.ty.non_optional()) {
                    Type::List(element) => *element,
                    _ => return None,
                }
            }
            (_, Type::Any) => Type::Any,
            _ => return None,
        };
    }
    Some(ty)
}

/// A write to the key field of a keyed list element is a key rename (06
/// §2.4 item 5): the list and the old key.
fn rename_of(program: &Program, root: &Value, target: &Target) -> Option<(Vec<Value>, Value)> {
    let (Step::Field(field), before) = target.steps.split_last()? else { return None };
    let (selector, list_steps) = before.split_last()?;
    if !matches!(selector, Step::Select { .. } | Step::Index(_) | Step::Tree { .. }) {
        return None;
    }
    let ty = target.ty.as_ref()?;
    let element = type_along(program, ty, before)?;
    let key = program.types.resolve(&element.non_optional())?.key.clone()?;
    if key != *field {
        return None;
    }
    let old = evaluate::read_path(root, &target.steps);
    let list = match evaluate::read_path(root, list_steps) {
        Value::List(items) => items.to_vec(),
        _ => Vec::new(),
    };
    Some((list, old))
}

fn add(current: Option<&Value>, value: Value, at: Option<&Value>) -> EvalResult<Value> {
    match current {
        Some(Value::List(items)) => {
            let mut items = items.to_vec();
            let index = match at {
                None => items.len(),
                Some(Value::Number(i)) if i.fract() == 0.0 && *i >= 0.0 && *i <= items.len() as f64 => {
                    *i as usize
                }
                Some(_) => return Err(EvalError::new("R7002", "`add … at` is out of range.")),
            };
            items.insert(index, value);
            Ok(Value::list(items))
        }
        Some(Value::Text(text)) => {
            let Value::Text(addition) = value else {
                return Err(EvalError::new("R7006", "Only text can be added to a text."));
            };
            let boundaries: Vec<usize> = crate::unicode::grapheme_boundaries(text).collect();
            let count = boundaries.len().saturating_sub(1);
            let index = match at {
                None => count,
                Some(Value::Number(i)) if i.fract() == 0.0 && *i >= 0.0 && *i <= count as f64 => *i as usize,
                Some(_) => return Err(EvalError::new("R7002", "`add … at` is out of range.")),
            };
            let split = boundaries.get(index).copied().unwrap_or(text.len());
            let mut out = String::with_capacity(text.len() + addition.len());
            out.push_str(text.get(..split).unwrap_or(""));
            out.push_str(&addition);
            out.push_str(text.get(split..).unwrap_or(""));
            Ok(Value::text(&out))
        }
        _ => Err(EvalError::new("R7002", "`add` needs a list or a text to add to.")),
    }
}

fn remove(current: Option<&Value>, value: &Value) -> EvalResult<Value> {
    match current {
        Some(Value::List(items)) => {
            Ok(Value::list(items.iter().filter(|item| *item != value).cloned().collect()))
        }
        Some(Value::Record(map)) => {
            let Value::Text(key) = value else {
                return Err(EvalError::new("R7006", "A map key to remove is a text."));
            };
            let kept: Record =
                map.iter().filter(|(k, _)| **k != *key).map(|(k, v)| (k.clone(), v.clone())).collect();
            Ok(Value::record(kept))
        }
        _ => Err(EvalError::new("R7002", "`remove` needs a list or a map to remove from.")),
    }
}

fn toggle(current: Option<&Value>, item: Option<&Value>) -> EvalResult<Value> {
    match (current, item) {
        (Some(Value::Boolean(b)), None) => Ok(Value::Boolean(!b)),
        (Some(Value::List(items)), Some(item)) => {
            if items.contains(item) {
                Ok(Value::list(items.iter().filter(|i| *i != item).cloned().collect()))
            } else {
                let mut items = items.to_vec();
                items.push(item.clone());
                Ok(Value::list(items))
            }
        }
        _ => Err(EvalError::new("R7002", "`toggle` needs a boolean, or a list with `in`.")),
    }
}

fn increment(current: Option<&Value>, by: Option<&Value>) -> EvalResult<Value> {
    let non_finite = || EvalError::new("R7004", "The increment's result is not finite.");
    match (current, by) {
        (Some(Value::Number(x)), None) => Value::number(x + 1.0).ok_or_else(non_finite),
        (Some(Value::Number(x)), Some(Value::Number(d))) => Value::number(x + d).ok_or_else(non_finite),
        (Some(Value::Number(x)), Some(Value::Length { px, pct })) => {
            Value::length(x + px, *pct).ok_or_else(non_finite)
        }
        (Some(Value::Length { px, pct }), None) => Value::length(px + 1.0, *pct).ok_or_else(non_finite),
        (Some(Value::Length { px, pct }), Some(Value::Number(d))) => {
            Value::length(px + d, *pct).ok_or_else(non_finite)
        }
        (Some(Value::Length { px, pct }), Some(Value::Length { px: dp, pct: dq })) => {
            Value::length(px + dp, pct + dq).ok_or_else(non_finite)
        }
        (Some(Value::Angle(a)), None) => Value::angle(a + 1.0).ok_or_else(non_finite),
        (Some(Value::Angle(a)), Some(Value::Angle(d) | Value::Number(d))) => {
            Value::angle(a + d).ok_or_else(non_finite)
        }
        (Some(Value::Duration(t)), Some(Value::Duration(d))) => Value::duration(t + d).ok_or_else(non_finite),
        // A time moves by a duration, floored to whole ms; outside the time
        // range it is R7004 (05 §2.1).
        (Some(Value::Time(t)), Some(Value::Duration(d))) => crate::eval::ops::time_value(t + d),
        _ => Err(EvalError::new("R7005", "`increment` does not apply to this value.")),
    }
}
