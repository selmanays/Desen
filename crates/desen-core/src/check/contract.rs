//! The contract (spec 04 §8): `contract.dsn`'s own rules (D4001–D4006,
//! D4008) and the two places a design calls a member, a `data.binding`
//! entry and `invoke` (D4009, D4010, and each argument against its
//! parameter's type).
//!
//! What only a type node shows is reported while it is lowered with
//! `Place::Contract` (`types.rs`): `stream<T>` and `none` below an action's
//! whole result, and the types that are not data. The rest is here.

use std::collections::BTreeSet;
use std::rc::Rc;

use super::types::Place;
use super::{At, Checker, Cx};
use crate::syntax::document::{Contract, File, MemberDecl, TypeDecl};
use crate::syntax::node::Node;
use crate::syntax::normal::for_each_child;
use crate::types::{Type, TypeName};
use crate::value::Value;

/// The error kinds that are never declared (04 §8.4 item 3).
const BUILT_IN_KINDS: [&str; 8] =
    ["network", "shape", "unbound", "unknown", "denied", "unsupported", "cancelled", "conflict"];

/// A member of the contract, found by a call.
pub(crate) struct Called {
    pub params: Vec<(Rc<str>, Type)>,
    pub result: Type,
}

fn member_root(decl: &MemberDecl, data: bool) -> String {
    format!("contract.dsn#{}:{}", if data { "data" } else { "action" }, decl.name)
}

/// Calls `f` on every node of a written type, outside in.
fn type_nodes(value: &Value, f: &mut dyn FnMut(&Value, &Node)) {
    let Some(node) = value.as_node() else { return };
    f(value, node);
    for_each_child(node, &mut |child| type_nodes(child, f));
}

