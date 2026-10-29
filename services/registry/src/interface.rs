//! Package interface changes follow spec 09 §9. Visual and behavioral
//! internals do not participate in a library's public interface.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use desen_core::binding::Contract;
use desen_core::check::{PackageTypes, package_types};
use desen_core::syntax::{
    document::{Package, ThingTree, TypeDecl},
    node::{DeclEntry, Node},
};
use desen_core::types::{
    self, NamedType, Type, TypeEnv, TypeName,
    lower::{NameContext, lower, lower_param},
};
use desen_core::value::Value;
use desen_store::Files;

use super::{Error, option};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Bump {
    Patch,
    Minor,
    Major,
}

struct Environment {
    engine: PackageTypes,
    names: BTreeMap<TypeName, NamedType>,
}

impl Environment {
    fn new(old: &Package, old_files: &Files, new: &Package, new_files: &Files) -> Result<Self, Error> {
        let mut names = BTreeMap::new();
        fn collect(
            side: &str,
            package: &Package,
            files: &Files,
            names: &mut BTreeMap<TypeName, NamedType>,
        ) -> Result<(), Error> {
            let types = package_types(package);
            for name in types.local_names() {
                if let Some(definition) = types.local(name) {
                    let name = TypeName { package: Some(side.into()), name: name.into() };
                    names.insert(
                        name.clone(),
                        NamedType {
                            name,
                            key: definition.key.clone(),
                            definition: tagged(&definition.definition, side),
                        },
                    );
                }
            }
            let contents = files
                .iter()
                .map(|(path, bytes)| {
                    (path.clone(), desen_core::syntax::document::Content::from_bytes(path, bytes.clone()))
                })
                .collect();
            let folder = desen_core::syntax::folder::read_folder(contents, &[]);
            for (alias, vendored) in folder.dependencies {
                let files = vendored
                    .files
                    .into_iter()
                    .map(|(path, content)| {
                        let bytes = content.bytes().ok_or_else(|| {
                            Error::Invalid(format!("{path}: publication file has no bytes"))
                        })?;
                        Ok((path, bytes.to_vec()))
                    })
                    .collect::<Result<Files, Error>>()?;
                collect(&format!("{side}/{alias}"), &vendored.folder.package, &files, names)?;
            }
            Ok(())
        }
        collect("old", old, old_files, &mut names)?;
        collect("new", new, new_files, &mut names)?;
        Ok(Self { engine: PackageTypes::new(), names })
    }
}

impl TypeEnv for Environment {
    fn named(&self, name: &TypeName) -> Option<&NamedType> {
        if name.is_engine() { self.engine.named(name) } else { self.names.get(name) }
    }
}

fn tagged(ty: &Type, side: &str) -> Type {
    match ty {
        Type::Named(name) if !name.is_engine() => Type::Named(TypeName {
            package: Some(match &name.package {
                Some(alias) => format!("{side}/{alias}").into(),
                None => side.into(),
            }),
            name: name.name.clone(),
        }),
        Type::List(ty) => Type::List(Box::new(tagged(ty, side))),
        Type::Map(ty) => Type::Map(Box::new(tagged(ty, side))),
        Type::Source(ty) => Type::Source(Box::new(tagged(ty, side))),
        Type::Handle(ty) => Type::Handle(Box::new(tagged(ty, side))),
        Type::Stream(ty) => Type::Stream(Box::new(tagged(ty, side))),
        Type::Optional(ty) => Type::Optional(Box::new(tagged(ty, side))),
        Type::Union(members) => {
            Type::Union(members.iter().map(|ty| tagged(ty, side)).collect::<Vec<_>>().into())
        }
        Type::Record(fields) => Type::Record(
            fields
                .iter()
                .map(|field| types::Field { name: field.name.clone(), ty: tagged(&field.ty, side) })
                .collect::<Vec<_>>()
                .into(),
        ),
        _ => ty.clone(),
    }
}

fn written(value: &Value, side: &str) -> Result<Type, Error> {
    lower(value, NameContext::Package)
        .map(|ty| tagged(&ty, side))
        .map_err(|_| Error::Invalid("an interface type cannot be lowered".into()))
}

