//! Exact package/dependency asset bytes and lexical namespace resolution.
//! The resolver selects native Asset/FileRef values; it does not fetch,
//! decode, invent placeholder data, or change the source document.

use crate::diag::Diagnostic;
use crate::syntax::document::{Asset, AssetFormat};
use crate::syntax::folder::Folder;
use std::collections::{BTreeMap, BTreeSet};

pub use crate::value::AssetKind as Kind;

/// Small factual checker inventory: it never retains payload bytes.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct AssetNames(BTreeSet<(Kind, String)>);
impl AssetNames {
    pub(crate) fn of(folder: &Folder) -> Self {
        Self(
            folder
                .images
                .iter()
                .map(|asset| (Kind::Image, asset.name.clone()))
                .chain(folder.vectors.iter().map(|asset| (Kind::Vector, asset.name.clone())))
                .chain(folder.fonts.iter().map(|asset| (Kind::Font, asset.name.clone())))
                .collect(),
        )
    }
    pub(crate) fn contains(&self, kind: Kind, name: &str) -> bool {
        self.0.contains(&(kind, name.to_string()))
    }
    pub(crate) fn heap_bytes(&self, count: crate::base::bytes::Count) -> usize {
        count.set(self.0.len(), std::mem::size_of::<(Kind, String)>())
            + self.0.iter().map(|(_, name)| name.capacity()).sum::<usize>()
    }
}

#[derive(Debug, Clone)]
struct Namespace {
    uses: BTreeSet<String>,
    assets: BTreeMap<(Kind, String), Vec<Asset>>,
}

/// A selected immutable payload, still owned by its actual source namespace.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedAsset {
    pub scope: String,
    pub path: String,
    pub asset: Asset,
    /// Image sampling density; vector/font payloads have density1.
    pub density: u8,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ResolveError {
    UnknownScope,
    UnknownAlias,
    UnknownAsset,
    InvalidDensity,
    InvalidVariant,
}

/// Package-owned font bytes or an actual engine family; no platform font
/// lookup and no fabricated file are used for a bundled engine family.
#[derive(Debug, Clone, PartialEq)]
pub enum FontSource {
    Package(Vec<ResolvedAsset>),
    Engine(&'static str),
}

#[derive(Debug, Clone)]
pub struct Sources {
    namespaces: BTreeMap<String, Namespace>,
}
impl Sources {
    /// The same native source validation precedes payload resolution.
    pub fn from_folder(folder: &Folder) -> Result<Self, Vec<Diagnostic>> {
        if folder.diagnostics.iter().any(Diagnostic::is_error) {
            return Err(folder.diagnostics.clone());
        }
        super::library_sources::resolve_sources(folder)?;
        Ok(Self::collect(folder))
    }

    pub(crate) fn from_document_folder(folder: &Folder) -> Result<Self, Vec<Diagnostic>> {
        if folder.diagnostics.iter().any(Diagnostic::is_error) {
            return Err(folder.diagnostics.clone());
        }
        super::library_sources::resolve_document_sources(folder)?;
        Ok(Self::collect(folder))
    }

    fn collect(folder: &Folder) -> Self {
        let mut namespaces = BTreeMap::new();
        let mut stack = vec![(String::new(), folder)];
        while let Some((scope, folder)) = stack.pop() {
            let uses = folder
                .package
                .manifest
                .uses
                .as_ref()
                .map(|uses| uses.entries.iter().map(|entry| entry.alias.clone()).collect())
                .unwrap_or_default();
            let mut assets = BTreeMap::<(Kind, String), Vec<Asset>>::new();
            for (kind, asset) in folder
                .images
                .iter()
                .map(|asset| (Kind::Image, asset))
                .chain(folder.vectors.iter().map(|asset| (Kind::Vector, asset)))
                .chain(folder.fonts.iter().map(|asset| (Kind::Font, asset)))
            {
                assets.entry((kind, asset.name.clone())).or_default().push(asset.clone());
            }
            namespaces.insert(scope.clone(), Namespace { uses, assets });
            for (alias, source) in &folder.dependencies {
                let path = if scope.is_empty() { alias.clone() } else { format!("{scope}/{alias}") };
                stack.push((path, &source.folder));
            }
        }
        Self { namespaces }
    }