impl Checker<'_> {
    // ---- Types in the contract (04 §8.2) -----------------------------------------------

    /// Whether a type is a data type (05 §3.4), through names: what an
    /// engine type in the contract must be.
    pub(super) fn is_data_type(&self, ty: &Type) -> bool {
        let mut seen: Vec<TypeName> = Vec::new();
        let mut stack = vec![ty.clone()];
        while let Some(ty) = stack.pop() {
            match ty {
                Type::List(inner) | Type::Map(inner) | Type::Optional(inner) => stack.push(*inner),
                Type::Record(fields) => stack.extend(fields.iter().map(|f| f.ty.clone())),
                Type::Union(members) => stack.extend(members.iter().cloned()),
                Type::Named(name) => {
                    if !seen.contains(&name) {
                        seen.push(name.clone());
                        stack.push(self.expand(&Type::Named(name)));
                    }
                }
                Type::Any
                | Type::Never
                | Type::None
                | Type::Boolean
                | Type::Number
                | Type::Text
                | Type::Length
                | Type::Duration
                | Type::Angle
                | Type::Color
                | Type::Time
                | Type::Symbol
                | Type::Symbols(_)
                | Type::Path => {}
                _ => return false,
            }
        }
        true
    }

    /// Whether `file` appears in a type, through names.
    fn holds_file(&self, ty: &Type) -> bool {
        let mut seen: Vec<TypeName> = Vec::new();
        let mut stack = vec![ty.clone()];
        while let Some(ty) = stack.pop() {
            match ty {
                Type::File => return true,
                Type::List(inner) | Type::Map(inner) | Type::Optional(inner) | Type::Stream(inner) => {
                    stack.push(*inner)
                }
                Type::Record(fields) => stack.extend(fields.iter().map(|f| f.ty.clone())),
                Type::Union(members) => stack.extend(members.iter().cloned()),
                Type::Named(name) if !seen.contains(&name) => {
                    seen.push(name.clone());
                    stack.push(self.expand(&Type::Named(name)));
                }
                _ => {}
            }
        }
        false
    }

    /// The contract union rule (04 §8.2 item 5): a union holds its symbols
    /// and at most one other member, and next to symbols that member is
    /// not a JSON string: not `text`, `time` or `color`, and not `path`
    /// either (04 §10), whose strings a union with symbols would read as
    /// symbols. The open `symbol` type reads strings too, so it counts with
    /// the symbols.
    fn contract_union(&self, ty: &Type) -> Option<String> {
        let Type::Union(members) = ty.non_optional() else { return None };
        let symbols = members.iter().any(|m| matches!(m, Type::Symbols(_) | Type::Symbol));
        let others: Vec<&Type> =
            members.iter().filter(|m| !matches!(m, Type::Symbols(_) | Type::Symbol)).collect();
        if others.len() > 1 {
            return Some(
                "A contract union holds its symbols and at most one other member, so its JSON tells them apart."
                    .to_string(),
            );
        }
        let string = others.first().map(|other| self.expand(other).non_optional());
        if symbols && matches!(string, Some(Type::Text | Type::Time | Type::Color | Type::Path)) {
            return Some(
                "Next to symbols, a contract union's other member is not `text`, `time`, `color` or `path`: they are JSON strings too."
                    .to_string(),
            );
        }
        None
    }

    /// Whether a written type is `any`, also through the aliases of the
    /// package's types (`type Raw = any`). A name whose definition does
    /// not resolve stands for `any` too, but only because of its D2405 or
    /// D2408, so it is not `any` here (10 §2.5 item 4).
    fn written_any(&self, value: &Value) -> bool {
        let Some(model) = self.model else { return false };
        let decls = super::package::type_decls(model.files);
        let mut seen: Vec<&str> = Vec::new();
        let mut value = value;
        loop {
            match value.as_node() {
                Some(Node::TBuiltin { name, args }) => return &**name == "any" && args.is_empty(),
                // `any?` is `any` (05 §12 item 1).
                Some(Node::TOptional { ty }) => value = ty,
                Some(Node::TNamed { package: None, name }) if !seen.contains(&&**name) => {
                    seen.push(name);
                    let alias =
                        decls.iter().find(|(_, d)| d.name == **name).and_then(|(_, d)| d.alias.as_ref());
                    let Some(alias) = alias else { return false };
                    value = alias;
                }
                _ => return false,
            }
        }
    }

    /// The result of a member: an action's whole result may be
    /// `stream<T>`, with data chunks, or `none` (04 §8.2 item 4).
    fn member_result(&mut self, decl: &MemberDecl, data: bool) -> Type {
        let value = &decl.result;
        match value.as_node() {
            Some(Node::TBuiltin { name, args }) if &**name == "stream" && args.len() == 1 => {
                if data {
                    self.report(
                        "D4004",
                        "`stream<T>` is only the whole result of an action.",
                        At::Value(value),
                    );
                    return Type::Any;
                }
                let Some(chunk_node) = args.first() else { return Type::Any };
                let chunk = self.written_type(chunk_node, Place::Contract);
                if self.holds_file(&chunk) {
                    self.report(
                        "D4004",
                        "A stream's chunks are data, and a `file` is not.",
                        At::Value(chunk_node),
                    );
                    return Type::Stream(Box::new(Type::Any));
                }
                Type::Stream(Box::new(chunk))
            }
            Some(Node::TBuiltin { name, args }) if &**name == "none" && args.is_empty() => {
                if data {
                    self.report(
                        "D4004",
                        "A `data` member has a value: only an action's result is `none`.",
                        At::Value(value),
                    );
                    return Type::Any;
                }
                Type::None
            }
            _ => self.written_type(value, Place::Contract),
        }
    }

    // ---- `contract.dsn` ----------------------------------------------------------------

    /// The rules of `contract.dsn` (04 §8.1–§8.3).
    pub(super) fn contract_file(&mut self) {
        let Some(model) = self.model else { return };
        let Some(contract) = model.contract else { return };
        let Some(index) = model.files.iter().position(|d| matches!(d.file, File::Contract(_))) else {
            return;
        };
        self.set_file(index);
        for (data, members) in [(true, &contract.data), (false, &contract.actions)] {
            for decl in members {
                self.member_decl(decl, data);
            }
        }
        self.reach(contract);
        self.dependency_types(contract);
        self.contract_unions(contract);
        self.identity = None;
    }

    fn member_decl(&mut self, decl: &MemberDecl, data: bool) {
        let root = member_root(decl, data);
        let mut params = Vec::with_capacity(decl.params.len());
        for (index, param) in decl.params.iter().enumerate() {
            self.identity = Some(format!("{root}/param:{}", param.name));
            if decl.params.iter().take(index).any(|p| p.name == param.name) {
                self.report(
                    "D4003",
                    format!("`{}` has two parameters named `{}`.", decl.name, param.name),
                    At::Value(&param.ty),
                );
            }
            params.push(self.written_type(&param.ty, Place::Contract));
        }
        self.identity = Some(format!("{root}/result"));
        let result = self.member_result(decl, data);
        if self.written_any(&decl.result) {
            self.report(
                "D4008",
                format!("`{}` returns `any`: the design reads its fields as they come.", decl.name),
                At::Value(&decl.result),
            );
        }
        let has_file = params.iter().chain([&result]).any(|t| self.holds_file(t));
        let list = matches!(self.expand(&result), Type::List(_));
        for (name, option) in &decl.options {
            self.identity = Some(format!("{root}/option:{name}"));
            let flag = |checker: &mut Self, fits: bool, rule: &str| {
                if !fits {
                    checker.report("D4005", format!("`{name}` goes only on {rule}."), At::Key(option));
                    return;
                }
                match option.value {
                    Value::Boolean(true) => {}
                    Value::Boolean(false) => checker.report(
                        "D4005",
                        format!("`{name}` is never `false`: leave the option out."),
                        At::Value(&option.value),
                    ),
                    _ => checker.report("D4005", format!("`{name}` is `true`."), At::Value(&option.value)),
                }
            };
            match name.as_str() {
                "paginated" => flag(self, data && list, "a `data` member whose result is a list"),
                "progress" => flag(self, !data && has_file, "an action with a `file` in a parameter or its result"),
                "errors" => self.error_kinds(&option.value),
                other => self.report(
                    "D4005",
                    format!("`{other}` is not an option of a contract member: write `paginated`, `errors` or `progress`."),
                    At::Key(option),
                ),
            }
        }
    }

    /// `errors`: distinct symbols, at least one, none of them built in.
    fn error_kinds(&mut self, value: &Value) {
        let Value::List(items) = value else {
            self.report("D4005", "`errors` lists error kinds, like `[duplicate]`.", At::Value(value));
            return;
        };
        if items.is_empty() {
            self.report("D4005", "`errors` lists at least one error kind.", At::Value(value));
            return;
        }
        let mut seen: Vec<&str> = Vec::new();
        for item in items.iter() {
            let Value::Symbol(kind) = item else {
                self.report("D4005", "`errors` lists error kinds, like `[duplicate]`.", At::Value(value));
                return;
            };
            if BUILT_IN_KINDS.contains(&&**kind) {
                self.report(
                    "D4005",
                    format!("`{kind}` is a built-in error kind, so it is never declared."),
                    At::Value(value),
                );
            } else if seen.contains(&&**kind) {
                self.report("D4005", format!("`{kind}` is listed twice."), At::Value(value));
            }
            seen.push(kind);
        }
    }

    /// The nodes of written types that `pick` keeps, with their places:
    /// the location of each node on the canonical text and what `pick`
    /// took from it. Every node is looked at, also inside a kept one: a
    /// union may hold another in a member (`low | list<a | b>`).
    fn picked<T>(
        &self,
        values: &[(&Value, String)],
        pick: &dyn Fn(&Value, &Node) -> Option<T>,
    ) -> Vec<Picked<T>> {
        let mut out = Vec::new();
        for (value, identity) in values {
            type_nodes(value, &mut |at, node| {
                if let Some(taken) = pick(at, node) {
                    out.push(Picked {
                        location: self.locate(At::Value(at)),
                        identity: identity.clone(),
                        taken,
                    });
                }
            });
        }
        out
    }

    fn report_picked<T>(&mut self, picked: &Picked<T>, code: &'static str, message: String) {
        self.identity = Some(picked.identity.clone());
        match picked.location {
            Some(location) => self.report(code, message, At::Here(location)),
            None => self.report(code, message, At::Line),
        }
    }

    /// D4001: a contract type no member reaches. D4002: a member that
    /// reaches a type of `types.dsn`, at each reference on the way.
    fn reach(&mut self, contract: &Contract) {
        let Some(model) = self.model else { return };
        let others: BTreeSet<&str> = model
            .files
            .iter()
            .filter_map(|doc| match &doc.file {
                File::Types(types) => Some(types.types.iter().map(|t| t.name.as_str())),
                _ => None,
            })
            .flatten()
            .filter(|name| !contract.types.iter().any(|t| t.name == *name))
            .collect();
        let mut reached: BTreeSet<&str> = BTreeSet::new();
        let mut work = member_nodes(contract);
        let local = |_: &Value, node: &Node| match node {
            Node::TNamed { package: None, name } => Some(name.to_string()),
            _ => None,
        };
        while !work.is_empty() {
            let names = self.picked(&work, &local);
            work.clear();
            for picked in names {
                if let Some(decl) = contract.types.iter().find(|t| t.name == picked.taken) {
                    if reached.insert(decl.name.as_str()) {
                        work.extend(decl_nodes(decl));
                    }
                } else if others.contains(picked.taken.as_str()) {
                    let message = format!(
                        "`{}` is a type of `types.dsn`; the contract uses only its own types, so move it into `contract.dsn`.",
                        picked.taken
                    );
                    self.report_picked(&picked, "D4002", message);
                }
            }
        }
        for decl in &contract.types {
            if !reached.contains(decl.name.as_str()) {
                self.identity = Some(format!("contract.dsn#type:{}", decl.name));
                self.report(
                    "D4001",
                    format!("No contract member reaches `{}`; a type only the design uses belongs in `types.dsn`.", decl.name),
                    At::TypeDecl(decl),
                );
            }
        }
    }

    /// D4006: a type of the contract that names a dependency's type.
    fn dependency_types(&mut self, contract: &Contract) {
        let nodes = all_nodes(contract);
        let dependency = |_: &Value, node: &Node| match node {
            Node::TNamed { package: Some(alias), name } if &**alias != "desen" => {
                Some(format!("{alias}::{name}"))
            }
            _ => None,
        };
        for picked in self.picked(&nodes, &dependency) {
            let alias = picked.taken.split("::").next().unwrap_or_default();
            // An alias `uses` does not declare is D1106 already.
            if self.uses_alias(alias) {
                let message = format!(
                    "`{}` is a dependency's type; the contract is closed and uses only its own types.",
                    picked.taken
                );
                self.report_picked(&picked, "D4006", message);
            }
        }
    }

    /// D4004 for a union the contract cannot map to JSON (04 §8.2 item 5),
    /// with the package's types resolved: each written union on its own,
    /// also one inside another's member. The document keeps unions flat
    /// (08 §2.6 item 2), so no union is a direct member of another.
    fn contract_unions(&mut self, contract: &Contract) {
        let nodes = all_nodes(contract);
        let unions = |at: &Value, node: &Node| matches!(node, Node::TUnion { .. }).then(|| at.clone());
        for picked in self.picked(&nodes, &unions) {
            self.quiet += 1;
            let ty = self.written_type(&picked.taken, Place::Contract);
            self.quiet -= 1;
            if let Some(problem) = self.contract_union(&ty) {
                self.report_picked(&picked, "D4004", problem);
            }
        }
    }
}

