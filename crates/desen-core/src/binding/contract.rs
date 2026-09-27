//! What the adapter knows of a package: its contract members with their
//! types lowered, its named types, its `owner/name`, and which members a
//! screen uses (spec 04 §8, §8.5 item 4).

use std::collections::BTreeSet;
use std::rc::Rc;

use crate::check::{PackageTypes, package_types};
use crate::syntax::document::{MemberDecl, Package};
use crate::syntax::node::{NameOrHole, Node};
use crate::syntax::normal::for_each_child;
use crate::types::Type;
use crate::types::lower::{NameContext, lower};
use crate::value::Value;

/// A `data` or an `action` member.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MemberKind {
    Data,
    Action,
}

impl MemberKind {
    /// The word of the member's declaration, which its identity uses.
    pub fn word(self) -> &'static str {
        match self {
            MemberKind::Data => "data",
            MemberKind::Action => "action",
        }
    }

    /// The `bindings.json` section of the member's entry (04 §11.1).
    pub fn section(self) -> &'static str {
        match self {
            MemberKind::Data => "data",
            MemberKind::Action => "actions",
        }
    }
}

/// A contract parameter with its type.
#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: Rc<str>,
    pub ty: Type,
}

/// A contract member with its types lowered. A written type that does not
/// lower is `any`: the checker reports it, and a package with check errors
/// never loads.
#[derive(Debug, Clone, PartialEq)]
pub struct ContractMember {
    pub name: Rc<str>,
    pub kind: MemberKind,
    pub params: Vec<Param>,
    /// `none` for a `none` result, `stream<T>` for a stream.
    pub result: Type,
    /// The declared error kinds, in order.
    pub errors: Vec<Rc<str>>,
    pub paginated: bool,
    pub progress: bool,
}

impl ContractMember {
    /// The member's identity in the document (08 §6): `contract.dsn#data:tasks`.
    pub fn identity(&self) -> String {
        format!("contract.dsn#{}:{}", self.kind.word(), self.name)
    }

    pub fn param(&self, name: &str) -> Option<&Param> {
        self.params.iter().find(|p| &*p.name == name)
    }
}

/// A package as the binding adapter sees it.
#[derive(Debug, Clone)]
pub struct Contract {
    package: String,
    members: Vec<ContractMember>,
    types: PackageTypes,
    used: BTreeSet<Rc<str>>,
}

impl Contract {
    /// The contract of `package`; one with no `contract.dsn` has no members.
    pub fn of(package: &Package) -> Contract {
        let mut members = Vec::new();
        if let Some(contract) = &package.contract {
            members.extend(contract.data.iter().map(|m| member(m, MemberKind::Data)));
            members.extend(contract.actions.iter().map(|m| member(m, MemberKind::Action)));
        }
        Contract {
            package: format!("{}/{}", package.manifest.owner, package.manifest.name),
            members,
            types: package_types(package),
            used: used_members(package),
        }
    }

    /// The package's `owner/name`.
    pub fn package(&self) -> &str {
        &self.package
    }

    /// Every member: the `data` members, then the `action` members, each in
    /// file order.
    pub fn members(&self) -> &[ContractMember] {
        &self.members
    }

    /// The member named `name`; the first one when two share it (D1105).
    pub fn member(&self, name: &str) -> Option<&ContractMember> {
        self.members.iter().find(|m| &*m.name == name)
    }

    /// The package's named types, for decoding and encoding records.
    pub fn types(&self) -> &PackageTypes {
        &self.types
    }

    /// Whether a screen file names the member in a `data.binding` entry or
    /// an `invoke` (04 §8.5 item 4).
    pub fn is_used(&self, name: &str) -> bool {
        self.used.contains(name)
    }
}

fn member(decl: &MemberDecl, kind: MemberKind) -> ContractMember {
    let ty = |value: &Value| lower(value, NameContext::Package).unwrap_or(Type::Any);
    let option = |name: &str| decl.options.iter().find(|(n, _)| n == name).map(|(_, m)| &m.value);
    let errors = match option("errors") {
        Some(Value::List(items)) => items
            .iter()
            .filter_map(|item| match item {
                Value::Symbol(kind) => Some(kind.clone()),
                _ => None,
            })
            .collect(),
        _ => Vec::new(),
    };
    ContractMember {
        name: decl.name.as_str().into(),
        kind,
        params: decl.params.iter().map(|p| Param { name: p.name.as_str().into(), ty: ty(&p.ty) }).collect(),
        result: ty(&decl.result),
        errors,
        paginated: matches!(option("paginated"), Some(Value::Boolean(true))),
        progress: matches!(option("progress"), Some(Value::Boolean(true))),
    }
}

/// The members a screen file names: the member of every `data.binding`
/// call and the target of every `invoke` that is not a system request.
fn used_members(package: &Package) -> BTreeSet<Rc<str>> {
    let mut used = BTreeSet::new();
    let mut note = |node: &Node| match node {
        Node::MemberCall { member, .. } => {
            used.insert(member.clone());
        }
        Node::Invoke { target: NameOrHole::Name(name), .. } if !name.starts_with("system.") => {
            used.insert(name.clone());
        }
        _ => {}
    };
    for tree in package.screens.values() {
        for thing in &tree.things {
            for member in thing.properties.iter().map(|(_, m)| m).chain(thing.arguments.values()) {
                walk(&member.value, &mut note);
            }
        }
    }
    used
}

/// Calls `f` on every node of `value`.
fn walk(value: &Value, f: &mut dyn FnMut(&Node)) {
    match value {
        Value::Expr(node) => {
            f(node);
            for_each_child(node, &mut |child| walk(child, f));
        }
        Value::List(items) => items.iter().for_each(|item| walk(item, f)),
        Value::Record(record) => record.iter().for_each(|(_, item)| walk(item, f)),
        _ => {}
    }
}
