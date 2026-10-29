//! The type model (spec 05 §3): normal form, assignability, equivalence,
//! kind classes and zero values.
//!
//! Types here are semantic: named types stay names and are resolved through
//! a `TypeEnv`, so recursive types (05 §3.3 item 5) need no cycles in data.
//! Checking, casts and persistence all share this one model.

pub mod engine;
pub mod lower;

use std::collections::BTreeSet;
use std::fmt;
use std::rc::Rc;

use crate::base::bytes::Count;
use crate::base::hash::WordSet;

/// A type name: a package type (`Draft`), a dependency's (`ui::Size`) or an
/// engine type (`desen::Point`, stored with package `"desen"`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct TypeName {
    pub package: Option<Rc<str>>,
    pub name: Rc<str>,
}

impl TypeName {
    pub fn local(name: &str) -> Self {
        TypeName { package: None, name: name.into() }
    }

    pub fn engine(name: &str) -> Self {
        TypeName { package: Some("desen".into()), name: name.into() }
    }

    pub fn is_engine(&self) -> bool {
        self.package.as_deref() == Some("desen")
    }
}

impl fmt::Display for TypeName {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.package {
            Some(package) => write!(f, "{package}::{}", self.name),
            None => f.write_str(&self.name),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Field {
    pub name: Rc<str>,
    pub ty: Type,
}

/// A semantic type. Construct composite types through `Type::union`,
/// `Type::optional` and `Type::symbols` so values stay in normal form
/// (05 §3.2 item 3).
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Type {
    /// The empty type: the element type of `[]`. Never written in source.
    Never,
    /// Standalone `none`: internally `never?` (05 §3.2 item 4).
    None,
    Any,
    Boolean,
    Number,
    Text,
    Length,
    Duration,
    Angle,
    Color,
    Time,
    /// The open `symbol` type.
    Symbol,
    Path,
    Thing,
    File,
    Image,
    Vector,
    Font,
    Expr,
    /// `desen::Flex`, the scalar type of `fr` literals.
    Flex,
    Action,
    List(Box<Type>),
    Map(Box<Type>),
    Source(Box<Type>),
    Handle(Box<Type>),
    Stream(Box<Type>),
    /// A symbol union: members in first-seen order, no duplicates.
    Symbols(Rc<[Rc<str>]>),
    Record(Rc<[Field]>),
    Named(TypeName),
    /// A normalized union: two or more members, none of them a union,
    /// optional, `none`, `never` or `any`; symbol members merged into one
    /// `Symbols` member at the place of the first.
    Union(Rc<[Type]>),
    /// `T?` where T is neither optional nor `none`.
    Optional(Box<Type>),
}

/// A receiver's lookup shape and its present value type. Keep the last
/// name after an optional link so nominal key metadata survives narrowing.
pub(crate) struct Receiver {
    pub base: Type,
    pub present: Type,
    pub nullable: bool,
}

impl TypeName {
    /// About how many heap bytes its names hold, as `count` counts shared
    /// parts.
    pub(crate) fn heap_bytes(&self, seen: &mut WordSet<usize>, count: Count) -> usize {
        self.package.as_ref().map_or(0, |package| count.text(package, seen)) + count.text(&self.name, seen)
    }
}

impl Type {
    /// About how many heap bytes the type holds below itself, as `count`
    /// counts shared parts.
    pub(crate) fn heap_bytes(&self, seen: &mut WordSet<usize>, count: Count) -> usize {
        const RC: usize = 2 * std::mem::size_of::<usize>();
        let size = std::mem::size_of::<Type>();
        // A shared list of parts, counted with what it holds when `count`
        // counts it.
        let shared = |at: *const u8, holders: usize, bytes: usize, seen: &mut WordSet<usize>| {
            count.shared(at as usize, holders, bytes, seen)
        };
        match self {
            Type::List(inner)
            | Type::Map(inner)
            | Type::Source(inner)
            | Type::Handle(inner)
            | Type::Stream(inner)
            | Type::Optional(inner) => size + inner.heap_bytes(seen, count),
            Type::Symbols(members) => {
                let own = RC + members.len() * std::mem::size_of::<Rc<str>>();
                let Some(own) =
                    shared(Rc::as_ptr(members) as *const u8, Rc::strong_count(members), own, seen)
                else {
                    return 0;
                };
                own + members.iter().map(|member| count.text(member, seen)).sum::<usize>()
            }
            Type::Record(fields) => {
                let own = RC + fields.len() * std::mem::size_of::<Field>();
                let Some(own) = shared(Rc::as_ptr(fields) as *const u8, Rc::strong_count(fields), own, seen)
                else {
                    return 0;
                };
                own + fields
                    .iter()
                    .map(|field| count.text(&field.name, seen) + field.ty.heap_bytes(seen, count))
                    .sum::<usize>()
            }
            Type::Named(name) => name.heap_bytes(seen, count),
            Type::Union(members) => {
                let own = RC + members.len() * size;
                let Some(own) =
                    shared(Rc::as_ptr(members) as *const u8, Rc::strong_count(members), own, seen)
                else {
                    return 0;
                };
                own + members.iter().map(|member| member.heap_bytes(seen, count)).sum::<usize>()
            }
            _ => 0,
        }
    }
}

impl NamedType {
    /// About how many heap bytes the definition holds.
    pub(crate) fn heap_bytes(&self, seen: &mut WordSet<usize>, count: Count) -> usize {
        self.name.heap_bytes(seen, count)
            + self.key.as_ref().map_or(0, |key| count.text(key, seen))
            + self.definition.heap_bytes(seen, count)
    }
}

/// A named type's definition.
#[derive(Debug, Clone, PartialEq)]
pub struct NamedType {
    pub name: TypeName,
    /// The `key f` field (05 §3.3 item 4).
    pub key: Option<Rc<str>>,
    pub definition: Type,
}

/// Resolves named types.
pub trait TypeEnv {
    fn named(&self, name: &TypeName) -> Option<&NamedType>;
    /// Lexical asset lookup is supplied only by an owning runtime.
    fn asset(&self, _kind: crate::value::AssetKind, _reference: &str) -> Option<crate::value::AssetRef> {
        None
    }
    fn has_asset_context(&self) -> bool {
        false
    }
    fn bind_asset(&self, asset: &crate::value::AssetRef) -> Option<crate::value::AssetRef> {
        if asset.is_bound() {
            Some(asset.clone())
        } else if asset.package().is_none() {
            self.asset(asset.kind(), asset.reference())
        } else {
            None
        }
    }
}

/// The kind classes of 05 §3.2 item 2. Values of different classes are
/// always distinguishable at runtime.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum KindClass {
    Numeric,
    Object,
    List,
    Duration,
    Time,
    Color,
    Text,
    Boolean,
    Path,
    Thing,
    Handle,
    Source,
    File,
    Image,
    Vector,
    Font,
    Expr,
    Flex,
    Symbol,
    Stream,
    Action,
}

/// Why a union could not be formed (D2404).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum UnionError {
    /// Two members share a kind class.
    SameKindClass(KindClass),
    /// The open `symbol` type next to symbol members.
    SymbolWithMembers,
    /// `any` cannot be a union member.
    AnyMember,
    /// A member appears twice.
    Duplicate,
}

