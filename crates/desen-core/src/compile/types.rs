//! The package's named types, for the runtime's casts and type tests.

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::syntax::document::{Package, TypeDecl};
use crate::types::engine::EngineTypes;
use crate::types::lower::{NameContext, lower, lower_text};
use crate::types::{NamedType, Type, TypeEnv, TypeName};

/// The named types a running package sees: its own (`types.dsn`,
/// `contract.dsn`) and the engine's `desen::` types.
#[derive(Debug, Clone)]
pub struct ProgramTypes {
    package: BTreeMap<Rc<str>, NamedType>,
    engine: EngineTypes,
}

impl ProgramTypes {
    pub fn new(package: &Package) -> ProgramTypes {
        let mut types = BTreeMap::new();
        let decls = package
            .types
            .iter()
            .flat_map(|t| t.types.iter())
            .chain(package.contract.iter().flat_map(|c| c.types.iter()));
        for decl in decls {
            if let Some(named) = named_type(decl) {
                types.insert(Rc::from(decl.name.as_str()), named);
            }
        }
        let mut engine = crate::check::engine_types();
        register_schema_types(&mut engine);
        ProgramTypes { package: types, engine }
    }

    /// The definition of a named type, following nothing else.
    pub fn resolve(&self, ty: &Type) -> Option<&NamedType> {
        match ty {
            Type::Named(name) => self.named(name),
            _ => None,
        }
    }

    /// The package's named types that declare a `key` (03 §8.3 item 1), in
    /// name order.
    pub fn keyed(&self) -> impl Iterator<Item = &NamedType> {
        self.package.values().filter(|t| t.key.is_some())
    }

    /// `ty` with named types unfolded until it is not a name.
    pub fn unfold(&self, ty: &Type) -> Type {
        let mut current = ty.clone();
        for _ in 0..16 {
            match self.resolve(&current) {
                Some(named) => current = named.definition.clone(),
                None => break,
            }
        }
        current
    }
}

impl TypeEnv for ProgramTypes {
    fn named(&self, name: &TypeName) -> Option<&NamedType> {
        if name.is_engine() {
            self.engine.named(name)
        } else if name.package.is_none() {
            self.package.get(&name.name)
        } else {
            None
        }
    }
}

fn named_type(decl: &TypeDecl) -> Option<NamedType> {
    let definition = match &decl.alias {
        Some(alias) => lower(alias, NameContext::Package).ok()?,
        None => {
            let mut fields = Vec::with_capacity(decl.fields.len());
            for field in &decl.fields {
                fields.push((Rc::from(field.name.as_str()), lower(&field.ty, NameContext::Package).ok()?));
            }
            Type::record(fields)
        }
    };
    Some(NamedType { name: TypeName::local(&decl.name), key: decl.key.as_deref().map(Rc::from), definition })
}

/// `desen::SchemaEntry` and `desen::SchemaArgument` (schema/00 §2), which
/// `self.data.schema.entries` produces; registered unless another stage
/// already did.
fn register_schema_types(engine: &mut EngineTypes) {
    let field = |name: &str, ty: &str| -> Option<(Rc<str>, Type)> {
        Some((Rc::from(name), lower_text(ty, NameContext::Schema).ok()?))
    };
    if engine.get("SchemaArgument").is_none() {
        let fields: Option<Vec<_>> = [
            field("name", "text"),
            field("type", "text"),
            field("default", "any"),
            field("required", "boolean"),
        ]
        .into_iter()
        .collect();
        if let Some(fields) = fields {
            engine.insert("SchemaArgument", Type::record(fields));
        }
    }
    if engine.get("SchemaEntry").is_none() {
        let fields: Option<Vec<_>> = [
            field("path", "path"),
            field(
                "class",
                "leaf | group | alias | mode-group | alternative | readout | handler | declaration \
                 | construct | value | function | request",
            ),
            field("type", "text?"),
            field("default", "any"),
            field("static", "boolean"),
            field("bind", "no | held | edge"),
            field("shorthand", "text?"),
            field("covers", "list<path>"),
            field("composite", "list<text>"),
            field("activators", "list<path>"),
            field("alternatives", "list<symbol>"),
            field("runtime", "no | resolved | effective"),
            field("animatable", "boolean"),
            field("frame", "boolean"),
            field("layout", "boolean"),
            field("range", "text?"),
            field("key", "text?"),
            field("arguments", "list<SchemaArgument>"),
            field("payload", "text?"),
            field("bubbles", "boolean"),
            field("builtins", "list<text>"),
            field("activation", "yes | no | matching-press | inherit"),
            field("conventions", "list<text>"),
            field("gesture", "boolean"),
            field("permission", "symbol?"),
            field("env", "boolean"),
            field("syntax", "text?"),
            field("options", "text"),
            field("tokens", "boolean"),
            field("since", "text"),
            field("order", "number"),
            field("meaning", "text"),
        ]
        .into_iter()
        .collect();
        if let Some(fields) = fields {
            engine.insert("SchemaEntry", Type::record(fields));
        }
    }
}
