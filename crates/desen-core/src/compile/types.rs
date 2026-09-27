//! The package's named types and the small static typing the runtime needs:
//! the element type of a `structure.each` source, for its default key
//! (03 §8.3 item 1).

use std::collections::BTreeMap;
use std::rc::Rc;

use super::{DefId, Program};
use crate::syntax::document::{Package, TypeDecl};
use crate::syntax::node::Node;
use crate::types::engine::EngineTypes;
use crate::types::lower::{NameContext, lower, lower_text};
use crate::types::{NamedType, Type, TypeEnv, TypeName};
use crate::value::Value;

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
        let mut engine = EngineTypes::new();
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

const MAX_DEPTH: u32 = 32;

/// The element type of the `structure.each` source of `def`, when it can be
/// read from declared types; `None` otherwise.
pub(super) fn element_type(program: &Program, def: DefId, source: &Value) -> Option<Type> {
    source_element(program, def, source, 0)
}

/// The source is typed from the thing's lexical parent: it does not see its
/// own line's aliases (05 §6.1 item 8) and runs in the parent's scope.
/// `depth` goes on through aliases, so a source that reaches itself ends.
fn source_element(program: &Program, def: DefId, source: &Value, depth: u32) -> Option<Type> {
    let parent = program.def(def)?.parent?;
    let ty = type_of(program, parent, source, depth + 1)?;
    match program.types.unfold(&ty.non_optional()) {
        Type::List(element) | Type::Map(element) => Some(*element),
        _ => None,
    }
}

/// The static type of an lvalue-like expression, list literal or
/// element-preserving collection call.
fn type_of(program: &Program, def: DefId, value: &Value, depth: u32) -> Option<Type> {
    if depth > MAX_DEPTH {
        return None;
    }
    match value {
        Value::List(items) => literal_list_type(items),
        Value::Text(_) => Some(Type::Text),
        Value::Number(_) => Some(Type::Number),
        Value::Boolean(_) => Some(Type::Boolean),
        Value::Symbol(s) => Some(Type::symbols([&**s])),
        Value::Expr(node) => match &**node {
            Node::Var { name } => var_type(program, def, name, depth + 1),
            Node::Member { target, name } => {
                let target = program.types.unfold(&type_of(program, def, target, depth + 1)?);
                let optional = target.is_optional();
                let field = match program.types.unfold(&target.non_optional()) {
                    Type::Record(fields) => fields.iter().find(|f| f.name == *name).map(|f| f.ty.clone()),
                    Type::Map(element) => Some(Type::optional(*element)),
                    _ => None,
                }?;
                Some(if optional { Type::optional(field) } else { field })
            }
            Node::Index { target, .. } => {
                match program.types.unfold(&type_of(program, def, target, depth + 1)?.non_optional()) {
                    Type::List(element) | Type::Map(element) => Some(Type::optional(*element)),
                    _ => None,
                }
            }
            Node::Select { target, tree, .. } => {
                let target = program.types.unfold(&type_of(program, def, target, depth + 1)?.non_optional());
                let element = if *tree { children_element(program, &target) } else { list_element(&target) };
                element.map(Type::optional)
            }
            Node::Call { function, args } => match &**function {
                "filter" | "reverse" | "slice" | "sort" | "sort-by" | "unique" | "take" | "drop" => {
                    type_of(program, def, args.first()?, depth + 1)
                }
                "tree-flatten" => {
                    let root = program.types.unfold(&type_of(program, def, args.first()?, depth + 1)?);
                    children_element(program, &root.non_optional()).map(Type::list)
                }
                _ => None,
            },
            _ => None,
        },
        _ => None,
    }
}

fn list_element(ty: &Type) -> Option<Type> {
    match ty {
        Type::List(element) => Some((**element).clone()),
        _ => None,
    }
}

/// The node type `N` of a tree type's `children: list<N>` field.
fn children_element(program: &Program, ty: &Type) -> Option<Type> {
    match program.types.unfold(ty) {
        Type::Record(fields) => {
            let children = fields.iter().find(|f| &*f.name == "children")?;
            list_element(&program.types.unfold(&children.ty.non_optional()))
        }
        _ => None,
    }
}

fn literal_list_type(items: &[Value]) -> Option<Type> {
    if items.iter().all(|v| matches!(v, Value::Symbol(_))) {
        let names: Vec<&str> =
            items.iter().filter_map(|v| if let Value::Symbol(s) = v { Some(&**s) } else { None }).collect();
        return Some(Type::list(Type::symbols(names)));
    }
    let first = items.first()?;
    let element = match first {
        Value::Text(_) => Type::Text,
        Value::Number(_) => Type::Number,
        Value::Boolean(_) => Type::Boolean,
        Value::Color(_) => Type::Color,
        _ => return None,
    };
    let same = items.iter().all(|v| std::mem::discriminant(v) == std::mem::discriminant(first));
    same.then(|| Type::list(element))
}

/// The declared type of `$name` seen from `def` (05 §6.1 within one file).
fn var_type(program: &Program, def: DefId, name: &str, depth: u32) -> Option<Type> {
    let mut at = Some(def);
    while let Some(id) = at {
        let d = program.def(id)?;
        if let Some(repeat) = &d.repeat {
            if *repeat.item == *name {
                return source_element(program, id, &repeat.source, depth);
            }
            if repeat.index.as_deref() == Some(name) {
                return Some(Type::Number);
            }
        }
        if let Some(p) = d.layer.params.iter().find(|p| &*p.name == name) {
            return Some(p.ty.clone());
        }
        if let Some(l) = d.layer.locals.iter().find(|l| &*l.name == name) {
            return Some(l.ty.clone());
        }
        if let Some(v) = d.layer.derived.iter().find(|v| &*v.name == name) {
            return match &v.ty {
                Some(ty) => Some(ty.clone()),
                None if depth < MAX_DEPTH => type_of(program, id, &v.value, depth + 1),
                None => None,
            };
        }
        at = d.parent;
    }
    None
}
