//! Written types and type operations of the checker: lowering type nodes
//! with diagnostics (05 §3, D24xx), join (05 §5.6) and the structural
//! queries expressions need.

use std::collections::BTreeSet;
use std::rc::Rc;

use super::{At, Checker};
use crate::syntax::node::Node;
use crate::types::{Field, KindClass, Type, TypeEnv, TypeName, UnionError, assignable};
use crate::value::Value;

/// The index key and declared element of a resolved receiver. Reads
/// optionalize the element; writes retain its declaration.
pub(super) fn index_shape(base: &Type) -> Option<(Type, Type)> {
    match base {
        Type::List(element) => Some((Type::Number, (**element).clone())),
        Type::Map(element) => Some((Type::Text, (**element).clone())),
        Type::Any => Some((Type::Any, Type::Any)),
        _ => None,
    }
}

/// A screen root has no parent whose space `fill` could consume.
pub(crate) fn screen_size_type(path: &str) -> Option<Type> {
    match path {
        "geometry.size" | "geometry.size.width" | "geometry.size.height" => {
            Type::union([Type::Length, Type::symbols(["fit"])]).ok()
        }
        _ => None,
    }
}

/// Where a written type stands, for the placement rules (05 §3.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Place {
    /// A `types.dsn` field or alias.
    TypeFile,
    /// A type of `contract.dsn`: a field or alias of its types, or a
    /// member's parameter or result below its top (04 §8.2). Only data
    /// types and `file` stand here (D4004).
    Contract,
    Parameter,
    Local,
    Derived,
    /// A custom event payload.
    Payload,
    /// A type test in a pattern.
    Pattern,
}

pub(super) const BUILTIN_SIMPLE: [&str; 21] = [
    "action", "any", "angle", "boolean", "color", "datapath", "duration", "expr", "file", "font", "image",
    "length", "none", "number", "path", "symbol", "text", "thing", "time", "vector", "none",
];