pub(super) fn compare(
    old: &Package,
    old_files: &Files,
    new: &Package,
    new_files: &Files,
) -> Result<Bump, Error> {
    let environment = Environment::new(old, old_files, new, new_files)?;
    let old_app = option(old, "entry").is_some();
    let new_app = option(new, "entry").is_some();
    if old_app != new_app {
        return Ok(Bump::Major);
    }
    let engine_minor = |package: &Package| {
        option(package, "engine")
            .and_then(|engine| engine.split_once('.'))
            .and_then(|(_, minor)| minor.parse::<u64>().ok())
    };
    let mut bump = if old.language != new.language {
        Bump::Major
    } else if engine_minor(new) > engine_minor(old) {
        Bump::Minor
    } else {
        Bump::Patch
    };
    if new.manifest.renames.as_ref().is_some_and(|renames| {
        renames.entries.iter().any(|rename| matches!(rename.kind.as_str(), "data" | "action"))
    }) {
        bump = Bump::Major;
    }
    if old_app {
        bump = bump.max(contract(old, new, &environment));
        let old_screens = old.screens().map(|(name, tree)| (name.as_str(), tree)).collect::<BTreeMap<_, _>>();
        let new_screens = new.screens().map(|(name, tree)| (name.as_str(), tree)).collect::<BTreeMap<_, _>>();
        bump = bump.max(names(old_screens.keys().copied(), new_screens.keys().copied()));
        for (name, before) in old_screens {
            if let Some(after) = new_screens.get(name) {
                bump = bump.max(parameters(before, after, &environment)?);
                let old_route = before
                    .root()
                    .and_then(|root| root.property("navigation.route"))
                    .map(|member| &member.value);
                let new_route = after
                    .root()
                    .and_then(|root| root.property("navigation.route"))
                    .map(|member| &member.value);
                if old_route != new_route {
                    bump = bump.max(if old_route.is_some() { Bump::Major } else { Bump::Minor });
                }
            }
        }
    } else {
        bump = bump
            .max(names(old.templates.keys().map(String::as_str), new.templates.keys().map(String::as_str)));
        for (name, before) in &old.templates {
            if let Some(after) = new.templates.get(name) {
                bump = bump.max(parameters(before, after, &environment)?);
                bump = bump.max(events(before, after, &environment)?);
                bump = bump.max(names(
                    slots(before).iter().map(String::as_str),
                    slots(after).iter().map(String::as_str),
                ));
            }
        }
        let old_types = old.types.as_ref().map(|file| file.types.as_slice()).unwrap_or_default();
        let new_types = new.types.as_ref().map(|file| file.types.as_slice()).unwrap_or_default();
        bump = bump.max(declarations(old_types, new_types, &environment)?);
        bump = bump.max(names(
            assets(old_files).iter().map(String::as_str),
            assets(new_files).iter().map(String::as_str),
        ));
        let axes = |package: &Package| {
            let mut result = BTreeSet::new();
            for collection in package.variables.values() {
                if let Some(axis) = &collection.axis {
                    result.insert(format!("axis:{}", axis.name));
                    for mode in &axis.modes {
                        result.insert(format!("mode:{}:{mode}", axis.name));
                    }
                }
            }
            result
        };
        bump = bump.max(names(axes(old).iter().map(String::as_str), axes(new).iter().map(String::as_str)));
    }
    Ok(bump)
}

fn names<'a>(old: impl Iterator<Item = &'a str>, new: impl Iterator<Item = &'a str>) -> Bump {
    let old = old.collect::<BTreeSet<_>>();
    let new = new.collect::<BTreeSet<_>>();
    if !old.is_subset(&new) {
        Bump::Major
    } else if old != new {
        Bump::Minor
    } else {
        Bump::Patch
    }
}

fn contract(old: &Package, new: &Package, environment: &Environment) -> Bump {
    let old = Contract::of(old);
    let new = Contract::of(new);
    let mut bump = Bump::Patch;
    for before in old.members() {
        let Some(after) = new.member(&before.name) else {
            continue;
        };
        if before.kind != after.kind
            || before.paginated != after.paginated
            || matches!(before.result, Type::Stream(_)) != matches!(after.result, Type::Stream(_))
        {
            return Bump::Major;
        }
        for param in &before.params {
            let Some(next) = after.param(&param.name) else {
                return Bump::Major;
            };
            let old_type = tagged(&param.ty, "old");
            let new_type = tagged(&next.ty, "new");
            if !types::assignable(&new_type, &old_type, environment) {
                return Bump::Major;
            }
            if !types::equivalent(&old_type, &new_type, environment) {
                bump = Bump::Minor;
            }
        }
        for param in &after.params {
            if before.param(&param.name).is_none() {
                if !param.ty.is_optional() {
                    return Bump::Major;
                }
                bump = Bump::Minor;
            }
        }
        let old_type = tagged(&before.result, "old");
        let new_type = tagged(&after.result, "new");
        if !types::assignable(&old_type, &new_type, environment) {
            return Bump::Major;
        }
        if !types::equivalent(&old_type, &new_type, environment) {
            bump = Bump::Minor;
        }
        if after.errors.iter().any(|kind| !before.errors.contains(kind)) {
            bump = Bump::Minor;
        }
    }
    if new.members().iter().any(|member| old.member(&member.name).is_none()) {
        bump = bump.max(Bump::Minor);
    }
    bump
}

fn params(tree: &ThingTree) -> &[DeclEntry] {
    tree.root()
        .and_then(|root| root.property("structure.parameters"))
        .and_then(|member| match member.value.as_node() {
            Some(Node::Declarations { entries }) => Some(entries.as_slice()),
            _ => None,
        })
        .unwrap_or_default()
}