impl Type {
    pub fn datapath() -> Type {
        // 05 §3.1: `datapath` is `list<text | number>`.
        Type::List(Box::new(Type::Union(Rc::from(vec![Type::Text, Type::Number]))))
    }

    pub fn list(element: Type) -> Type {
        Type::List(Box::new(element))
    }

    pub fn map(element: Type) -> Type {
        Type::Map(Box::new(element))
    }

    pub fn symbols<'a>(members: impl IntoIterator<Item = &'a str>) -> Type {
        let mut seen: Vec<Rc<str>> = Vec::new();
        for member in members {
            if !seen.iter().any(|m| &**m == member) {
                seen.push(member.into());
            }
        }
        Type::Symbols(seen.into())
    }

    pub fn record(fields: impl IntoIterator<Item = (Rc<str>, Type)>) -> Type {
        Type::Record(fields.into_iter().map(|(name, ty)| Field { name, ty }).collect::<Vec<_>>().into())
    }

    /// `T?` in normal form: `(T?)?` is `T?`, `none?` is `none`, and a union
    /// member never carries `?` (05 §3.2 item 3).
    pub fn optional(inner: Type) -> Type {
        match inner {
            Type::Optional(_) | Type::None | Type::Any => inner,
            Type::Never => Type::None,
            other => Type::Optional(Box::new(other)),
        }
    }

    /// Builds a union in normal form from any members: flattens nested
    /// unions, folds `none` and optionals into one outer `?`, merges symbol
    /// members, drops `never`, and checks kind-disjointness (05 §3.2).
    /// Named members stay names with no kind class, since nothing resolves
    /// them here; `union_in` resolves them where the named types are known.
    pub fn union(members: impl IntoIterator<Item = Type>) -> Result<Type, UnionError> {
        Type::union_in(members, &NoNames)
    }

    /// `union` with named members resolved through `env`: named types are
    /// structural (05 §3.3 item 4), so a name is classified by what it
    /// stands for (05 §3.2 item 2). A name for a union, an optional, `none`,
    /// symbols or `symbol` is flattened like a nested union, so its symbols
    /// merge with the others and its members are checked one by one. Any
    /// other name keeps its place and takes its definition's kind class. A
    /// name that does not resolve, that is defined as `any` (the stand-in of
    /// a name whose definition is not known yet) or that leads back to
    /// itself has no kind class and is checked only for repetition.
    pub fn union_in(members: impl IntoIterator<Item = Type>, env: &dyn TypeEnv) -> Result<Type, UnionError> {
        let mut optional = false;
        // Each member with its kind class, in order.
        let mut flat: Vec<(Type, Option<KindClass>)> = Vec::new();
        // Each pending member with the names expanded on the way to it.
        let mut stack: Vec<(Type, Vec<TypeName>)> = members.into_iter().map(|m| (m, Vec::new())).collect();
        stack.reverse();
        while let Some((member, mut seen)) = stack.pop() {
            match member {
                Type::Never => {}
                Type::None => optional = true,
                Type::Any => return Err(UnionError::AnyMember),
                Type::Optional(inner) => {
                    optional = true;
                    stack.push((*inner, seen));
                }
                Type::Union(inner) => {
                    for m in inner.iter().rev() {
                        stack.push((m.clone(), seen.clone()));
                    }
                }
                Type::Named(name) => match definition(&name, env, &mut seen) {
                    Some(
                        definition @ (Type::Union(_)
                        | Type::Optional(_)
                        | Type::None
                        | Type::Symbols(_)
                        | Type::Symbol),
                    ) => stack.push((definition, seen)),
                    Some(definition) => flat.push((Type::Named(name), definition.structural_class())),
                    None => flat.push((Type::Named(name), None)),
                },
                other => {
                    let class = other.structural_class();
                    flat.push((other, class));
                }
            }
        }

        let mut result: Vec<Type> = Vec::new();
        let mut symbol_slot: Option<usize> = None;
        let mut symbol_members: Vec<Rc<str>> = Vec::new();
        let mut classes: BTreeSet<KindClass> = BTreeSet::new();
        let mut open_symbol = false;
        for (member, class) in flat {
            match member {
                Type::Symbols(names) => {
                    if symbol_slot.is_none() {
                        symbol_slot = Some(result.len());
                        result.push(Type::Never);
                    }
                    for name in names.iter() {
                        if symbol_members.contains(name) {
                            return Err(UnionError::Duplicate);
                        }
                        symbol_members.push(name.clone());
                    }
                }
                Type::Symbol => {
                    if open_symbol {
                        return Err(UnionError::Duplicate);
                    }
                    open_symbol = true;
                    result.push(Type::Symbol);
                }
                other => {
                    if result.contains(&other) {
                        return Err(UnionError::Duplicate);
                    }
                    if let Some(class) = class
                        && !classes.insert(class)
                    {
                        return Err(UnionError::SameKindClass(class));
                    }
                    result.push(other);
                }
            }
        }
        if open_symbol && !symbol_members.is_empty() {
            return Err(UnionError::SymbolWithMembers);
        }
        if let Some(slot) = symbol_slot
            && let Some(entry) = result.get_mut(slot)
        {
            *entry = Type::Symbols(symbol_members.into());
        }

        let core = match result.len() {
            0 => Type::Never,
            1 => result.pop().unwrap_or(Type::Never),
            _ => Type::Union(result.into()),
        };
        Ok(if optional { Type::optional(core) } else { core })
    }

    /// The kind class of a type written out, without resolving names: a
    /// name has none of its own (`kind_class` resolves it), and neither has
    /// a union, an optional, `none`, `never` or `any`.
    fn structural_class(&self) -> Option<KindClass> {
        Some(match self {
            Type::Number | Type::Length | Type::Angle => KindClass::Numeric,
            Type::Map(_) | Type::Record(_) => KindClass::Object,
            Type::List(_) => KindClass::List,
            Type::Duration => KindClass::Duration,
            Type::Time => KindClass::Time,
            Type::Color => KindClass::Color,
            Type::Text => KindClass::Text,
            Type::Boolean => KindClass::Boolean,
            Type::Path => KindClass::Path,
            Type::Thing => KindClass::Thing,
            Type::Handle(_) => KindClass::Handle,
            Type::Source(_) => KindClass::Source,
            Type::File => KindClass::File,
            Type::Image => KindClass::Image,
            Type::Vector => KindClass::Vector,
            Type::Font => KindClass::Font,
            Type::Expr => KindClass::Expr,
            Type::Flex => KindClass::Flex,
            Type::Stream(_) => KindClass::Stream,
            Type::Action => KindClass::Action,
            Type::Symbol | Type::Symbols(_) => KindClass::Symbol,
            Type::Never | Type::None | Type::Any | Type::Union(_) | Type::Optional(_) | Type::Named(_) => {
                return None;
            }
        })
    }

    /// The kind class, resolving named types through `env` (05 §3.3 item 4).
    pub fn kind_class(&self, env: &dyn TypeEnv) -> Option<KindClass> {
        match self {
            Type::Named(name) => definition(name, env, &mut Vec::new())?.structural_class(),
            other => other.structural_class(),
        }
    }

    pub fn is_optional(&self) -> bool {
        matches!(self, Type::Optional(_) | Type::None | Type::Any)
    }

    /// Whether a field can be omitted, including an alias of an optional
    /// type (05 §3.3). Invalid or missing alias definitions prove nothing.
    pub fn is_optional_in(&self, env: &dyn TypeEnv) -> bool {
        let mut ty = self;
        let mut seen = BTreeSet::new();
        while let Type::Named(name) = ty {
            if !seen.insert(name.clone()) {
                return false;
            }
            let Some(named) = env.named(name) else { return false };
            ty = &named.definition;
        }
        ty.is_optional()
    }

    pub(crate) fn receiver_in(&self, env: &dyn TypeEnv) -> Option<Receiver> {
        let mut at = self.clone();
        let mut present = self.clone();
        let mut nullable = false;
        let mut seen = BTreeSet::new();
        loop {
            match at {
                Type::Named(ref name) => {
                    if !seen.insert(name.clone()) {
                        return None;
                    }
                    at = env.named(name)?.definition.clone();
                }
                Type::Optional(inner) => {
                    nullable = true;
                    at = *inner;
                    present = at.clone();
                }
                Type::None => {
                    return Some(Receiver { base: Type::Never, present: Type::Never, nullable: true });
                }
                base => {
                    nullable |= base == Type::Any;
                    return Some(Receiver { base, present, nullable });
                }
            }
        }
    }

    /// T with an outer `?` removed.
    pub fn non_optional(&self) -> Type {
        match self {
            Type::Optional(inner) => (**inner).clone(),
            Type::None => Type::Never,
            other => other.clone(),
        }
    }
}

