//! Lowering written types to semantic types.
//!
//! Document type nodes (08 §2.6) and the type columns of `data.schema`
//! become `Type`s here. Lowering reports what it cannot map instead of
//! guessing; the checker turns those reports into diagnostics.

use std::rc::Rc;

use super::{Type, TypeName, UnionError};
use crate::syntax::node::Node;
use crate::value::Value;

/// Why a written type could not be lowered.
#[derive(Debug, Clone, PartialEq)]
pub enum LowerError {
    /// A generic without exactly one argument, or a simple type with one (D2402).
    Arity(Rc<str>),
    /// An unknown lowercase built-in name.
    UnknownBuiltin(Rc<str>),
    /// A union that breaks the kind rules (D2404).
    Union(UnionError),
    /// `bind` below the top of a parameter type (D0118).
    NestedBind,
    /// Not a type node.
    NotAType,
}

/// A lowered parameter type: `bind T` keeps the flag apart from the type.
#[derive(Debug, Clone, PartialEq)]
pub struct ParamType {
    pub ty: Type,
    pub bind: bool,
}

/// How bare type names resolve while lowering.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameContext {
    /// Package source: a bare name is a package type (05 §3.3 item 3).
    Package,
    /// `data.schema` columns: a bare name is an engine type (05 §4 item 1).
    Schema,
}

/// Lowers a type node that may carry `bind` at its top.
pub fn lower_param(value: &Value, context: NameContext) -> Result<ParamType, LowerError> {
    match value.as_node() {
        Some(Node::TBind { ty }) => Ok(ParamType { ty: lower(ty, context)?, bind: true }),
        _ => Ok(ParamType { ty: lower(value, context)?, bind: false }),
    }
}

/// Lowers a type node (08 §2.6). A hole is `any` (05 §5.10).
pub fn lower(value: &Value, context: NameContext) -> Result<Type, LowerError> {
    let node = value.as_node().ok_or(LowerError::NotAType)?;
    match node {
        Node::Hole => Ok(Type::Any),
        Node::TBuiltin { name, args } => lower_builtin(name, args, context),
        Node::TNamed { package, name } => Ok(Type::Named(match (package, context) {
            (Some(package), _) => TypeName { package: Some(package.clone()), name: name.clone() },
            (None, NameContext::Schema) => TypeName::engine(name),
            (None, NameContext::Package) => TypeName::local(name),
        })),
        Node::TSymbol { name } => Ok(Type::symbols([&**name])),
        // A collection's type is the package's (02 §8.2); the checker
        // resolves it with the package, which this lowering has not.
        Node::TToken { .. } => Ok(Type::Any),
        Node::TRecord { fields } => {
            let mut out = Vec::with_capacity(fields.len());
            for (name, ty) in fields {
                out.push((name.clone(), lower(ty, context)?));
            }
            Ok(Type::record(out))
        }
        Node::TUnion { members } => {
            let mut out = Vec::with_capacity(members.len());
            for member in members {
                out.push(lower(member, context)?);
            }
            Type::union(out).map_err(LowerError::Union)
        }
        Node::TOptional { ty } => Ok(Type::optional(lower(ty, context)?)),
        Node::TBind { .. } => Err(LowerError::NestedBind),
        _ => Err(LowerError::NotAType),
    }
}

fn lower_builtin(name: &Rc<str>, args: &[Value], context: NameContext) -> Result<Type, LowerError> {
    let generic = |make: fn(Box<Type>) -> Type| -> Result<Type, LowerError> {
        match args {
            [arg] => Ok(make(Box::new(lower(arg, context)?))),
            _ => Err(LowerError::Arity(name.clone())),
        }
    };
    let simple = |ty: Type| if args.is_empty() { Ok(ty) } else { Err(LowerError::Arity(name.clone())) };
    match &**name {
        "list" => generic(Type::List),
        "map" => generic(Type::Map),
        "source" => generic(Type::Source),
        "handle" => generic(Type::Handle),
        "stream" => generic(Type::Stream),
        "action" => simple(Type::Action),
        "any" => simple(Type::Any),
        "angle" => simple(Type::Angle),
        "boolean" => simple(Type::Boolean),
        "color" => simple(Type::Color),
        "datapath" => simple(Type::datapath()),
        "duration" => simple(Type::Duration),
        "expr" => simple(Type::Expr),
        "file" => simple(Type::File),
        "font" => simple(Type::Font),
        "image" => simple(Type::Image),
        "length" => simple(Type::Length),
        "none" => simple(Type::None),
        "number" => simple(Type::Number),
        "path" => simple(Type::Path),
        "symbol" => simple(Type::Symbol),
        "text" => simple(Type::Text),
        "thing" => simple(Type::Thing),
        "time" => simple(Type::Time),
        "vector" => simple(Type::Vector),
        _ => Err(LowerError::UnknownBuiltin(name.clone())),
    }
}

