//! Immutable facts supplied with the host document: vendored sources are
//! read-only, and their axes participate in the host's mode checks.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};

use crate::syntax::document::{Content, FileKind};
use crate::syntax::folder::Folder;
use crate::value::{Record, Value};

/// The sources outside a bare host `Package` that its check can see.
/// A default context leaves dependencies unseen; `from_folder` supplies
/// the actual folders, including any missing or unparsed sources.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Context {
    pub(super) vendored: Option<Rc<VendoredAxes>>,
    pub(super) variables_unparsed: bool,
    assets: Option<Rc<crate::runtime::library_assets::AssetNames>>,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct VendoredAxes {
    /// Actual source requirements, never dependency manifest declarations.
    pub engine_minors: BTreeMap<u32, u32>,
    pub axes: Vec<(String, Vec<String>)>,
    pub aliases: BTreeSet<String>,
    pub unseen: bool,
    pub sources: BTreeMap<String, Rc<Dependency>>,
}

/// Native declaration, its source-scoped type, and its pagination requirement.
pub(super) type Parameters = Vec<(crate::syntax::node::DeclEntry, crate::types::Type, bool)>;

#[derive(Debug)]
pub(super) struct Dependency {
    pub package: crate::syntax::document::Package,
    pub context: Context,
    pub types_known: bool,
    pub interface_known: bool,
    digest: crate::base::sha256::Digest,
    unavailable_files: Vec<(String, Content)>,
    parameters: std::cell::OnceCell<BTreeMap<String, Parameters>>,
}

impl PartialEq for Dependency {
    fn eq(&self, other: &Self) -> bool {
        self.digest == other.digest && self.unavailable_files == other.unavailable_files
    }
}
impl Eq for Dependency {}

impl Dependency {
    fn from_vendor(source: &crate::syntax::folder::Vendored) -> Self {
        let mut hash = crate::base::sha256::Sha256::new();
        let mut unavailable_files = Vec::new();
        let mut files: Vec<_> = source
            .files
            .iter()
            .filter(|(path, _)| !path.split('/').any(|part| part.starts_with('.')))
            .collect();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        for (path, content) in files {
            hash.update(&(path.len() as u64).to_be_bytes());
            hash.update(path.as_bytes());
            match content.bytes() {
                Some(bytes) => {
                    hash.update(&[1]);
                    hash.update(&(bytes.len() as u64).to_be_bytes());
                    hash.update(bytes);
                }
                None => {
                    hash.update(&[0]);
                    unavailable_files.push((path.clone(), content.clone()));
                }
            }
        }
        Self {
            package: source.folder.package.clone(),
            context: Context::from_folder(&source.folder),
            types_known: !source
                .folder
                .unparsed
                .iter()
                .any(|path| path == "types.dsn" || path == "contract.dsn"),
            interface_known: source.folder.unparsed.is_empty(),
            digest: hash.finish(),
            unavailable_files,
            parameters: std::cell::OnceCell::new(),
        }
    }

    fn parameters(&self, template: &str) -> Option<&Parameters> {
        self.parameters
            .get_or_init(|| super::package::template_parameters(&self.package, &self.context))
            .get(template)
    }
}

impl Context {
    /// Actual sorted vendor paths/bytes, including all transitive files.
    /// A partial source interface is not admitted to immutable code sharing.
    pub(crate) fn source_digest(&self, path: &str) -> Option<crate::base::sha256::Digest> {
        let mut context = self;
        let mut last = None;
        for alias in path.split('/').filter(|alias| !alias.is_empty()) {
            let source = context.source(alias)?;
            last = Some(source);
            context = &source.context;
        }
        let source = last?;
        (source.interface_known && source.types_known).then_some(source.digest)
    }

    pub(super) fn assets(&self) -> Option<&crate::runtime::library_assets::AssetNames> {
        self.assets.as_deref()
    }
    pub(crate) fn with_asset_names(&self, names: Rc<crate::runtime::library_assets::AssetNames>) -> Self {
        Self { assets: Some(names), ..self.clone() }
    }

    pub(crate) fn asset_names(&self) -> Option<Rc<crate::runtime::library_assets::AssetNames>> {
        self.assets.clone()
    }

    pub(crate) fn at_path(&self, path: &str) -> Option<&Self> {
        let mut context = self;
        for alias in path.split('/').filter(|alias| !alias.is_empty()) {
            context = &context.source(alias)?.context;
        }
        Some(context)
    }

    pub(super) fn sources(&self) -> impl Iterator<Item = (&str, &Dependency)> {
        self.vendored
            .iter()
            .flat_map(|vendor| vendor.sources.iter())
            .map(|(alias, source)| (alias.as_str(), source.as_ref()))
    }

    pub(super) fn source(&self, alias: &str) -> Option<&Dependency> {
        self.vendored.as_ref()?.sources.get(alias).map(Rc::as_ref)
    }

