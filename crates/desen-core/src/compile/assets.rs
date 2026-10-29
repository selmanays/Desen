//! Runtime lexical asset binding; payload ownership stays with source files.
use crate::check::Context;
use crate::runtime::library_assets::AssetNames;
use crate::syntax::document::Package;
use crate::types::{NamedType, TypeEnv, TypeName};
use crate::value::{AssetKind, AssetRef, AssetReference};
use std::collections::BTreeMap;
use std::rc::Rc;

#[derive(Debug)]
struct Namespace {
    package: Rc<str>,
    names: Option<Rc<AssetNames>>,
}
#[derive(Debug)]
pub(super) struct Bindings {
    namespaces: BTreeMap<Rc<str>, Namespace>,
    fonts: [AssetRef; 3],
}
pub(crate) fn package_name(package: &Package) -> Rc<str> {
    let identity = format!("{}/{}", package.manifest.owner, package.manifest.name);
    let version = package.manifest.options.iter().find(|(key, _)| key == "version").and_then(
        |(_, member)| match &member.value {
            crate::value::Value::Text(version) => Some(version),
            _ => None,
        },
    );
    Rc::from(match version {
        Some(version) => format!("{identity}@{version}"),
        None => identity,
    })
}
impl Bindings {
    pub(super) fn new(
        package: &Package,
        dependencies: &[(String, Package)],
        context: Option<&Context>,
    ) -> Self {
        let mut namespaces = BTreeMap::new();
        namespaces.insert(
            Rc::from(""),
            Namespace { package: package_name(package), names: context.and_then(Context::asset_names) },
        );
        for (scope, package) in dependencies {
            namespaces.insert(
                Rc::from(scope.as_str()),
                Namespace {
                    package: package_name(package),
                    names: context.and_then(|context| context.at_path(scope)).and_then(Context::asset_names),
                },
            );
        }
        let (a, b, c) = crate::engine::load::ENGINE_VERSION;
        let engine: Rc<str> = Rc::from(format!("desen@{a}.{b}.{c}"));
        let fonts = ["sans", "mono", "emoji"]
            .map(|stem| AssetRef::bound(AssetKind::Font, engine.clone(), stem, stem));
        Self { namespaces, fonts }
    }
    pub(super) fn resolve(&self, scope: &str, reference: &str, kind: AssetKind) -> Option<AssetRef> {
        let (target, stem) = match reference.split_once("::") {
            Some((alias, stem)) if !alias.contains('/') => {
                (if scope.is_empty() { alias.to_string() } else { format!("{scope}/{alias}") }, stem)
            }
            Some(_) => return None,
            None => (scope.to_string(), reference),
        };
        if !crate::syntax::lexer::is_name(stem) {
            return None;
        }
        let namespace = self.namespaces.get(target.as_str())?;
        let bundled = kind == AssetKind::Font && matches!(stem, "sans" | "mono" | "emoji") && target == scope;
        if bundled {
            return self.fonts.iter().find(|font| font.stem() == stem).cloned();
        }
        if namespace.names.as_ref().is_some_and(|names| !names.contains(kind, stem)) {
            return None;
        }
        let reference = if target.is_empty() { stem.to_string() } else { format!("{target}::{stem}") };
        Some(AssetRef::bound(kind, namespace.package.clone(), stem, &reference))
    }
    pub(super) fn qualified(&self, scope: &str, reference: &str) -> Option<AssetRef> {
        let mut found = None;
        for kind in [AssetKind::Image, AssetKind::Vector, AssetKind::Font] {
            let candidate = self.resolve(scope, reference, kind);
            if candidate.is_some() {
                if found.is_some() {
                    return None;
                }
                found = candidate;
            }
        }
        found
    }
    pub(super) fn heap_bytes(
        &self,
        seen: &mut crate::base::hash::WordSet<usize>,
        count: crate::base::bytes::Count,
    ) -> usize {
        let mut total = count.map(
            self.namespaces.len(),
            std::mem::size_of::<Rc<str>>(),
            std::mem::size_of::<Namespace>(),
        );
        for (scope, namespace) in &self.namespaces {
            total += count.text(scope, seen) + count.text(&namespace.package, seen);
            if let Some(names) = &namespace.names
                && let Some(bytes) = count.shared(
                    Rc::as_ptr(names) as usize,
                    Rc::strong_count(names),
                    2 * std::mem::size_of::<usize>()
                        + std::mem::size_of::<AssetNames>()
                        + names.heap_bytes(count),
                    seen,
                )
            {
                total += bytes;
            }
        }
        total + self.fonts.iter().map(|font| font.bytes(seen, count)).sum::<usize>()
    }
    fn bind_asset(&self, scope: &str, asset: &AssetRef) -> Option<AssetRef> {
        if asset.is_bound() {
            return Some(asset.clone());
        }
        let Some(package) = asset.package() else {
            return self.resolve(scope, asset.reference(), asset.kind());
        };
        if !crate::syntax::lexer::is_pin(package) || !crate::syntax::lexer::is_name(asset.stem()) {
            return None;
        }
        let namespace = self.namespaces.values().find(|namespace| {
            &*namespace.package == package
                && namespace.names.as_ref().is_some_and(|names| names.contains(asset.kind(), asset.stem()))
        })?;
        Some(AssetRef::bound(asset.kind(), namespace.package.clone(), asset.stem(), ""))
    }
    pub(super) fn persistent_reference(&self, asset: &AssetRef) -> Option<AssetReference> {
        if !asset.is_bound() {
            return None;
        }
        let owner = asset.package()?;
        if self.fonts.iter().any(|font| font == asset) {
            return Some(AssetReference::Name(asset.stem().to_string()));
        }
        for (scope, namespace) in &self.namespaces {
            if scope.contains('/') || &*namespace.package != owner {
                continue;
            }
            if namespace.names.as_ref().is_some_and(|names| !names.contains(asset.kind(), asset.stem())) {
                continue;
            }
            return Some(AssetReference::Name(if scope.is_empty() {
                asset.stem().to_string()
            } else {
                format!("{scope}::{}", asset.stem())
            }));
        }
        if !crate::syntax::lexer::is_pin(owner) {
            return None;
        }
        self.namespaces.values().find(|namespace| {
            &*namespace.package == owner
                && namespace.names.as_ref().is_some_and(|names| names.contains(asset.kind(), asset.stem()))
        })?;
        Some(AssetReference::Exact { package: owner.to_string(), stem: asset.stem().to_string() })
    }
}

pub(crate) struct AssetTypes<'a> {
    pub types: &'a dyn TypeEnv,
    pub(super) bindings: &'a Bindings,
    pub(super) scope: &'a str,
}
impl TypeEnv for AssetTypes<'_> {
    fn named(&self, name: &TypeName) -> Option<&NamedType> {
        self.types.named(name)
    }
    fn asset(&self, kind: AssetKind, reference: &str) -> Option<AssetRef> {
        self.bindings.resolve(self.scope, reference, kind)
    }
    fn has_asset_context(&self) -> bool {
        true
    }
    fn bind_asset(&self, asset: &AssetRef) -> Option<AssetRef> {
        self.bindings.bind_asset(self.scope, asset)
    }
}