/// The environment of `Type::union`: it resolves no name.
struct NoNames;

impl TypeEnv for NoNames {
    fn named(&self, _: &TypeName) -> Option<&NamedType> {
        None
    }
}

/// What `name` stands for: its definition, through names that alias other
/// names. `seen` holds the names already expanded and gets the ones
/// followed here. `None` when a name does not resolve, is defined as
/// `any` or is in `seen`, so that it leads back to itself.
fn definition(name: &TypeName, env: &dyn TypeEnv, seen: &mut Vec<TypeName>) -> Option<Type> {
    let mut name = name.clone();
    loop {
        if seen.contains(&name) {
            return None;
        }
        seen.push(name.clone());
        match &env.named(&name)?.definition {
            Type::Named(next) => name = next.clone(),
            Type::Any => return None,
            other => return Some(other.clone()),
        }
    }
}

/// Resolves `Named` types for comparisons; guards recursion with the pairs
/// already being compared (coinductive: assumed true, 05 §3.3 item 4).
struct Compare<'a> {
    source: &'a dyn TypeEnv,
    target: &'a dyn TypeEnv,
    reversed: bool,
    assumed: Vec<(Type, Type, bool)>,
    exact: bool,
    gradual: bool,
}

/// `S ≤ T` (05 §3.7).
pub fn assignable(s: &Type, t: &Type, env: &dyn TypeEnv) -> bool {
    Compare { source: env, target: env, reversed: false, assumed: Vec::new(), exact: false, gradual: true }
        .le(s, t)
}