    fn lookup<'a>(
        &'a self,
        scope: &str,
        reference: &'a str,
        kind: Kind,
    ) -> Result<(String, &'a [Asset]), ResolveError> {
        let caller = self.namespaces.get(scope).ok_or(ResolveError::UnknownScope)?;
        let (scope, name) = match reference.split_once("::") {
            Some((alias, name)) => {
                if !caller.uses.contains(alias) {
                    return Err(ResolveError::UnknownAlias);
                }
                (if scope.is_empty() { alias.to_string() } else { format!("{scope}/{alias}") }, name)
            }
            None => (scope.to_string(), reference),
        };
        let namespace = self.namespaces.get(&scope).ok_or(ResolveError::UnknownAlias)?;
        let assets = namespace.assets.get(&(kind, name.to_string())).ok_or(ResolveError::UnknownAsset)?;
        Ok((scope, assets))
    }

    pub fn image(&self, scope: &str, reference: &str, density: f64) -> Result<ResolvedAsset, ResolveError> {
        if !density.is_finite() || density <= 0.0 {
            return Err(ResolveError::InvalidDensity);
        }
        let (scope, assets) = self.lookup(scope, reference, Kind::Image)?;
        let mut candidates = Vec::with_capacity(assets.len());
        for asset in assets {
            let density = match asset.variant.as_deref() {
                None => 1,
                Some("2x") => 2,
                Some("3x") => 3,
                _ => return Err(ResolveError::InvalidVariant),
            };
            candidates.push((density, asset));
        }
        let (selected, asset) = candidates
            .iter()
            .filter(|(candidate, _)| f64::from(*candidate) >= density)
            .min_by_key(|(candidate, _)| *candidate)
            .or_else(|| candidates.iter().max_by_key(|(candidate, _)| *candidate))
            .ok_or(ResolveError::UnknownAsset)?;
        resolved(scope, asset, Kind::Image, *selected)
    }

    pub fn vector(&self, scope: &str, reference: &str) -> Result<ResolvedAsset, ResolveError> {
        let (scope, assets) = self.lookup(scope, reference, Kind::Vector)?;
        resolved(scope, assets.first().ok_or(ResolveError::UnknownAsset)?, Kind::Vector, 1)
    }

    pub fn fonts(&self, scope: &str, reference: &str) -> Result<FontSource, ResolveError> {
        match reference {
            "sans" => return Ok(FontSource::Engine("sans")),
            "mono" => return Ok(FontSource::Engine("mono")),
            "emoji" => return Ok(FontSource::Engine("emoji")),
            _ => {}
        }
        let (scope, assets) = self.lookup(scope, reference, Kind::Font)?;
        assets
            .iter()
            .map(|asset| resolved(scope.clone(), asset, Kind::Font, 1))
            .collect::<Result<Vec<_>, _>>()
            .map(FontSource::Package)
    }
}

fn resolved(scope: String, asset: &Asset, kind: Kind, density: u8) -> Result<ResolvedAsset, ResolveError> {
    let local = match (kind, asset.format) {
        (Kind::Image, AssetFormat::Png | AssetFormat::Jpeg) => format!(
            "assets/images/{}{}.{}",
            asset.name,
            asset.variant.as_ref().map(|variant| format!("@{variant}")).unwrap_or_default(),
            asset.format.extension()
        ),
        (Kind::Vector, AssetFormat::Svg) => format!("assets/vectors/{}.svg", asset.name),
        (Kind::Font, AssetFormat::Ttf) => format!(
            "assets/fonts/{}/{}.ttf",
            asset.name,
            asset.variant.as_deref().ok_or(ResolveError::InvalidVariant)?
        ),
        _ => return Err(ResolveError::InvalidVariant),
    };
    let path = format!(
        "{}{local}",
        scope
            .split('/')
            .filter(|part| !part.is_empty())
            .map(|part| format!("packages/{part}/"))
            .collect::<String>()
    );
    Ok(ResolvedAsset { scope, path, asset: asset.clone(), density })
}
