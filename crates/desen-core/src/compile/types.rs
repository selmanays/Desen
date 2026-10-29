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
    /// Each dependency's types, qualified with its alias: `ui::Size`.
    vendored: BTreeMap<(Rc<str>, Rc<str>), NamedType>,
    engine: EngineTypes,
}

impl ProgramTypes {
    /// About how many heap bytes the types hold.
    pub(crate) fn heap_bytes(
        &self,
        seen: &mut crate::base::hash::WordSet<usize>,
        count: crate::base::bytes::Count,
    ) -> usize {
        let ProgramTypes { package, vendored, engine } = self;
        let named = std::mem::size_of::<NamedType>();
        let mut total = engine.heap_bytes(seen, count)
            + count.map(package.len(), std::mem::size_of::<Rc<str>>(), named)
            + count.map(vendored.len(), std::mem::size_of::<(Rc<str>, Rc<str>)>(), named);
        for (name, ty) in package {
            total += count.text(name, seen) + ty.heap_bytes(seen, count);
        }
        for ((alias, name), ty) in vendored {
            total += count.text(alias, seen) + count.text(name, seen) + ty.heap_bytes(seen, count);
        }
        total
    }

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
        ProgramTypes { package: types, vendored: BTreeMap::new(), engine }
    }

    /// The actual lexical type environment of one source package. The
    /// dependency list contains real bound alias paths; strip only this
    /// source's ancestor path and retain each descendant's own aliases.
    pub(super) fn for_source(package: &Package, dependencies: &[(String, Package)], scope: &str) -> Self {
        let mut types = Self::new(package);
        let prefix = format!("{scope}/");
        for (path, dependency) in dependencies {
            if let Some(relative) = path.strip_prefix(&prefix) {
                types.add_dependency(&Rc::from(relative), dependency);
            }
        }
        types
    }

    /// Adds a dependency's `types.dsn` and `contract.dsn` types as
    /// `alias::Name`; the names inside them are the dependency's own.
    pub fn add_dependency(&mut self, alias: &Rc<str>, package: &Package) {
        let decls = package
            .types
            .iter()
            .flat_map(|t| t.types.iter())
            .chain(package.contract.iter().flat_map(|c| c.types.iter()));
        for decl in decls {
            if let Some(mut named) = named_type(decl) {
                named.name = TypeName { package: Some(alias.clone()), name: named.name.name.clone() };
                named.definition = qualify(&named.definition, alias);
                self.vendored.insert((alias.clone(), Rc::from(decl.name.as_str())), named);
            }
        }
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
        } else {
            match &name.package {
                None => self.package.get(&name.name),
                Some(alias) => self.vendored.get(&(alias.clone(), name.name.clone())),
            }
        }
    }
}

/// A dependency's type as the program names it, by the dependency's alias
/// path: its own bare names become `ui::Name`, and its own dependency's
/// `icons::Name` becomes `ui/icons::Name`.
pub(crate) fn qualify(ty: &Type, alias: &Rc<str>) -> Type {
    let inner = |t: &Type| Box::new(qualify(t, alias));
    match ty {
        Type::Named(TypeName { package: None, name }) => {
            Type::Named(TypeName { package: Some(alias.clone()), name: name.clone() })
        }
        Type::Named(named @ TypeName { package: Some(package), name }) if !named.is_engine() => {
            let package = Rc::from(format!("{alias}/{package}").as_str());
            Type::Named(TypeName { package: Some(package), name: name.clone() })
        }
        Type::List(t) => Type::List(inner(t)),
        Type::Map(t) => Type::Map(inner(t)),
        Type::Source(t) => Type::Source(inner(t)),
        Type::Handle(t) => Type::Handle(inner(t)),
        Type::Stream(t) => Type::Stream(inner(t)),
        Type::Optional(t) => Type::Optional(inner(t)),
        Type::Record(fields) => Type::Record(
            fields
                .iter()
                .map(|f| crate::types::Field { name: f.name.clone(), ty: qualify(&f.ty, alias) })
                .collect(),
        ),
        Type::Union(members) => Type::Union(members.iter().map(|m| qualify(m, alias)).collect()),
        other => other.clone(),
    }
}

/// Qualifies the declared types of a dependency's layer.
pub(super) fn qualify_layer(layer: &mut super::Layer, alias: &Rc<str>) {
    for param in &mut layer.params {
        param.ty = qualify(&param.ty, alias);
    }
    for local in &mut layer.locals {
        local.ty = qualify(&local.ty, alias);
    }
    for derived in &mut layer.derived {
        derived.ty = derived.ty.as_ref().map(|ty| qualify(ty, alias));
    }
}

pub(crate) fn named_type(decl: &TypeDecl) -> Option<NamedType> {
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