/// Assignability that requires no fallible `any` cast, recursively through
/// the same named/aggregate comparison used by normal assignability.
pub(crate) fn guaranteed_assignable(s: &Type, t: &Type, env: &dyn TypeEnv) -> bool {
    Compare { source: env, target: env, reversed: false, assumed: Vec::new(), exact: false, gradual: false }
        .le(s, t)
}

/// `S ≡ T` (05 §3.8 item 1): mutual assignability without number→length
/// conversion and without width subtyping.
pub fn equivalent(s: &Type, t: &Type, env: &dyn TypeEnv) -> bool {
    let mut compare = Compare {
        source: env,
        target: env,
        reversed: false,
        assumed: Vec::new(),
        exact: true,
        gradual: false,
    };
    compare.le(s, t) && compare.reverse_le(t, s)
}

pub(crate) fn assignable_across(s: &Type, t: &Type, source: &dyn TypeEnv, target: &dyn TypeEnv) -> bool {
    Compare { source, target, reversed: false, assumed: Vec::new(), exact: false, gradual: true }.le(s, t)
}

pub(crate) fn equivalent_across(s: &Type, t: &Type, source: &dyn TypeEnv, target: &dyn TypeEnv) -> bool {
    let mut compare =
        Compare { source, target, reversed: false, assumed: Vec::new(), exact: true, gradual: false };
    compare.le(s, t) && compare.reverse_le(t, s)
}