fn parameters(old: &ThingTree, new: &ThingTree, environment: &Environment) -> Result<Bump, Error> {
    let old = params(old);
    let new = params(new);
    let mut bump = Bump::Patch;
    for before in old {
        let Some(after) = new.iter().find(|entry| entry.name == before.name) else {
            return Ok(Bump::Major);
        };
        let (Some(old_value), Some(new_value)) = (&before.ty, &after.ty) else {
            return Err(Error::Invalid("a parameter has no type".into()));
        };
        let old_type = lower_param(old_value, NameContext::Package)
            .map_err(|_| Error::Invalid("a parameter type cannot be lowered".into()))?;
        let new_type = lower_param(new_value, NameContext::Package)
            .map_err(|_| Error::Invalid("a parameter type cannot be lowered".into()))?;
        if old_type.bind != new_type.bind
            || (before.value.is_some() && after.value.is_none() && !new_type.ty.is_optional())
            || !types::assignable(&tagged(&old_type.ty, "old"), &tagged(&new_type.ty, "new"), environment)
        {
            return Ok(Bump::Major);
        }
        if !types::equivalent(&tagged(&old_type.ty, "old"), &tagged(&new_type.ty, "new"), environment)
            || (before.value.is_none() && after.value.is_some())
        {
            bump = Bump::Minor;
        }
    }
    for after in new {
        if old.iter().any(|entry| entry.name == after.name) {
            continue;
        }
        let ty = after.ty.as_ref().ok_or_else(|| Error::Invalid("a parameter has no type".into()))?;
        let ty = lower_param(ty, NameContext::Package)
            .map_err(|_| Error::Invalid("a parameter type cannot be lowered".into()))?;
        if after.value.is_none() && !ty.ty.is_optional() {
            return Ok(Bump::Major);
        }
        bump = Bump::Minor;
    }
    Ok(bump)
}

fn events(old: &ThingTree, new: &ThingTree, environment: &Environment) -> Result<Bump, Error> {
    let events = |tree: &ThingTree| -> BTreeMap<Rc<str>, Option<Value>> {
        tree.root()
            .and_then(|root| root.property("events.custom"))
            .and_then(|member| match member.value.as_node() {
                Some(Node::EventDeclarations { entries }) => {
                    Some(entries.iter().map(|entry| (entry.name.clone(), entry.payload.clone())).collect())
                }
                _ => None,
            })
            .unwrap_or_default()
    };
    let old = events(old);
    let new = events(new);
    let mut bump = names(old.keys().map(|name| &**name), new.keys().map(|name| &**name));
    for (name, before) in old {
        if let Some(after) = new.get(&name) {
            match (before, after) {
                (None, None) => {}
                (Some(before), Some(after)) => {
                    if !types::equivalent(&written(&before, "old")?, &written(after, "new")?, environment) {
                        bump = Bump::Major;
                    }
                }
                _ => bump = Bump::Major,
            }
        }
    }
    Ok(bump)
}

fn declarations(old: &[TypeDecl], new: &[TypeDecl], environment: &Environment) -> Result<Bump, Error> {
    let mut bump =
        names(old.iter().map(|decl| decl.name.as_str()), new.iter().map(|decl| decl.name.as_str()));
    for before in old {
        let Some(after) = new.iter().find(|decl| decl.name == before.name) else {
            continue;
        };
        if before.key != after.key {
            return Ok(Bump::Major);
        }
        match (&before.alias, &after.alias) {
            (Some(before), Some(after))
                if types::equivalent(&written(before, "old")?, &written(after, "new")?, environment) => {}
            (Some(_), _) | (_, Some(_)) => return Ok(Bump::Major),
            (None, None) => {
                for field in &before.fields {
                    let Some(next) = after.fields.iter().find(|next| next.name == field.name) else {
                        return Ok(Bump::Major);
                    };
                    if !types::equivalent(
                        &written(&field.ty, "old")?,
                        &written(&next.ty, "new")?,
                        environment,
                    ) {
                        return Ok(Bump::Major);
                    }
                }
                for field in &after.fields {
                    if before.fields.iter().any(|old| old.name == field.name) {
                        continue;
                    }
                    if !written(&field.ty, "new")?.is_optional() {
                        return Ok(Bump::Major);
                    }
                    bump = bump.max(Bump::Minor);
                }
            }
        }
    }
    Ok(bump)
}

fn slots(tree: &ThingTree) -> BTreeSet<String> {
    tree.things
        .iter()
        .filter_map(|thing| {
            let member =
                thing.property("structure.slot").or_else(|| thing.property("structure.slot.placeholder"))?;
            match &member.value {
                Value::Symbol(name) => Some(name.to_string()),
                _ => None,
            }
        })
        .collect()
}

fn assets(files: &Files) -> BTreeSet<String> {
    files
        .keys()
        .filter_map(|path| {
            let parts = path.split('/').collect::<Vec<_>>();
            match parts.as_slice() {
                ["assets", kind @ ("images" | "vectors"), filename] => {
                    let stem = filename.rsplit_once('.')?.0.split('@').next()?;
                    Some(format!("{kind}:{stem}"))
                }
                ["assets", "fonts", family, _] => Some(format!("fonts:{family}")),
                _ => None,
            }
        })
        .collect()
}