    pub(super) fn parameters(&self, qualified: &str) -> Option<(Rc<str>, &Parameters)> {
        let (alias, name) = qualified.split_once("::")?;
        let source = self.source(alias)?;
        Some((Rc::from(alias), source.parameters(name)?))
    }
    pub fn from_folder(folder: &Folder) -> Self {
        if folder.dependencies.is_empty() && folder.embedded.is_empty() {
            return Self {
                vendored: None,
                variables_unparsed: unparsed_variables(folder),
                assets: Some(Rc::new(crate::runtime::library_assets::AssetNames::of(folder))),
            };
        }
        let mut axes = BTreeMap::<String, Vec<String>>::new();
        let mut unseen = false;
        for vendor in folder.dependencies.values().chain(folder.embedded.values()) {
            collect(&vendor.folder, 1, &mut axes, &mut unseen);
        }
        let aliases = folder
            .dependencies
            .iter()
            .filter(|(_, v)| v.folder.has_manifest)
            .map(|(a, _)| a.clone())
            .collect();
        // This context is keyed by immutable vendor records, independent
        // of the host's editable manifest. Visibility is checked at each
        // actual lexical use; vendor graph validation rejects extra folders.
        let sources = folder
            .dependencies
            .iter()
            .filter(|(_, source)| source.folder.has_manifest)
            .map(|(alias, source)| (alias.clone(), Rc::new(Dependency::from_vendor(source))))
            .collect();
        Self {
            vendored: Some(Rc::new(VendoredAxes {
                axes: axes.into_iter().collect(),
                aliases,
                unseen,
                engine_minors: crate::editor::requirements::vendored_minors(folder),
                sources,
            })),
            variables_unparsed: unparsed_variables(folder),
            assets: Some(Rc::new(crate::runtime::library_assets::AssetNames::of(folder))),
        }
    }

    pub(crate) fn vendored_engine_minor(&self, major: u32) -> u32 {
        self.vendored.as_ref().and_then(|v| v.engine_minors.get(&major)).copied().unwrap_or(0)
    }

    /// Whether every source that can contribute a shared mode axis is known.
    pub(crate) fn mode_sources_complete(&self, manifest: &crate::syntax::document::Manifest) -> bool {
        if self.variables_unparsed {
            return false;
        }
        let uses = manifest.uses.as_ref().map_or(&[][..], |uses| uses.entries.as_slice());
        match &self.vendored {
            Some(found) => !found.unseen && uses.iter().all(|u| found.aliases.contains(&u.alias)),
            None => uses.is_empty(),
        }
    }

    pub(crate) fn axes(&self) -> &[(String, Vec<String>)] {
        self.vendored.as_ref().map_or(&[], |v| &v.axes)
    }
}

fn unparsed_variables(folder: &Folder) -> bool {
    folder.unparsed.iter().any(|path| matches!(FileKind::of_path(path), Some((FileKind::Variables, _))))
}

fn collect(folder: &Folder, depth: usize, axes: &mut BTreeMap<String, Vec<String>>, unseen: &mut bool) {
    if depth > 8 {
        *unseen = true;
        return;
    }
    *unseen |= !folder.has_manifest || unparsed_variables(folder);
    *unseen |= folder.package.manifest.uses.as_ref().is_some_and(|uses| {
        uses.entries.iter().any(|u| !folder.dependencies.get(&u.alias).is_some_and(|v| v.folder.has_manifest))
    });
    for axis in folder.package.variables.values().filter_map(|c| c.axis.as_ref()) {
        let modes = axes.entry(axis.name.clone()).or_default();
        for mode in &axis.modes {
            if !modes.contains(mode) {
                modes.push(mode.clone());
            }
        }
    }
    for vendor in folder.dependencies.values().chain(folder.embedded.values()) {
        collect(&vendor.folder, depth + 1, axes, unseen);
    }
}

// Host edits preserve these two immutable records. Weak keys do not keep
// old asset data alive, and an address reused after drop is never a hit.
struct Key([Option<Weak<Record>>; 2]);

impl Key {
    fn of(document: &Value) -> Self {
        let record = |name| match document {
            Value::Record(root) => match root.get(name) {
                Some(Value::Record(value)) => Some(Rc::downgrade(value)),
                _ => None,
            },
            _ => None,
        };
        Self([record("dependencies"), record("embedded")])
    }

    fn same(&self, other: &Self) -> bool {
        self.0.iter().zip(&other.0).all(|(a, b)| match (a, b) {
            (Some(a), Some(b)) => a.upgrade().is_some() && a.ptr_eq(b),
            (None, None) => true,
            _ => false,
        })
    }
}

thread_local! {
    static VENDORS: RefCell<Vec<(Key, Rc<VendoredAxes>)>> = const { RefCell::new(Vec::new()) };
}

pub(crate) fn remember_folder(document: &Value, context: &Context) {
    if let Some(vendored) = &context.vendored {
        VENDORS.with(|cache| {
            let mut cache = cache.borrow_mut();
            cache.insert(0, (Key::of(document), vendored.clone()));
            cache.truncate(super::CACHE_SIZE);
        });
    }
}

/// The vendored files, not a vendored value's derived `document` field,
/// are authoritative. A writer can seed this cache directly from a folder.
pub(crate) fn document_context(document: &Value, files: &[(String, Content)]) -> Context {
    let assets = crate::syntax::read_folder(
        files.iter().filter(|(path, _)| path.starts_with("assets/")).cloned().collect(),
        &[],
    );
    let assets = Some(Rc::new(crate::runtime::library_assets::AssetNames::of(&assets)));
    if let Value::Record(root) = document
        && ["dependencies", "embedded"].iter().all(|name| match root.get(name) {
            Some(Value::Record(map)) => map.is_empty(),
            _ => true,
        })
    {
        return Context { assets, ..Context::default() };
    }
    let key = Key::of(document);
    if let Some(vendored) = VENDORS.with(|cache| {
        let mut cache = cache.borrow_mut();
        let at = cache.iter().position(|(found, _)| key.same(found))?;
        let row = cache.remove(at);
        let found = row.1.clone();
        cache.insert(0, row);
        Some(found)
    }) {
        return Context { vendored: Some(vendored), variables_unparsed: false, assets };
    }
    let files = files
        .iter()
        .filter(|(p, _)| p.starts_with("packages/") || p.starts_with("embedded/"))
        .cloned()
        .collect();
    let mut context = Context::from_folder(&crate::syntax::read_folder(files, &[]));
    context.assets = assets;
    remember_folder(document, &context);
    context
}