/// A node of a written type that a walk kept.
struct Picked<T> {
    location: Option<crate::diag::Location>,
    identity: String,
    taken: T,
}

/// The parameter and result nodes of every member, with their identities.
fn member_nodes(contract: &Contract) -> Vec<(&Value, String)> {
    let mut out = Vec::new();
    for (data, members) in [(true, &contract.data), (false, &contract.actions)] {
        for decl in members {
            let root = member_root(decl, data);
            out.extend(decl.params.iter().map(|p| (&p.ty, format!("{root}/param:{}", p.name))));
            out.push((&decl.result, format!("{root}/result")));
        }
    }
    out
}

/// Every written type of the contract: the members', then the types'.
fn all_nodes(contract: &Contract) -> Vec<(&Value, String)> {
    let mut out = member_nodes(contract);
    for decl in &contract.types {
        out.extend(decl_nodes(decl));
    }
    out
}

/// A type declaration's nodes with their identities.
fn decl_nodes(decl: &TypeDecl) -> Vec<(&Value, String)> {
    let root = format!("contract.dsn#type:{}", decl.name);
    let mut out: Vec<(&Value, String)> =
        decl.fields.iter().map(|f| (&f.ty, format!("{root}/field:{}", f.name))).collect();
    if let Some(alias) = &decl.alias {
        out.push((alias, format!("{root}/alias")));
    }
    out
}