impl Compare<'_> {
    fn reverse_le(&mut self, s: &Type, t: &Type) -> bool {
        std::mem::swap(&mut self.source, &mut self.target);
        self.reversed = !self.reversed;
        let result = self.le(s, t);
        self.reversed = !self.reversed;
        std::mem::swap(&mut self.source, &mut self.target);
        result
    }

    fn resolve(&self, ty: &Type, source: bool) -> Option<Type> {
        let env = if source { self.source } else { self.target };
        match ty {
            Type::Named(name) => env.named(name).map(|def| def.definition.clone()),
            _ => None,
        }
    }

    fn le(&mut self, s: &Type, t: &Type) -> bool {
        if s == t
            && (std::ptr::eq(self.source, self.target)
                || !matches!(
                    s,
                    Type::Named(_)
                        | Type::List(_)
                        | Type::Map(_)
                        | Type::Optional(_)
                        | Type::Handle(_)
                        | Type::Source(_)
                        | Type::Stream(_)
                        | Type::Record(_)
                        | Type::Union(_)
                ))
        {
            return true;
        }
        match (s, t) {
            (Type::Never, _) => return true,
            (_, Type::Any) => return true,
            // any ≤ T through a runtime cast (05 §3.7 item 8).
            (Type::Any, _) => return !self.exact && self.gradual,
            _ => {}
        }
        if matches!(s, Type::Named(_)) || matches!(t, Type::Named(_)) {
            let pair = (s.clone(), t.clone(), self.reversed);
            if self.assumed.contains(&pair) {
                return true;
            }
            let depth = self.assumed.len();
            self.assumed.push(pair);
            let s2 = self.resolve(s, true).unwrap_or_else(|| s.clone());
            let t2 = self.resolve(t, false).unwrap_or_else(|| t.clone());
            let result = (&s2, &t2) != (s, t) && self.le(&s2, &t2);
            self.assumed.truncate(depth);
            return result;
        }
        match (s, t) {
            (Type::None, Type::Optional(_)) => true,
            (Type::Optional(si), Type::Optional(ti)) => self.le(si, ti),
            (Type::Optional(_), _) | (Type::None, _) => false,
            (_, Type::Optional(ti)) => self.le(s, ti),
            (Type::Union(members), _) => members.iter().all(|m| self.le(m, t)),
            (Type::Symbols(members), Type::Union(targets)) => {
                // A symbol union distributes member by member (05 §3.7 item 5).
                let targets = targets.clone();
                members.iter().all(|m| {
                    let single = Type::Symbols(Rc::from(vec![m.clone()]));
                    targets.iter().any(|tj| self.le(&single, tj))
                })
            }
            (_, Type::Union(targets)) => {
                let targets = targets.clone();
                targets.iter().any(|tj| self.le(s, tj))
            }
            (Type::Number, Type::Length) | (Type::Number, Type::Angle) => !self.exact,
            (Type::Symbols(a), Type::Symbols(b)) => a.iter().all(|m| b.contains(m)),
            (Type::Symbols(_), Type::Symbol) => !self.exact,
            (Type::List(a), Type::List(b)) | (Type::Map(a), Type::Map(b)) => self.le(a, b),
            (Type::Handle(a), Type::Handle(b)) | (Type::Stream(a), Type::Stream(b)) => {
                equivalent_with(self, a, b)
            }
            (Type::Source(a), Type::Source(b)) => {
                // source<list<S>> ≤ source<list<any>> (05 §3.7 item 9).
                if !self.exact
                    && matches!(&**b, Type::List(inner) if **inner == Type::Any)
                    && matches!(&**a, Type::List(_))
                {
                    return true;
                }
                equivalent_with(self, a, b)
            }
            (Type::Record(sf), Type::Record(tf)) => {
                if self.exact && sf.len() != tf.len() {
                    return false;
                }
                let (sf, tf) = (sf.clone(), tf.clone());
                tf.iter().all(|field| match sf.iter().find(|f| f.name == field.name) {
                    Some(source) => self.le(&source.ty, &field.ty),
                    // A fallible assignment may fill a missing optional field.
                    // Coverage must also allow an original input carrying an
                    // unknown extra field of that name, so it proves nothing.
                    None => !self.exact && self.gradual && field.ty.is_optional_in(self.target),
                })
            }
            _ => false,
        }
    }
}

fn equivalent_with(compare: &mut Compare<'_>, a: &Type, b: &Type) -> bool {
    let exact = compare.exact;
    compare.exact = true;
    let result = compare.le(a, b) && compare.reverse_le(b, a);
    compare.exact = exact;
    result
}