impl Checker<'_> {
    /// Lowers a written type node (08 §2.6) and reports what is wrong with
    /// it. Parts that cannot be resolved are `any`.
    pub fn written_type(&mut self, value: &Value, place: Place) -> Type {
        self.lower_node(value, place, true, 0)
    }

    fn lower_node(&mut self, value: &Value, place: Place, top: bool, depth: u32) -> Type {
        if depth > super::MAX_DEPTH {
            return Type::Any;
        }
        let Some(node) = value.as_node() else { return Type::Any };
        match node {
            Node::Hole => {
                self.report("D6203", "Fill the hole `?` with a type.", At::Value(value));
                Type::Any
            }
            Node::TBuiltin { name, args } => {
                let generic = matches!(&**name, "list" | "map" | "source" | "handle" | "stream");
                if place == Place::Pattern && args.is_empty() {
                    match &**name {
                        "list" => return Type::list(Type::Any),
                        "map" => return Type::map(Type::Any),
                        "source" => return Type::Source(Box::new(Type::Any)),
                        "handle" => return Type::Handle(Box::new(Type::Any)),
                        _ => {}
                    }
                }
                if generic {
                    let [arg] = args.as_slice() else {
                        self.report(
                            "D2402",
                            format!("`{name}` takes exactly one type argument."),
                            At::Value(value),
                        );
                        return Type::Any;
                    };
                    // In the contract only data and `file` stand (04 §8.2
                    // items 3–4); the whole result of an action is lowered
                    // before it gets here.
                    if place == Place::Contract && matches!(&**name, "source" | "handle" | "stream") {
                        let message = match &**name {
                            "stream" => "`stream<T>` is only the whole result of an action.".to_string(),
                            _ => format!("`{name}` is not data, so the contract cannot hold one."),
                        };
                        self.report("D4004", message, At::Value(value));
                        return Type::Any;
                    }
                    // `handle<stream<T>>` and `handle<none>` are allowed (05 §3.1 item 4).
                    if &**name == "handle"
                        && let Some(Node::TBuiltin { name: inner_name, args: inner_args }) = arg.as_node()
                    {
                        match (&**inner_name, inner_args.as_slice()) {
                            ("stream", [chunk]) => {
                                let chunk = self.lower_node(chunk, place, false, depth + 1);
                                return Type::Handle(Box::new(Type::Stream(Box::new(chunk))));
                            }
                            ("none", []) => return Type::Handle(Box::new(Type::None)),
                            _ => {}
                        }
                    }
                    let inner = self.lower_node(arg, place, false, depth + 1);
                    return match &**name {
                        "list" => Type::list(inner),
                        "map" => Type::map(inner),
                        "source" => Type::Source(Box::new(inner)),
                        "handle" => Type::Handle(Box::new(inner)),
                        _ => {
                            self.report(
                                "D2402",
                                "`stream<T>` is written only as a contract action result or inside `handle<…>`.",
                                At::Value(value),
                            );
                            Type::Any
                        }
                    };
                }
                if !args.is_empty() {
                    self.report("D2402", format!("`{name}` takes no type arguments."), At::Value(value));
                    return Type::Any;
                }
                if place == Place::Contract {
                    let problem = match &**name {
                        "thing" | "expr" | "image" | "vector" | "font" => {
                            Some(format!("`{name}` is not data, so the contract cannot hold one."))
                        }
                        "none" => Some("`none` alone is only the whole result of an action.".to_string()),
                        _ => None,
                    };
                    if let Some(problem) = problem {
                        self.report("D4004", problem, At::Value(value));
                        return Type::Any;
                    }
                }
                match &**name {
                    "action" => {
                        self.report(
                            "D2410",
                            "The type `action` cannot be written in source; a template tells its host with a custom event.",
                            At::Value(value),
                        );
                        Type::Any
                    }
                    "any" => Type::Any,
                    "angle" => Type::Angle,
                    "boolean" => Type::Boolean,
                    "color" => Type::Color,
                    "datapath" => Type::datapath(),
                    "duration" => Type::Duration,
                    "expr" => Type::Expr,
                    "file" => Type::File,
                    "font" => Type::Font,
                    "image" => Type::Image,
                    "length" => Type::Length,
                    // `none` alone is written only as a contract action's
                    // result or in `handle<none>`, anywhere in a type
                    // (05 §3.1 item 4); a pattern tests for the value.
                    "none" if place == Place::Pattern => Type::None,
                    "none" => {
                        self.report(
                            "D2402",
                            "`none` alone is a type only as a contract result or in `handle<none>`.",
                            At::Value(value),
                        );
                        Type::Any
                    }
                    "number" => Type::Number,
                    "path" => Type::Path,
                    "symbol" => Type::Symbol,
                    "text" => Type::Text,
                    "thing" => Type::Thing,
                    "time" => Type::Time,
                    "vector" => Type::Vector,
                    _ => Type::Any,
                }
            }
            Node::TNamed { package, name } => {
                let ty = self.named_type(value, package.as_deref(), name);
                if place == Place::Contract && package.as_deref() == Some("desen") && !self.is_data_type(&ty)
                {
                    self.report(
                        "D4004",
                        format!("`desen::{name}` is not data, so the contract cannot hold one."),
                        At::Value(value),
                    );
                    return Type::Any;
                }
                ty
            }
            Node::TToken { collection } => {
                // `var(c)` reads as the collection's type (05 §3.1); the
                // contract and type files hold data types only.
                if matches!(place, Place::Contract | Place::TypeFile | Place::Payload) {
                    self.report(
                        "D4004",
                        format!("`var({collection})` names tokens, which are not data; it stands only where a parameter, state or let is typed."),
                        At::Value(value),
                    );
                    return Type::Any;
                }
                match self.model.and_then(|model| model.collection(collection)) {
                    Some(found) => super::tokens::collection_type(found).unwrap_or(Type::Any),
                    None => {
                        if !self.model.is_some_and(|model| model.variables_unparsed) {
                            self.report(
                                "D1104",
                                format!("No collection `{collection}` exists in this package."),
                                At::Value(value),
                            );
                        }
                        Type::Any
                    }
                }
            }
            Node::TSymbol { name } => {
                if self.bad_member_name(name) {
                    self.report("D1005", format!("`{name}` cannot be a symbol member."), At::Value(value));
                    return Type::Any;
                }
                Type::symbols([&**name])
            }
            Node::TRecord { fields } => {
                let mut out: Vec<(Rc<str>, Type)> = Vec::with_capacity(fields.len());
                for (name, ty) in fields {
                    if &**name == "_" {
                        self.report("D1005", "`_` cannot be a record field.", At::Value(ty));
                    }
                    out.push((name.clone(), self.lower_node(ty, place, false, depth + 1)));
                }
                Type::record(out)
            }
            Node::TUnion { members } => {
                let mut out = Vec::with_capacity(members.len());
                for member in members {
                    // In a union `none` folds into `?` (05 §3.2).
                    out.push(if is_none_type(member) {
                        Type::None
                    } else {
                        self.lower_node(member, place, false, depth + 1)
                    });
                }
                if out.contains(&Type::Any) {
                    // An unresolved member was reported; a written `any` is D2404.
                    let written_any = members.iter().any(
                        |m| matches!(m.as_node(), Some(Node::TBuiltin { name, .. }) if &**name == "any"),
                    );
                    if written_any {
                        self.report("D2404", "`any` cannot be a union member.", At::Value(value));
                    }
                    return Type::Any;
                }
                match Type::union_in(out, self.types) {
                    Ok(ty) => ty,
                    Err(e) => {
                        let message = match e {
                            UnionError::SameKindClass(class) => {
                                format!(
                                    "Two members of this union are both {} types; a union takes one of each kind.",
                                    class_word(class)
                                )
                            }
                            UnionError::SymbolWithMembers => {
                                "The open `symbol` type cannot stand next to symbol members.".to_string()
                            }
                            UnionError::AnyMember => "`any` cannot be a union member.".to_string(),
                            UnionError::Duplicate => "A union member is written twice.".to_string(),
                        };
                        self.report("D2404", message, At::Value(value));
                        Type::Any
                    }
                }
            }
            Node::TOptional { ty } => Type::optional(self.lower_node(ty, place, false, depth + 1)),
            Node::TBind { ty } => {
                if !(top && place == Place::Parameter) {
                    self.report(
                        "D0118",
                        "`bind` is written only at the head of a `structure.parameters` entry type.",
                        At::Value(value),
                    );
                }
                self.lower_node(ty, place, false, depth + 1)
            }
            _ => Type::Any,
        }
    }

    fn named_type(&mut self, at: &Value, package: Option<&str>, name: &str) -> Type {
        match package {
            Some("desen") => {
                let type_name = TypeName::engine(name);
                if self.types.named(&type_name).is_none() {
                    self.report("D2405", format!("`desen::{name}` is not an engine type."), At::Value(at));
                    return Type::Any;
                }
                Type::Named(type_name)
            }
            Some(alias) => {
                if (self.model.is_some() && !self.uses_alias(alias))
                    || (self.model.is_none() && !self.types.dependency_known(alias))
                {
                    self.report(
                        "D1106",
                        format!("`{alias}::` names no dependency in `uses`."),
                        At::Value(at),
                    );
                }
                let type_name = TypeName { package: Some(Rc::from(alias)), name: Rc::from(name) };
                if self.types.named(&type_name).is_some() {
                    return Type::Named(type_name);
                }
                if self.types.dependency_known(alias) {
                    self.report(
                        "D2405",
                        format!("`{alias}::{name}` is not a type of that dependency."),
                        At::Value(at),
                    );
                }
                self.note_unresolved();
                Type::Any
            }
            None => {
                if self.loose {
                    self.note_unresolved();
                    return Type::Any;
                }
                let type_name = TypeName::local(name);
                if self.types.named(&type_name).is_none() {
                    if self.types_unknown() {
                        self.note_unresolved();
                        return Type::Any;
                    }
                    self.report("D2405", format!("`{name}` is not a type of this package."), At::Value(at));
                    return Type::Any;
                }
                Type::Named(type_name)
            }
        }
    }

    /// Whether `types.dsn` or `contract.dsn` failed to parse, so every type
    /// name is assumed to exist (10 §2.5 item 4).
    fn types_unknown(&self) -> bool {
        self.model.is_some_and(|m| m.types_unparsed)
    }

    pub fn uses_alias(&self, alias: &str) -> bool {
        self.model
            .and_then(|m| m.manifest)
            .and_then(|(_, manifest)| manifest.uses.as_ref())
            .is_some_and(|uses| uses.entries.iter().any(|u| u.alias == alias))
    }

    /// A name that breaks the symbol member rule (01 §4.3 item 2).
    pub fn bad_member_name(&self, name: &str) -> bool {
        const RESERVED: [&str; 12] =
            ["true", "false", "none", "self", "parent", "event", "and", "or", "not", "in", "match", "var"];
        let builtin =
            BUILTIN_SIMPLE.contains(&name) || matches!(name, "list" | "map" | "source" | "handle" | "stream");
        name == "_"
            || name == "bind"
            || builtin
            || RESERVED.contains(&name)
            || !name.starts_with(|c: char| c.is_ascii_lowercase())
    }

    /// A named type's definition; other types unchanged.
    pub fn expand(&self, ty: &Type) -> Type {
        let mut ty = ty.clone();
        for _ in 0..16 {
            match &ty {
                Type::Named(name) => match self.types.named(name) {
                    Some(def) => ty = def.definition.clone(),
                    None => return Type::Any,
                },
                _ => return ty,
            }
        }
        Type::Any
    }

    pub fn assignable(&self, s: &Type, t: &Type) -> bool {
        assignable(s, t, self.types)
    }

    /// The record fields of a type, through names.
    pub fn record_fields(&self, ty: &Type) -> Option<Rc<[Field]>> {
        match self.expand(ty) {
            Type::Record(fields) => Some(fields),
            _ => None,
        }
    }

    /// The finite fields of an already resolved receiver. Lookup and
    /// editor discovery share these exact types; maps and any are open.
    pub fn readable_fields(&self, base: &Type) -> Option<Rc<[Field]>> {
        let fields = match base {
            Type::Record(fields) => return Some(fields.clone()),
            Type::Source(inner) => {
                let value = inner.receiver_in(self.types).is_some_and(|view| {
                    view.nullable || matches!(view.base, Type::List(_) | Type::Map(_) | Type::Any)
                });
                vec![
                    ("value", if value { (**inner).clone() } else { Type::optional((**inner).clone()) }),
                    ("status", Type::Named(crate::types::TypeName::engine("LoadStatus"))),
                    ("error", Type::optional(Type::Named(crate::types::TypeName::engine("Error")))),
                    ("more", Type::Boolean),
                    ("reloading", Type::Boolean),
                    ("paging", Type::Boolean),
                ]
            }
            Type::Handle(inner) => {
                let stream = matches!(**inner, Type::Stream(_));
                vec![
                    ("id", Type::Text),
                    ("status", Type::Named(crate::types::TypeName::engine("HandleStatus"))),
                    ("progress", Type::optional(Type::Number)),
                    ("result", if stream { Type::None } else { Type::optional((**inner).clone()) }),
                    (
                        "last",
                        match &**inner {
                            Type::Stream(item) => Type::optional((**item).clone()),
                            _ => Type::None,
                        },
                    ),
                    ("error", Type::optional(Type::Named(crate::types::TypeName::engine("Error")))),
                ]
            }
            Type::File => vec![
                ("name", Type::Text),
                ("type", Type::Text),
                ("size", Type::Number),
                ("image", Type::optional(Type::Image)),
            ],
            _ => return None,
        };
        Some(
            fields
                .into_iter()
                .map(|(name, ty)| Field { name: Rc::from(name), ty })
                .collect::<Vec<_>>()
                .into(),
        )
    }

    pub fn list_element(&self, ty: &Type) -> Option<Type> {
        match self.expand(ty) {
            Type::List(inner) => Some(*inner),
            _ => None,
        }
    }

    /// The members of `ty`, through optionals, unions and names.
    pub fn members(&self, ty: &Type) -> Vec<Type> {
        let mut out = Vec::new();
        self.collect_members(ty, &mut out, 0);
        out
    }

    fn collect_members(&self, ty: &Type, out: &mut Vec<Type>, depth: u32) {
        if depth > 16 {
            return;
        }
        match ty {
            Type::Optional(inner) => self.collect_members(inner, out, depth + 1),
            Type::Union(members) => members.iter().for_each(|m| self.collect_members(m, out, depth + 1)),
            Type::Named(_) => match self.expand(ty) {
                expanded @ (Type::Union(_) | Type::Optional(_) | Type::Symbols(_) | Type::Named(_)) => {
                    self.collect_members(&expanded, out, depth + 1)
                }
                _ => out.push(ty.clone()),
            },
            other => out.push(other.clone()),
        }
    }

    /// The symbol members a type accepts; `None` when it takes any symbol.
    pub fn symbol_members(&self, ty: &Type) -> Option<Vec<Rc<str>>> {
        let mut names = Vec::new();
        for member in self.members(ty) {
            match member.receiver_in(self.types)?.base {
                Type::Symbol | Type::Any => return None,
                Type::Symbols(list) => names.extend(list.iter().cloned()),
                _ => {}
            }
        }
        Some(names)
    }

    /// Whether `ty` has `member` among its members, through names.
    pub fn has_member(&self, ty: &Type, member: &Type) -> bool {
        self.members(ty).iter().any(|m| m == member)
    }

    /// Whether a type is `thing` or `thing?`.
    pub fn is_thing(&self, ty: &Type) -> bool {
        ty.receiver_in(self.types).is_some_and(|view| view.base == Type::Thing)
    }

    /// J(a, b) of 05 §5.6; `None` when there is no join (D2403).
    pub fn join(&self, a: &Type, b: &Type) -> Option<Type> {
        self.join_depth(a, b, 0)
    }

    fn join_depth(&self, a: &Type, b: &Type, depth: u32) -> Option<Type> {
        if depth > 32 {
            return Some(Type::Any);
        }
        if a == b {
            return Some(a.clone());
        }
        match (a, b) {
            (Type::Never, other) | (other, Type::Never) => return Some(other.clone()),
            (Type::Any, _) | (_, Type::Any) => return Some(Type::Any),
            (Type::None, other) | (other, Type::None) => return Some(Type::optional(other.clone())),
            (Type::Optional(inner), other) | (other, Type::Optional(inner)) => {
                return self.join_depth(inner, other, depth + 1).map(Type::optional);
            }
            (Type::Symbols(x), Type::Symbols(y)) => {
                return Some(Type::symbols(x.iter().chain(y.iter()).map(|s| &**s)));
            }
            (Type::Symbols(_), Type::Symbol) | (Type::Symbol, Type::Symbols(_)) => return Some(Type::Symbol),
            (Type::Number, Type::Length) | (Type::Length, Type::Number) => return Some(Type::Length),
            (Type::Number, Type::Angle) | (Type::Angle, Type::Number) => return Some(Type::Angle),
            (Type::List(x), Type::List(y)) => return self.join_depth(x, y, depth + 1).map(Type::list),
            (Type::Map(x), Type::Map(y)) => return self.join_depth(x, y, depth + 1).map(Type::map),
            _ => {}
        }
        let (ea, eb) = (self.expand(a), self.expand(b));
        if let (Type::Record(fa), Type::Record(fb)) = (&ea, &eb) {
            if matches!(a, Type::Named(_)) && crate::types::equivalent(a, b, self.types) {
                return Some(a.clone());
            }
            let mut out: Vec<(Rc<str>, Type)> = Vec::new();
            for f in fa.iter() {
                match fb.iter().find(|g| g.name == f.name) {
                    Some(g) => out.push((f.name.clone(), self.join_depth(&f.ty, &g.ty, depth + 1)?)),
                    None => out.push((f.name.clone(), Type::optional(f.ty.clone()))),
                }
            }
            for g in fb.iter() {
                if !fa.iter().any(|f| f.name == g.name) {
                    out.push((g.name.clone(), Type::optional(g.ty.clone())));
                }
            }
            return Some(Type::record(out));
        }
        if self.assignable(a, b) {
            return Some(b.clone());
        }
        if self.assignable(b, a) {
            return Some(a.clone());
        }
        Type::union_in([a.clone(), b.clone()], self.types).ok()
    }
}