// ---- Calls (04 §5.1, §8.5) ---------------------------------------------------------------

impl Checker<'_> {
    /// The member `name` of the kind a call needs, when the contract
    /// declares it: its parameters and result, lowered without reports
    /// (`contract_file` reports them where they are written).
    fn called(&mut self, name: &str, data: bool) -> Option<Called> {
        let contract = self.model?.contract?;
        let members = if data { &contract.data } else { &contract.actions };
        let decl = members.iter().find(|m| m.name == name)?;
        // A parameter's broken type is reported in `contract.dsn`; it is no
        // unresolved node of this call. A broken result type is: the
        // call's `any` stands for it.
        let unresolved = self.unresolved;
        self.quiet += 1;
        let params = decl
            .params
            .iter()
            .map(|p| (Rc::from(p.name.as_str()), self.written_type(&p.ty, Place::Contract)))
            .collect();
        self.unresolved = unresolved;
        let result = self.member_result(decl, data);
        self.quiet -= 1;
        Some(Called { params, result })
    }

    /// The result type of a contract member (`data` or `action`), when the
    /// contract declares it with a type that resolves.
    pub fn contract_result(&mut self, name: &str, data: bool) -> Option<Type> {
        let called = self.called(name, data)?;
        (called.result != Type::Any).then_some(called.result)
    }

    /// A call of the member `name` at `at`: the right side of a
    /// `data.binding` entry (`data`) or an `invoke` (04 §5.1, §8.5). The
    /// member is of the call's kind (D4009) and the named arguments match
    /// its parameters (D4010); each argument is checked against its
    /// parameter's type, and in a `data.binding` a `T?` argument gates a
    /// `T` parameter (§5.1 item 3). Returns the member's result type.
    /// `check-value` resolves no member, and neither does a package whose
    /// `contract.dsn` did not parse (10 §2.5 item 4).
    pub(super) fn contract_call(
        &mut self,
        at: &Value,
        name: &str,
        args: &[(Rc<str>, Value)],
        data: bool,
        cx: &Cx,
    ) -> Option<Type> {
        let unchecked = self.loose || self.model.is_none_or(|m| m.contract_unparsed);
        let called = if unchecked { None } else { self.called(name, data) };
        let Some(called) = called else {
            if unchecked {
                self.note_unresolved();
            } else {
                let other = self.model.and_then(|m| m.contract).is_some_and(|c| {
                    let others = if data { &c.actions } else { &c.data };
                    others.iter().any(|m| m.name == name)
                });
                let message = match (data, other) {
                    (true, true) => {
                        format!("`{name}` is an `action` member; `data.binding` binds a `data` member.")
                    }
                    (true, false) => format!("`{name}` is not a `data` member of the contract."),
                    (false, true) => {
                        format!("`{name}` is a `data` member; `invoke` calls an `action` member.")
                    }
                    (false, false) => format!("`{name}` is not an `action` member of the contract."),
                };
                self.report("D4009", message, At::Value(at));
            }
            for (_, value) in args {
                self.expr(value, None, cx);
            }
            return None;
        };
        for (arg, value) in args {
            match called.params.iter().find(|(param, _)| param == arg) {
                Some((_, ty)) => {
                    let expected = if data { Type::optional(ty.clone()) } else { ty.clone() };
                    self.expr(value, Some(&expected), cx);
                }
                None => {
                    self.report("D4010", format!("`{name}` has no parameter `{arg}`."), At::Value(value));
                    self.expr(value, None, cx);
                }
            }
        }
        let mut seen: Vec<&str> = Vec::new();
        for (param, ty) in &called.params {
            if seen.contains(&&**param) {
                continue;
            }
            seen.push(param);
            // Named types are structural (05 §3.3 item 4): a name for `T?`
            // is optional too.
            if !self.expand(ty).is_optional() && !args.iter().any(|(arg, _)| arg == param) {
                self.report("D4010", format!("`{name}` needs the argument `{param}`."), At::Value(at));
            }
        }
        Some(called.result)
    }
}