/// A type's zero value (05 §2.3), described structurally so this module
/// stays independent of the runtime value representation.
#[derive(Debug, Clone, PartialEq)]
pub enum Zero {
    False,
    /// `0` for number and length.
    Zero,
    Duration,
    Angle,
    Flex,
    /// `#00000000`.
    Color,
    Time,
    EmptyText,
    EmptyList,
    EmptyMap,
    None,
    /// The first member of a symbol union.
    Symbol(Rc<str>),
    /// Each required field's zero; optional fields `none`.
    Record(Vec<(Rc<str>, Zero)>),
}

/// The zero value of `ty`, or `None` when the type has none (05 §2.3).
pub fn zero_value(ty: &Type, env: &dyn TypeEnv) -> Option<Zero> {
    zero_value_inner(ty, env, 0)
}

fn zero_value_inner(ty: &Type, env: &dyn TypeEnv, depth: u32) -> Option<Zero> {
    // Named types are finite trees (D2408), but a bad package may still loop.
    if depth > 64 {
        return None;
    }
    Some(match ty {
        Type::Boolean => Zero::False,
        Type::Number | Type::Length => Zero::Zero,
        Type::Duration => Zero::Duration,
        Type::Angle => Zero::Angle,
        Type::Flex => Zero::Flex,
        Type::Color => Zero::Color,
        Type::Time => Zero::Time,
        Type::Text => Zero::EmptyText,
        Type::List(_) => Zero::EmptyList,
        Type::Map(_) => Zero::EmptyMap,
        Type::Optional(_) | Type::None | Type::Any => Zero::None,
        Type::Symbols(members) => Zero::Symbol(members.first()?.clone()),
        Type::Record(fields) => {
            let mut out = Vec::with_capacity(fields.len());
            for field in fields.iter() {
                let zero = if field.ty.is_optional_in(env) {
                    Zero::None
                } else {
                    zero_value_inner(&field.ty, env, depth + 1)?
                };
                out.push((field.name.clone(), zero));
            }
            Zero::Record(out)
        }
        Type::Named(name) => return zero_value_inner(&env.named(name)?.definition, env, depth + 1),
        Type::Union(members) if members.len() == 1 => {
            return zero_value_inner(members.first()?, env, depth + 1);
        }
        Type::Never
        | Type::Symbol
        | Type::Path
        | Type::Thing
        | Type::File
        | Type::Image
        | Type::Vector
        | Type::Font
        | Type::Expr
        | Type::Action
        | Type::Source(_)
        | Type::Handle(_)
        | Type::Stream(_)
        | Type::Union(_) => return None,
    })
}