pub(crate) fn class_word(class: KindClass) -> &'static str {
    match class {
        KindClass::Numeric => "numeric",
        KindClass::Object => "object",
        KindClass::List => "list",
        KindClass::Duration => "duration",
        KindClass::Time => "time",
        KindClass::Color => "color",
        KindClass::Text => "text",
        KindClass::Boolean => "boolean",
        KindClass::Path => "path",
        KindClass::Thing => "thing",
        KindClass::Handle => "handle",
        KindClass::Source => "source",
        KindClass::File => "file",
        KindClass::Image => "image",
        KindClass::Vector => "vector",
        KindClass::Font => "font",
        KindClass::Expr => "expr",
        KindClass::Flex => "flex",
        KindClass::Symbol => "symbol",
        KindClass::Stream => "stream",
        KindClass::Action => "action",
    }
}

/// Whether a type node is the bare `none` type.
fn is_none_type(value: &Value) -> bool {
    matches!(value.as_node(), Some(Node::TBuiltin { name, args }) if &**name == "none" && args.is_empty())
}

/// Whether a type is one of the numeric kinds N of 05 §7.
pub(crate) fn is_numeric(ty: &Type) -> bool {
    matches!(ty, Type::Number | Type::Length | Type::Duration | Type::Angle)
}

/// Whether the type can be encoded for persistence (05 §3.4), through names.
pub(crate) fn storable(checker: &Checker<'_>, ty: &Type, _depth: u32) -> bool {
    retained_type(checker, ty, false)
}

/// History retains immutable file references; it does not serialize them.
pub(crate) fn history_type(checker: &Checker<'_>, ty: &Type, _depth: u32) -> bool {
    retained_type(checker, ty, true)
}

fn retained_type(checker: &Checker<'_>, ty: &Type, files: bool) -> bool {
    let mut pending = vec![ty];
    let mut named = BTreeSet::new();
    while let Some(ty) = pending.pop() {
        match ty {
            Type::Thing | Type::Source(_) | Type::Handle(_) | Type::Stream(_) | Type::Action => return false,
            Type::File if !files => return false,
            Type::List(inner) | Type::Map(inner) | Type::Optional(inner) => pending.push(inner),
            Type::Record(fields) => pending.extend(fields.iter().map(|field| &field.ty)),
            Type::Union(members) => pending.extend(members.iter()),
            Type::Named(name) if named.insert(name.clone()) => {
                if let Some(def) = checker.types.named(name) {
                    pending.push(&def.definition);
                }
            }
            _ => {}
        }
    }
    true
}