/// Why a type text could not be read.
#[derive(Debug, Clone, PartialEq)]
pub enum TypeTextError {
    /// The text does not parse as a type.
    Syntax(String),
    Lower(LowerError),
}

/// Parses and lowers a type written as text, for example a `data.schema`
/// column (`"PointerButton?"`, `"list<symbol>"`). The text is read through
/// the language's own type grammar (01 §6.11) as the type of a declaration
/// entry, so the two can never disagree.
pub fn lower_text(text: &str, context: NameContext) -> Result<Type, TypeTextError> {
    let source = format!("{{ $t: {text} }}");
    let parsed = crate::syntax::parse_value("structure.parameters", &source).map_err(|diagnostics| {
        TypeTextError::Syntax(diagnostics.first().map(|d| d.message.clone()).unwrap_or_default())
    })?;
    let ty = match parsed.as_node() {
        Some(Node::Declarations { entries }) => entries.first().and_then(|entry| entry.ty.clone()),
        _ => None,
    }
    .ok_or_else(|| TypeTextError::Syntax(format!("`{text}` is not a type")))?;
    lower(&ty, context).map_err(TypeTextError::Lower)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::engine::EngineTypes;
    use crate::types::{Field, assignable};

    fn text(t: &str) -> Type {
        lower_text(t, NameContext::Schema).unwrap()
    }

    #[test]
    fn lowers_builtins_and_generics() {
        assert_eq!(text("number"), Type::Number);
        assert_eq!(text("list<symbol>"), Type::list(Type::Symbol));
        assert_eq!(text("map<any>"), Type::map(Type::Any));
        assert_eq!(text("text?"), Type::optional(Type::Text));
        assert_eq!(text("datapath"), Type::datapath());
    }

    #[test]
    fn lowers_unions_symbols_and_records() {
        assert_eq!(text("add | select"), Type::symbols(["add", "select"]));
        assert_eq!(text("text | none"), Type::optional(Type::Text));
        let record = text("{ x: length, y: length }?");
        let Type::Optional(inner) = record else { panic!("expected optional") };
        let Type::Record(fields) = *inner else { panic!("expected record") };
        assert_eq!(
            fields.to_vec(),
            vec![Field { name: "x".into(), ty: Type::Length }, Field { name: "y".into(), ty: Type::Length }]
        );
    }

    #[test]
    fn schema_names_are_engine_types() {
        let types = EngineTypes::new();
        let point = text("Point");
        assert_eq!(point, Type::Named(TypeName::engine("Point")));
        assert!(assignable(&text("{ x: number, y: number }"), &point, &types));
        let package = lower_text("Node", NameContext::Package).unwrap();
        assert_eq!(package, Type::Named(TypeName::local("Node")));
        assert_eq!(text("desen::Rect"), Type::Named(TypeName::engine("Rect")));
    }

    #[test]
    fn reports_bad_types() {
        assert!(matches!(lower_text("list", NameContext::Schema), Err(TypeTextError::Syntax(_))));
        assert!(matches!(
            lower_text("number<text>", NameContext::Schema),
            Err(TypeTextError::Lower(LowerError::Arity(_)))
        ));
        assert!(matches!(
            lower_text("number | length", NameContext::Schema),
            Err(TypeTextError::Lower(LowerError::Union(_)))
        ));
    }

    #[test]
    fn keeps_bind_apart() {
        let parsed =
            crate::syntax::parse_value("structure.parameters", "{ $checked: bind boolean = false }").unwrap();
        let Some(Node::Declarations { entries }) = parsed.as_node() else { panic!("expected declarations") };
        let ty = entries[0].ty.clone().unwrap();
        assert_eq!(
            lower_param(&ty, NameContext::Package).unwrap(),
            ParamType { ty: Type::Boolean, bind: true }
        );
        assert_eq!(lower(&ty, NameContext::Package), Err(LowerError::NestedBind));
    }
}

#[cfg(test)]
mod schema_types {
    use super::*;
    use crate::schema::{self, Class};

    /// Every value type the schema writes for a leaf or a readout lowers.
    #[test]
    fn every_leaf_type_in_the_schema_lowers() {
        let mut failures = Vec::new();
        for entry in schema::entries() {
            if !matches!(entry.class, Class::Leaf) {
                continue;
            }
            let Some(ty) = entry.ty else { continue };
            if let Err(error) = lower_text(ty, NameContext::Schema) {
                failures.push(format!("{}: `{ty}`: {error:?}", entry.path));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }
}