impl fmt::Display for Type {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn generic(f: &mut fmt::Formatter<'_>, name: &str, inner: &Type) -> fmt::Result {
            write!(f, "{name}<{inner}>")
        }
        match self {
            Type::Never => f.write_str("never"),
            Type::None => f.write_str("none"),
            Type::Any => f.write_str("any"),
            Type::Boolean => f.write_str("boolean"),
            Type::Number => f.write_str("number"),
            Type::Text => f.write_str("text"),
            Type::Length => f.write_str("length"),
            Type::Duration => f.write_str("duration"),
            Type::Angle => f.write_str("angle"),
            Type::Color => f.write_str("color"),
            Type::Time => f.write_str("time"),
            Type::Symbol => f.write_str("symbol"),
            Type::Path => f.write_str("path"),
            Type::Thing => f.write_str("thing"),
            Type::File => f.write_str("file"),
            Type::Image => f.write_str("image"),
            Type::Vector => f.write_str("vector"),
            Type::Font => f.write_str("font"),
            Type::Expr => f.write_str("expr"),
            Type::Flex => f.write_str("desen::Flex"),
            Type::Action => f.write_str("action"),
            Type::List(inner) => generic(f, "list", inner),
            Type::Map(inner) => generic(f, "map", inner),
            Type::Source(inner) => generic(f, "source", inner),
            Type::Handle(inner) => generic(f, "handle", inner),
            Type::Stream(inner) => generic(f, "stream", inner),
            Type::Symbols(members) => {
                for (i, member) in members.iter().enumerate() {
                    if i > 0 {
                        f.write_str(" | ")?;
                    }
                    f.write_str(member)?;
                }
                Ok(())
            }
            Type::Record(fields) => {
                if fields.is_empty() {
                    return f.write_str("{}");
                }
                f.write_str("{ ")?;
                for (i, field) in fields.iter().enumerate() {
                    if i > 0 {
                        f.write_str(", ")?;
                    }
                    write!(f, "{}: {}", field.name, field.ty)?;
                }
                f.write_str(" }")
            }
            Type::Named(name) => write!(f, "{name}"),
            Type::Union(members) => {
                for (i, member) in members.iter().enumerate() {
                    if i > 0 {
                        f.write_str(" | ")?;
                    }
                    write!(f, "{member}")?;
                }
                Ok(())
            }
            Type::Optional(inner) => match &**inner {
                Type::Union(_) | Type::Symbols(_) => write!(f, "({inner})?"),
                _ => write!(f, "{inner}?"),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    #[derive(Default)]
    struct Env(BTreeMap<TypeName, NamedType>);

    impl TypeEnv for Env {
        fn named(&self, name: &TypeName) -> Option<&NamedType> {
            self.0.get(name)
        }
    }

    impl Env {
        fn with(mut self, name: &str, key: Option<&str>, definition: Type) -> Self {
            let type_name = TypeName::local(name);
            self.0.insert(
                type_name.clone(),
                NamedType { name: type_name, key: key.map(Into::into), definition },
            );
            self
        }
    }

    fn field(name: &str, ty: Type) -> (Rc<str>, Type) {
        (name.into(), ty)
    }

    #[test]
    fn unions_normalize() {
        let env = Env::default();
        let t = Type::union([Type::Vector, Type::None]).unwrap();
        assert_eq!(t, Type::optional(Type::Vector));
        assert_eq!(t.to_string(), "vector?");

        let nested =
            Type::union([Type::optional(Type::Text), Type::symbols(["a"]), Type::symbols(["b"])]).unwrap();
        assert_eq!(nested.to_string(), "(text | a | b)?");

        assert_eq!(Type::optional(Type::optional(Type::Text)), Type::optional(Type::Text));
        assert_eq!(Type::union([Type::Never, Type::Number]).unwrap(), Type::Number);
        assert!(assignable(&Type::symbols(["a"]), &nested, &env));
    }

    #[test]
    fn unions_are_kind_disjoint() {
        assert_eq!(
            Type::union([Type::Number, Type::Length]),
            Err(UnionError::SameKindClass(KindClass::Numeric))
        );
        assert_eq!(Type::union([Type::Symbol, Type::symbols(["a"])]), Err(UnionError::SymbolWithMembers));
        assert_eq!(Type::union([Type::Text, Type::Text]), Err(UnionError::Duplicate));
        assert_eq!(Type::union([Type::Any, Type::Text]), Err(UnionError::AnyMember));
        assert!(Type::union([Type::Text, Type::Number, Type::symbols(["auto"])]).is_ok());
    }

    /// 05 §3.2 item 2: a repeated member is D2404, the open `symbol` too.
    #[test]
    fn the_open_symbol_type_is_a_member_once() {
        assert_eq!(Type::union([Type::Symbol, Type::Symbol]), Err(UnionError::Duplicate));
        assert_eq!(
            Type::union([Type::Symbol, Type::Text, Type::optional(Type::Symbol)]),
            Err(UnionError::Duplicate)
        );
        assert_eq!(
            Type::union([Type::Symbol, Type::Text]).map(|t| t.to_string()),
            Ok("symbol | text".to_string())
        );
    }

    /// 05 §3.2 item 2, §3.3 item 4: a named member is classified by what it
    /// stands for, and a named union is flattened into the union.
    #[test]
    fn named_members_are_classified_by_their_definitions() {
        let named = |name: &str| Type::Named(TypeName::local(name));
        let point = Type::record([field("x", Type::Number), field("y", Type::Number)]);
        let env = Env::default()
            .with("Space", None, Type::symbols(["screen", "viewport"]))
            .with("Mode", None, Type::symbols(["light", "dark"]))
            .with("Point", None, point.clone())
            .with("Track", None, Type::union([Type::Length, Type::symbols(["fit"])]).unwrap())
            .with("Money", None, Type::Number)
            .with("Amount", None, named("Money"))
            .with("Maybe", None, Type::optional(Type::Text))
            .with("Pending", None, Type::Any)
            .with("Loop", None, Type::union([named("Loop"), Type::Text]).unwrap());
        let union = |members: &[Type]| Type::union_in(members.to_vec(), &env).map(|t| t.to_string());

        assert_eq!(union(&[named("Space"), named("Point")]), Ok("screen | viewport | Point".to_string()));
        assert_eq!(
            union(&[named("Space"), named("Mode")]),
            Ok("screen | viewport | light | dark".to_string())
        );
        assert_eq!(union(&[named("Maybe"), Type::Number]), Ok("(text | number)?".to_string()));
        assert_eq!(union(&[named("Amount"), Type::Text]), Ok("Amount | text".to_string()));
        assert_eq!(union(&[named("Space"), Type::symbols(["viewport"])]), Err(UnionError::Duplicate));
        assert_eq!(union(&[named("Space"), named("Space")]), Err(UnionError::Duplicate));
        assert_eq!(union(&[named("Space"), Type::Symbol]), Err(UnionError::SymbolWithMembers));
        assert_eq!(
            union(&[named("Track"), Type::Number]),
            Err(UnionError::SameKindClass(KindClass::Numeric))
        );
        assert_eq!(
            union(&[named("Amount"), Type::Angle]),
            Err(UnionError::SameKindClass(KindClass::Numeric))
        );
        assert_eq!(union(&[named("Point"), point]), Err(UnionError::SameKindClass(KindClass::Object)));
        // A name defined as `any` or leading back to itself has no class.
        assert_eq!(union(&[named("Pending"), named("Point")]), Ok("Pending | Point".to_string()));
        assert_eq!(union(&[named("Loop"), Type::Number]), Ok("Loop | text | number".to_string()));
        // Without an environment no name has a class.
        assert_eq!(
            Type::union([named("Money"), Type::Number]).map(|t| t.to_string()),
            Ok("Money | number".to_string())
        );

        assert_eq!(named("Amount").kind_class(&env), Some(KindClass::Numeric));
        assert_eq!(named("Space").kind_class(&env), Some(KindClass::Symbol));
        assert_eq!(named("Track").kind_class(&env), None);
        assert_eq!(named("Unknown").kind_class(&env), None);
    }

    #[test]
    fn assignability_rules() {
        let env = Env::default();
        assert!(assignable(&Type::Number, &Type::Length, &env));
        assert!(!assignable(&Type::Length, &Type::Number, &env));
        assert!(assignable(&Type::None, &Type::optional(Type::Text), &env));
        assert!(!assignable(&Type::optional(Type::Text), &Type::Text, &env));
        assert!(assignable(&Type::Never, &Type::Text, &env));
        assert!(assignable(&Type::list(Type::Never), &Type::list(Type::Text), &env));
        assert!(assignable(&Type::symbols(["a"]), &Type::symbols(["a", "b"]), &env));
        assert!(assignable(&Type::symbols(["a", "b"]), &Type::Symbol, &env));
        assert!(!assignable(&Type::symbols(["c"]), &Type::symbols(["a", "b"]), &env));
        assert!(assignable(&Type::Any, &Type::Text, &env));
        assert!(assignable(&Type::Text, &Type::Any, &env));
        assert!(!assignable(&Type::Text, &Type::Color, &env));
    }

    #[test]
    fn record_width_subtyping_and_equivalence() {
        let env = Env::default();
        let wide = Type::record([field("x", Type::Number), field("y", Type::Number), field("z", Type::Text)]);
        let point = Type::record([field("x", Type::Number), field("y", Type::Number)]);
        let with_optional = Type::record([field("x", Type::Number), field("w", Type::optional(Type::Text))]);
        assert!(assignable(&wide, &point, &env));
        assert!(!assignable(&point, &wide, &env));
        assert!(assignable(&point, &with_optional, &env));
        assert!(!equivalent(&wide, &point, &env));
        assert!(equivalent(&point, &point.clone(), &env));
        assert!(!equivalent(&Type::Number, &Type::Length, &env));
    }

    #[test]
    fn named_recursive_types_compare_coinductively() {
        let node = Type::Named(TypeName::local("Node"));
        let env = Env::default().with(
            "Node",
            Some("id"),
            Type::record([field("id", Type::Text), field("children", Type::list(node.clone()))]),
        );
        let structural = Type::record([field("id", Type::Text), field("children", Type::list(node.clone()))]);
        assert!(assignable(&node, &structural, &env));
        assert!(assignable(&structural, &node, &env));
        assert!(equivalent(&node, &structural, &env));
    }

    #[test]
    fn handles_and_sources_are_invariant() {
        let env = Env::default();
        assert!(!assignable(
            &Type::Handle(Box::new(Type::Number)),
            &Type::Handle(Box::new(Type::Length)),
            &env
        ));
        let sessions = Type::Source(Box::new(Type::list(Type::Text)));
        let any_list = Type::Source(Box::new(Type::list(Type::Any)));
        assert!(assignable(&sessions, &any_list, &env));
        assert!(!assignable(&any_list, &sessions, &env));
    }

    #[test]
    fn zero_values() {
        let env = Env::default().with("Size", None, Type::symbols(["sm", "md"]));
        assert_eq!(zero_value(&Type::Boolean, &env), Some(Zero::False));
        assert_eq!(zero_value(&Type::Named(TypeName::local("Size")), &env), Some(Zero::Symbol("sm".into())));
        assert_eq!(zero_value(&Type::Symbol, &env), None);
        assert_eq!(zero_value(&Type::optional(Type::Thing), &env), Some(Zero::None));
        let record = Type::record([field("a", Type::Text), field("b", Type::optional(Type::Thing))]);
        assert_eq!(
            zero_value(&record, &env),
            Some(Zero::Record(vec![("a".into(), Zero::EmptyText), ("b".into(), Zero::None)]))
        );
        let blocked = Type::record([field("t", Type::Thing)]);
        assert_eq!(zero_value(&blocked, &env), None);
    }
}
