//! Package image/SVG validation and actual native-resource ownership.
use super::scope::Cx;
use super::world::Effect;
use super::world::{G, NodeKind};
use crate::base::bytes::Count;
use crate::base::memory::{Allocation, Memory};
use crate::base::sha256::{Digest, sha256};
use crate::eval::{EvalError, EvalResult};
use crate::raster::{DecodeError, Pixels, Resolved as ResolvedImage};
use crate::reactive::NodeId;
use crate::schema::Leaf;
use crate::syntax::document::Asset;
use crate::syntax::folder::Folder;
use crate::value::{AssetKind, FileRef, ThingRef, Value, WeakFileRef};
use desen_frame::{Request, Response};
use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, BTreeSet};
use std::rc::{Rc, Weak};
mod fetch;

#[derive(Debug, Clone, Copy)]
struct Metadata {
    key: Digest,
    width: u32,
    height: u32,
}
impl Metadata {
    fn of(pixels: &Pixels) -> Self {
        Self { key: pixels.key, width: pixels.width, height: pixels.height }
    }
}
#[derive(Debug, Clone)]
struct Variant {
    density: u8,
    file: FileRef,
}
#[derive(Debug)]
struct Input {
    thing: ThingRef,
    node: NodeId,
    availability: NodeId,
    last: Option<Value>,
    held_upper: usize,
    reads: Vec<NodeId>,
}

/// One actual response/resource ticket. Strong handles belong to frozen
/// input scopes; the shared fetch ledger keeps only weak registrations.
#[derive(Debug)]
pub(crate) struct ImageLease {
    request: u64,
    source: Value,
    density: f64,
    resolved: RefCell<Result<Option<ResolvedImage>, DecodeError>>,
    revision: Cell<u64>,
    retired: Rc<RefCell<fetch::Retired>>,
}
impl PartialEq for ImageLease {
    fn eq(&self, other: &Self) -> bool {
        std::ptr::eq(self, other)
    }
}
impl Drop for ImageLease {
    fn drop(&mut self) {
        let owner = self as *const Self as usize;
        self.retired.borrow_mut().push((self.request, owner));
    }
}
impl ImageLease {
    pub(crate) fn read(&self) -> Result<Option<ResolvedImage>, DecodeError> {
        self.resolved.borrow().clone()
    }
    pub(crate) fn revision(&self) -> u64 {
        self.revision.get()
    }
    #[cfg(test)]
    pub(crate) fn shared_heap(
        lease: &Rc<Self>,
        count: Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        count
            .shared(
                Rc::as_ptr(lease) as usize,
                Rc::strong_count(lease),
                2 * std::mem::size_of::<usize>() + std::mem::size_of::<Self>(),
                seen,
            )
            .map_or(0, |header| header + lease.source.bytes(seen, count))
    }
}
#[derive(Debug)]
struct VectorAsset {
    file: FileRef,
    parsed: Option<Result<Rc<crate::paint::svg::Document>, String>>,
}
#[derive(Debug, Default)]
pub struct Catalog {
    assets: BTreeMap<String, BTreeMap<String, Vec<Variant>>>,
    vectors: BTreeMap<String, BTreeMap<String, VectorAsset>>,
    active_vectors: BTreeSet<(String, String)>,
    vector_errors_bytes: usize,
    active_vector_names_bytes: usize,
    // File identity caches only immutable metadata/errors, never pixel owners.
    files: BTreeMap<(usize, usize), (WeakFileRef, Result<Metadata, DecodeError>)>,
    pool: BTreeMap<Digest, Weak<Pixels>>,
    // Ownership follows an actual mounting and source leaf, not file history.
    active: BTreeMap<(u64, Leaf), Rc<Pixels>>,
    inspected: BTreeMap<Digest, Result<Metadata, DecodeError>>,
    memory: Memory,
    decodes: usize,
    asset_table_bytes: [usize; 2],
    tables: Option<Allocation>,
    inputs: BTreeMap<(u64, Leaf), Input>,
    dirty: BTreeSet<(u64, Leaf)>,
    inputs_upper: u128,
    input_reads_bytes: usize,
    touched: Vec<(u64, Leaf)>,
    fetches: fetch::Fetches,
    image_requests: Vec<Request>,
    image_revision: u64,
}
impl Catalog {
    pub fn from_folder(folder: &Folder) -> Self {
        let mut catalog = Self::default();
        catalog.collect(folder);
        Self::prepare_source(catalog, false)
    }
    /// A fresh independent cache/ledger with the exact immutable source files.
    pub(crate) fn fork_source(&self) -> Self {
        let vectors = self
            .vectors
            .iter()
            .map(|(package, namespace)| {
                (
                    package.clone(),
                    namespace
                        .iter()
                        .map(|(name, asset)| {
                            (name.clone(), VectorAsset { file: asset.file.clone(), parsed: None })
                        })
                        .collect(),
                )
            })
            .collect();
        Self::prepare_source(Self { assets: self.assets.clone(), vectors, ..Self::default() }, true)
    }
    fn prepare_source(mut catalog: Self, shared_payloads: bool) -> Self {
        for namespace in catalog.assets.values_mut() {
            for variants in namespace.values_mut() {
                variants.sort_by_key(|v| v.density);
            }
        }
        catalog.asset_table_bytes = [Count::Least, Count::Most].map(|count| {
            let outer = count.map(
                catalog.assets.len(),
                std::mem::size_of::<String>(),
                std::mem::size_of::<BTreeMap<String, Vec<Variant>>>(),
            );
            catalog.assets.iter().fold(outer, |total, (package, namespace)| {
                let nodes = count.map(
                    namespace.len(),
                    std::mem::size_of::<String>(),
                    std::mem::size_of::<Vec<Variant>>(),
                );
                let buffers = namespace
                    .iter()
                    .map(|(name, variants)| {
                        name.capacity() + variants.capacity() * std::mem::size_of::<Variant>()
                    })
                    .sum::<usize>();
                total.saturating_add(package.capacity()).saturating_add(nodes).saturating_add(buffers)
            })
        });
        let mut buffers = std::collections::BTreeSet::new();
        let mut seen = crate::base::hash::WordSet::default();
        for variants in catalog.assets.values().flat_map(|namespace| namespace.values()) {
            for variant in variants {
                if !shared_payloads
                    && let Some(bytes) = variant.file.bytes()
                    && buffers.insert((bytes.as_ptr() as usize, bytes.len()))
                {
                    catalog.asset_table_bytes[0] += bytes.len();
                }
                catalog.asset_table_bytes[1] = catalog.asset_table_bytes[1]
                    .saturating_add(Value::File(variant.file.clone()).heap_bytes(&mut seen));
            }
        }
        for (i, count) in [Count::Least, Count::Most].into_iter().enumerate() {
            catalog.asset_table_bytes[i] += count.map(
                catalog.vectors.len(),
                std::mem::size_of::<String>(),
                std::mem::size_of::<BTreeMap<String, VectorAsset>>(),
            );
            for (package, namespace) in &catalog.vectors {
                catalog.asset_table_bytes[i] += package.capacity()
                    + count.map(
                        namespace.len(),
                        std::mem::size_of::<String>(),
                        std::mem::size_of::<VectorAsset>(),
                    );
                for (name, asset) in namespace {
                    catalog.asset_table_bytes[i] += name.capacity();
                    if i == 0 {
                        if !shared_payloads
                            && let Some(bytes) = asset.file.bytes()
                            && buffers.insert((bytes.as_ptr() as usize, bytes.len()))
                        {
                            catalog.asset_table_bytes[0] += bytes.len();
                        }
                    } else {
                        catalog.asset_table_bytes[1] += Value::File(asset.file.clone()).heap_bytes(&mut seen);
                    }
                }
            }
        }
        catalog.account_tables();
        catalog
    }
    pub(crate) fn file_image(&mut self, file: &FileRef) -> Option<crate::value::ImageRef> {
        let bytes = file.bytes()?;
        let metadata = self.dimensions(file).ok()?;
        Some(crate::value::ImageRef::validated(bytes.to_vec(), metadata.key, metadata.width, metadata.height))
    }
    pub fn retained_pixel_bytes(&self) -> usize {
        self.pool.values().filter_map(Weak::upgrade).map(|pixels| pixels.pixels.capacity()).sum()
    }
    pub(crate) fn allocation_memory(&self) -> Memory {
        self.memory.clone()
    }
    pub fn allocation_bounds(&self) -> (usize, usize) {
        (self.memory.current(), self.memory.most())
    }
    pub fn peak_allocation_bytes(&self) -> usize {
        self.memory.peak()
    }
    pub fn decode_count(&self) -> usize {
        self.decodes
    }
    pub(crate) fn vector_document(
        &mut self,
        source: &Value,
    ) -> crate::eval::EvalResult<Option<Rc<crate::paint::svg::Document>>> {
        let Value::Asset(asset) = source else {
            return if source.is_none() {
                Ok(None)
            } else {
                Err(EvalError::new("R7403", "The SVG source is not an asset."))
            };
        };
        if asset.kind() != AssetKind::Vector || !asset.is_bound() {
            return Err(EvalError::new("R7403", "The SVG source has no bound source identity."));
        }
        let package =
            asset.package().ok_or_else(|| EvalError::new("R7403", "The SVG source owner is absent."))?;
        let memory = self.memory.clone();
        let stem = asset.stem();
        let entry = self
            .vectors
            .get_mut(package)
            .and_then(|namespace| namespace.get_mut(stem))
            .ok_or_else(|| EvalError::new("R7403", "The SVG source payload is absent."))?;
        let first = entry.parsed.is_none();
        let result = entry
            .parsed
            .get_or_insert_with(|| crate::paint::svg::Document::read(entry.file.clone(), &memory))
            .clone();
        let cached_error_bytes =
            entry.parsed.as_ref().and_then(|result| result.as_ref().err()).map_or(0, String::capacity);
        if first {
            match &result {
                Ok(_) => {
                    let key = (package.to_owned(), stem.to_owned());
                    let bytes = key.0.capacity() + key.1.capacity();
                    if self.active_vectors.insert(key) {
                        self.active_vector_names_bytes += bytes;
                    }
                }
                Err(_) => self.vector_errors_bytes += cached_error_bytes,
            }
        }
        self.account_tables();
        result.map(Some).map_err(|message| EvalError::new("R7403", message))
    }
    fn collect(&mut self, folder: &Folder) {
        // Compile's actual package/version identity is also the payload key.
        // Alias spelling never becomes asset identity or a second Value kind.
        let package = crate::compile::package_name(&folder.package);
        for vector in &folder.vectors {
            self.vectors
                .entry(package.to_string())
                .or_default()
                .insert(vector.name.clone(), VectorAsset { file: vector.data.clone(), parsed: None });
        }
        let mut namespace = BTreeMap::<String, Vec<Variant>>::new();
        for asset in &folder.images {
            let density = match asset.variant.as_deref() {
                Some("2x") => 2,
                Some("3x") => 3,
                _ => 1,
            };
            namespace
                .entry(asset.name.clone())
                .or_default()
                .push(Variant { density, file: asset.data.clone() });
        }
        self.assets.entry(package.to_string()).or_insert(namespace);
        for vendor in folder.dependencies.values() {
            self.collect(&vendor.folder);
        }
        for vendor in folder.embedded.values() {
            self.collect(&vendor.folder);
        }
    }
    fn metadata(&self, file: &FileRef) -> Option<Result<Metadata, DecodeError>> {
        let bytes = file.bytes()?;
        self.files
            .get(&(bytes.as_ptr() as usize, bytes.len()))
            .filter(|(seen, _)| seen.upgrade().is_some_and(|seen| FileRef::ptr_eq(&seen, file)))
            .map(|(_, value)| *value)
    }
    fn decoded(&mut self, file: &FileRef) -> Result<Rc<Pixels>, DecodeError> {
        let known = self.metadata(file).transpose()?;
        let bytes = file.bytes().ok_or(DecodeError::MissingBytes)?;
        let key = known.map_or_else(|| sha256(bytes), |metadata| metadata.key);
        if let Some(pixels) = self.pool.get(&key).and_then(Weak::upgrade) {
            if known.is_none() {
                self.files.insert(
                    (bytes.as_ptr() as usize, bytes.len()),
                    (file.downgrade(), Ok(Metadata::of(&pixels))),
                );
                self.account_tables();
            }
            return Ok(pixels);
        }
        self.decodes += 1;
        let result = Pixels::decode_key(bytes, key, &self.memory);
        if known.is_none() {
            self.files.insert(
                (bytes.as_ptr() as usize, bytes.len()),
                (
                    file.downgrade(),
                    result.as_ref().map(|pixels| Metadata::of(pixels)).map_err(|error| *error),
                ),
            );
        }
        if let Ok(pixels) = &result {
            self.pool.insert(key, Rc::downgrade(pixels));
        }
        self.account_tables();
        result
    }
    fn dimensions(&mut self, file: &FileRef) -> Result<Metadata, DecodeError> {
        if let Some(result) = self.metadata(file) {
            return result;
        }
        let bytes = file.bytes().ok_or(DecodeError::MissingBytes)?;
        let key = sha256(bytes);
        let result = if let Some(result) = self.inspected.get(&key) {
            *result
        } else {
            let dimensions = crate::raster::inspect(bytes, &self.memory);
            let result = dimensions.map(|(width, height)| Metadata { key, width, height });
            self.inspected.insert(key, result);
            result
        };
        self.files.insert((bytes.as_ptr() as usize, bytes.len()), (file.downgrade(), result));
        self.account_tables();
        result
    }
    /// Validate every image, including dependencies/embedded packages, at
    /// LOAD. Diagnostics retain the real archive path. Runtime failures
    /// remain image errors and are not translated into LOAD diagnostics.
    pub fn validate(&mut self, folder: &Folder) -> Vec<crate::diag::Diagnostic> {
        let mut diagnostics = Vec::new();
        self.validate_folder(folder, "", &mut diagnostics);
        self.account_tables();
        diagnostics
    }
    fn validate_folder(&mut self, folder: &Folder, prefix: &str, out: &mut Vec<crate::diag::Diagnostic>) {
        for asset in &folder.vectors {
            let result = crate::paint::svg::Document::read(asset.data.clone(), &self.memory);
            if let Err(message) = &result {
                out.push(
                    crate::diag::Diagnostic::new("D6301", message)
                        .in_file(format!("{prefix}assets/vectors/{}.svg", asset.name)),
                );
            }
        }

        let mut groups: BTreeMap<&str, Vec<(&Asset, Metadata, u8)>> = BTreeMap::new();
        for asset in &folder.images {
            let suffix = asset.variant.as_ref().map_or(String::new(), |variant| format!("@{variant}"));
            let path = format!("{prefix}assets/images/{}{suffix}.{}", asset.name, asset.format.extension());
            match self.dimensions(&asset.data) {
                Ok(metadata) => {
                    let density = match asset.variant.as_deref() {
                        Some("2x") => 2,
                        Some("3x") => 3,
                        _ => 1,
                    };
                    groups.entry(&asset.name).or_default().push((asset, metadata, density));
                }
                Err(error) => {
                    let code = if error == DecodeError::Limit { "D6303" } else { "D6302" };
                    out.push(
                        crate::diag::Diagnostic::new(
                            code,
                            "The image cannot be decoded within the package image rules.",
                        )
                        .in_file(&path),
                    );
                }
            }
        }
        for variants in groups.values_mut() {
            variants.sort_by_key(|(_, _, density)| *density);
            let (first, lowest, low_density) = variants[0];
            let (w, h) = (
                f64::from(lowest.width) / f64::from(low_density),
                f64::from(lowest.height) / f64::from(low_density),
            );
            for &(asset, metadata, density) in variants.iter().skip(1) {
                if asset.format != first.format
                    || (f64::from(metadata.width) - w * f64::from(density)).abs() > 1.0
                    || (f64::from(metadata.height) - h * f64::from(density)).abs() > 1.0
                {
                    let suffix =
                        asset.variant.as_ref().map_or(String::new(), |variant| format!("@{variant}"));
                    let path =
                        format!("{prefix}assets/images/{}{suffix}.{}", asset.name, asset.format.extension());
                    out.push(
                        crate::diag::Diagnostic::new(
                            "D6304",
                            "The image density variants have inconsistent formats or logical sizes.",
                        )
                        .in_file(&path),
                    );
                }
            }
        }
        for (alias, vendor) in &folder.dependencies {
            self.validate_folder(&vendor.folder, &format!("{prefix}packages/{alias}/"), out);
        }
        for (pin, vendor) in &folder.embedded {
            self.validate_folder(&vendor.folder, &format!("{prefix}embedded/{pin}/"), out);
        }
    }
    pub fn resolve(
        &mut self,
        owner: u64,
        leaf: Leaf,
        source: &Value,
        density: f64,
    ) -> Result<Option<ResolvedImage>, DecodeError> {
        let result = self.resolve_source(source, density);
        match &result {
            Ok(Some(image)) => {
                self.active.insert((owner, leaf), image.pixels.clone());
            }
            _ => {
                self.active.remove(&(owner, leaf));
            }
        }
        self.account_tables();
        result
    }
    pub(crate) fn lease_existing(
        &mut self,
        source: &Value,
        density: f64,
        resolved: Result<Option<ResolvedImage>, DecodeError>,
    ) -> Option<Rc<ImageLease>> {
        let Value::Text(url) = source else { return None };
        let id = self.fetches.find(url)?;
        let lease = self.fetches.lease(id, source.clone(), density, resolved, &self.memory);
        self.account_tables();
        lease
    }
    pub(crate) fn image_revision(&self) -> u64 {
        self.image_revision
    }
    pub(crate) fn take_image_requests(&mut self) -> Vec<Request> {
        let requests = std::mem::take(&mut self.image_requests);
        self.account_tables();
        requests
    }
    /// Resolve through the same actual source/cache owner without replacing
    /// the currently painted mounting's active leaf with an exit endpoint.
    pub(crate) fn snapshot(
        &mut self,
        source: &Value,
        density: f64,
    ) -> Result<Option<ResolvedImage>, DecodeError> {
        let result = self.resolve_source(source, density);
        self.account_tables();
        result
    }
    fn resolve_source(&mut self, source: &Value, density: f64) -> Result<Option<ResolvedImage>, DecodeError> {
        match source {
            Value::None => Ok(None),
            Value::Asset(asset) if asset.kind() == AssetKind::Image && asset.is_bound() => {
                let package = asset.package().ok_or(DecodeError::Malformed)?;
                let variants = self
                    .assets
                    .get(package)
                    .and_then(|namespace| namespace.get(asset.stem()))
                    .ok_or(DecodeError::Malformed)?;
                let first = variants.first().ok_or(DecodeError::Malformed)?;
                let index = variants
                    .iter()
                    .position(|v| f64::from(v.density) >= density)
                    .unwrap_or(variants.len() - 1);
                let (low_file, low_density, chosen_file) =
                    (first.file.clone(), first.density, variants[index].file.clone());
                let lowest = self.dimensions(&low_file)?;
                let (natural_width, natural_height) = (
                    f64::from(lowest.width) / f64::from(low_density),
                    f64::from(lowest.height) / f64::from(low_density),
                );
                let pixels = self.decoded(&chosen_file)?;
                Ok(Some(ResolvedImage { pixels, natural_width, natural_height }))
            }
            Value::Image(image) => {
                let key = *image.content_key();
                let pixels = if let Some(pixels) = self.pool.get(&key).and_then(Weak::upgrade) {
                    pixels
                } else {
                    self.decodes += 1;
                    let pixels = Pixels::decode_key(image.encoded(), key, &self.memory)?;
                    self.pool.insert(key, Rc::downgrade(&pixels));
                    pixels
                };
                Ok(Some(ResolvedImage {
                    pixels,
                    natural_width: f64::from(image.width()),
                    natural_height: f64::from(image.height()),
                }))
            }
            Value::File(file) => self.decoded(file).map(|pixels| {
                Some(ResolvedImage {
                    natural_width: f64::from(pixels.width),
                    natural_height: f64::from(pixels.height),
                    pixels,
                })
            }),
            Value::Text(url) => {
                let encoded = self.fetches.encoded(url).ok_or(DecodeError::MissingBytes)?;
                let metadata = encoded.metadata;
                let pixels = if let Some(pixels) = self.pool.get(&metadata.key).and_then(Weak::upgrade) {
                    pixels
                } else {
                    self.decodes += 1;
                    let pixels = Pixels::decode_key(&encoded.bytes, metadata.key, &self.memory)?;
                    self.pool.insert(metadata.key, Rc::downgrade(&pixels));
                    pixels
                };
                Ok(Some(ResolvedImage {
                    natural_width: f64::from(metadata.width),
                    natural_height: f64::from(metadata.height),
                    pixels,
                }))
            }
            _ => Err(DecodeError::Malformed),
        }
    }
    /// Called with the actual painted owners after Frame construction.
    /// A history-held FileRef cannot keep its former decoded raster alive.
    pub fn finish_paint(&mut self, painted: &[u64]) {
        let painted: BTreeSet<u64> = painted.iter().copied().collect();
        self.active.retain(|(owner, _), _| painted.contains(owner));
        // A frozen scope can end during frame preparation, outside a source
        // task. Drain only actual retired tickets through the same ledger.
        for id in self.fetches.commit() {
            if self.fetches.cancel(id) {
                self.image_requests.push(Request::HttpCancel { id });
            }
        }
        self.sweep();
    }
    fn sweep(&mut self) {
        // Only actual decoded sources participate; unrelated package assets
        // are never scanned on a frame. A final native owner releases the
        // geometry/source allocation at this same resource sweep.
        let vectors = &mut self.vectors;
        let names = &mut self.active_vector_names_bytes;
        self.active_vectors.retain(|(package, stem)| {
            let keep = if let Some(entry) = vectors.get_mut(package).and_then(|ns| ns.get_mut(stem)) {
                if entry
                    .parsed
                    .as_ref()
                    .is_some_and(|result| result.as_ref().is_ok_and(|doc| Rc::strong_count(doc) > 1))
                {
                    true
                } else {
                    entry.parsed = None;
                    false
                }
            } else {
                false
            };
            if !keep {
                *names -= package.capacity() + stem.capacity();
            }
            keep
        });
        self.files.retain(|_, (file, _)| file.upgrade().is_some());
        self.pool.retain(|_, pixels| pixels.strong_count() != 0);
        let retained: BTreeSet<Digest> = self
            .files
            .values()
            .filter_map(|(_, result)| result.as_ref().ok().map(|metadata| metadata.key))
            .collect();
        self.inspected.retain(|key, _| retained.contains(key));
        self.account_tables();
    }
    fn account_tables(&mut self) {
        use std::mem::size_of;
        let bounds = [Count::Least, Count::Most].map(|count| {
            let asset = self.asset_table_bytes[usize::from(count == Count::Most)];
            let parts = [
                count.map(
                    self.files.len(),
                    size_of::<(usize, usize)>(),
                    size_of::<(WeakFileRef, Result<Metadata, DecodeError>)>(),
                ),
                count.map(self.pool.len(), size_of::<Digest>(), size_of::<Weak<Pixels>>()),
                count.map(self.active.len(), size_of::<(u64, Leaf)>(), size_of::<Rc<Pixels>>()),
                count.map(
                    self.inspected.len(),
                    size_of::<Digest>(),
                    size_of::<Result<Metadata, DecodeError>>(),
                ),
                count.map(self.inputs.len(), size_of::<(u64, Leaf)>(), size_of::<Input>()),
                count.set(self.dirty.len(), size_of::<(u64, Leaf)>()),
                self.input_reads_bytes,
                self.touched.capacity() * size_of::<(u64, Leaf)>(),
                self.fetches.bounds(count),
                self.vector_errors_bytes,
                count.set(self.active_vectors.len(), size_of::<(String, String)>()),
                self.active_vector_names_bytes,
                self.image_requests.capacity() * size_of::<Request>(),
            ];
            if count == Count::Least {
                asset + parts.iter().sum::<usize>()
            } else {
                parts
                    .into_iter()
                    .fold(asset, usize::saturating_add)
                    .saturating_add(self.inputs_upper.min(usize::MAX as u128) as usize)
            }
        });
        match &mut self.tables {
            Some(allocation) => allocation.resize_bounds(bounds[0], bounds[1]),
            None => self.tables = Some(self.memory.own_bounds(bounds[0], bounds[1])),
        }
    }
}

/// A pure reactive input: ordinary property/global resolution in the same
/// VM and graph that drive all other maintenance inputs.
pub(crate) fn input(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef, leaf: Leaf) -> EvalResult<Value> {
    let source = super::props::leaf(cx, g, thing, leaf)?;
    let mut fields = vec![("source".into(), source.clone())];
    if matches!(&source,Value::Asset(asset)if asset.kind()==AssetKind::Image) {
        let density = super::props::global(cx, g, "responsive.density")?;
        if !matches!(density,Value::Number(n) if n.is_finite() && n>0.0) {
            return Err(EvalError::new("R7005", "Image density must be finite and positive."));
        }
        fields.push(("density".into(), density));
    }
    Ok(Value::record(fields.into_iter().collect()))
}
fn source_leaf() -> Leaf {
    crate::leaf!("content.image.source")
}
pub(crate) fn source_leaves() -> [Leaf; 2] {
    [source_leaf(), crate::leaf!("appearance.fill.image.source")]
}
fn key(cx: &Cx<'_>, thing: ThingRef, leaf: Leaf) -> Option<(u64, Leaf)> {
    Some((cx.w.thing(thing)?.mount_seq, leaf))
}

/// Only definitions that can actually assign the image source get an
/// eager input. Unknown spreads are already included by LeafSources.
pub(crate) fn prepare(cx: &mut Cx<'_>, g: &mut G, thing: ThingRef) {
    if cx.w.canvas.is_some() {
        return;
    }
    for leaf in source_leaves() {
        let Some(key) = key(cx, thing, leaf) else { return };
        let assigned =
            cx.w.thing(thing)
                .and_then(|t| cx.w.program.def(t.def))
                .is_some_and(|def| def.leaves.slot(leaf).is_some());
        if !assigned {
            continue;
        }
        if !cx.w.images.inputs.contains_key(&key) {
            let node = cx.derived(g, NodeKind::ImageInput { thing, leaf });
            g.set_eager(node, true);
            let availability = g.cell(Value::None);
            let reads = vec![availability];
            cx.w.images.input_reads_bytes += reads.capacity() * std::mem::size_of::<NodeId>();
            cx.w.images
                .inputs
                .insert(key, Input { thing, node, availability, last: None, held_upper: 0, reads });
        }
        refresh(cx, g, key);
    }
    cx.w.images.account_tables();
}

pub(crate) fn changed(cx: &mut Cx<'_>, thing: ThingRef, leaf: Leaf) {
    if let Some(key) = key(cx, thing, leaf) {
        cx.w.images.dirty.insert(key);
        cx.w.images.account_tables();
    }
}
pub(crate) fn pending(cx: &Cx<'_>) -> bool {
    !cx.w.images.dirty.is_empty()
}
pub(crate) fn maintain(cx: &mut Cx<'_>, g: &mut G) {
    let dirty = std::mem::take(&mut cx.w.images.dirty);
    for key in dirty {
        refresh(cx, g, key);
    }
    cx.w.images.account_tables();
}
fn readouts(
    cx: &mut Cx<'_>,
    g: &mut G,
    thing: ThingRef,
    leaf: Leaf,
    status: &str,
    natural: Value,
    hash: Value,
) {
    let key = key(cx, thing, leaf);
    if let Some(input) = key.and_then(|key| cx.w.images.inputs.get(&key)) {
        let cell = input.availability;
        let value = Value::record(
            [
                ("status".into(), Value::symbol(status)),
                ("natural-size".into(), natural.clone()),
                ("hash".into(), hash),
            ]
            .into_iter()
            .collect(),
        );
        super::transaction::write_kept(cx.w, g, cell, value);
    }
    // Only content.image exposes these schema readouts. Fill uses the real
    // availability facts above, without adding a language readout or counter.
    if leaf != source_leaf() {
        return;
    }
    for (path, value) in
        [("content.image.status", Value::symbol(status)), ("content.image.natural-size", natural)]
    {
        if let Some(cell) = super::props::readout_cell(cx, g, thing, path) {
            super::transaction::write_kept(cx.w, g, cell, value);
            if let Some(key) = key
                && let Some(input) = cx.w.images.inputs.get_mut(&key)
                && !input.reads.contains(&cell)
            {
                let before = input.reads.capacity() * std::mem::size_of::<NodeId>();
                input.reads.push(cell);
                cx.w.images.input_reads_bytes +=
                    input.reads.capacity() * std::mem::size_of::<NodeId>() - before;
            }
        }
    }
}

fn ensure_fetch(cx: &mut Cx<'_>, url: &Rc<str>) -> u64 {
    if let Some(id) = cx.w.images.fetches.find(url) {
        id
    } else {
        let id = cx.w.requests.allocate_id();
        let memory = cx.w.images.memory.clone();
        cx.w.images.fetches.create(id, url.clone(), &memory);
        if let Some(task) = cx.w.task.as_mut() {
            task.effects.push(Effect::Request(Request::ImageFetch { id, url: url.to_string() }));
        }
        id
    }
}
/// Prepare the real ticket before unmount; no property read, namespace or
/// second runtime is needed once its typed source and density are captured.
pub(crate) fn prepare_frozen(cx: &mut Cx<'_>, source: &Value) {
    let Value::Text(url) = source else { return };
    if crate::binding::image_url(url)
        && cx.w.requests.adapter.as_ref().is_none_or(|adapter| adapter.allows_image(url))
        && cx.w.task.is_some()
    {
        ensure_fetch(cx, url);
    }
}
fn refresh(cx: &mut Cx<'_>, g: &mut G, key: (u64, Leaf)) {
    let Some((thing, node)) = cx.w.images.inputs.get(&key).map(|input| (input.thing, input.node)) else {
        return;
    };
    if !cx.w.is_mounted(thing) {
        return;
    }
    let Ok(snapshot) = cx.read(g, node) else {
        readouts(cx, g, thing, key.1, "error", Value::None, Value::None);
        return;
    };
    if cx
        .w
        .images
        .inputs
        .get(&key)
        .and_then(|input| input.last.as_ref())
        .is_some_and(|last| last.same(&snapshot))
    {
        return;
    }
    let Value::Record(fields) = &snapshot else {
        readouts(cx, g, thing, key.1, "error", Value::None, Value::None);
        return;
    };
    let Some(source) = fields.get("source") else {
        readouts(cx, g, thing, key.1, "error", Value::None, Value::None);
        return;
    };
    // Files and URLs have normative density1 (IM2); only package assets
    // read actual environment density in the reactive input above.
    let density = match fields.get("density") {
        Some(Value::Number(n)) => *n,
        None => 1.0,
        _ => {
            readouts(cx, g, thing, key.1, "error", Value::None, Value::None);
            return;
        }
    };
    cx.w.images.touched.push(key);
    let network = if let Value::Text(url) = source {
        if !crate::binding::image_url(url)
            || cx.w.requests.adapter.as_ref().is_some_and(|adapter| !adapter.allows_image(url))
            || cx.w.task.is_none()
        {
            cx.w.images.fetches.stage(key, None);
            Some(fetch::Status::Error)
        } else {
            let id = ensure_fetch(cx, url);
            cx.w.images.fetches.stage(key, Some(id));
            Some(cx.w.images.fetches.status(id))
        }
    } else {
        cx.w.images.fetches.stage(key, None);
        None
    };
    let resolved = if matches!(network, Some(fetch::Status::Loading | fetch::Status::Error)) {
        cx.w.images.active.remove(&key);
        None
    } else {
        Some(cx.w.images.resolve(key.0, key.1, source, density))
    };
    let (status, natural, hash) = match (network, resolved) {
        (Some(fetch::Status::Loading), _) => ("loading", Value::None, Value::None),
        (Some(fetch::Status::Error), _) => ("error", Value::None, Value::None),
        (_, Some(Ok(None))) => ("empty", Value::None, Value::None),
        (_, Some(Ok(Some(image)))) => (
            "ready",
            Value::record(
                [
                    ("width".into(), Value::Number(image.natural_width)),
                    ("height".into(), Value::Number(image.natural_height)),
                ]
                .into_iter()
                .collect(),
            ),
            Value::text(&crate::base::sha256::to_hex(&image.pixels.key)),
        ),
        _ => ("error", Value::None, Value::None),
    };
    let held_upper = snapshot.heap_bytes(&mut crate::base::hash::WordSet::default());
    if let Some(input) = cx.w.images.inputs.get_mut(&key) {
        cx.w.images.inputs_upper = cx.w.images.inputs_upper - input.held_upper as u128 + held_upper as u128;
        input.held_upper = held_upper;
        input.last = Some(snapshot);
    }
    readouts(cx, g, thing, key.1, status, natural, hash);
    cx.w.images.account_tables();
}
/// Removes only this real mounting's input; a rollback revives it through
/// the same prepare path as other reactive inputs.
pub(crate) fn strip(cx: &mut Cx<'_>, g: &mut G, owner: u64) {
    for leaf in source_leaves() {
        let key = (owner, leaf);
        if let Some(input) = cx.w.images.inputs.remove(&key) {
            cx.w.images.inputs_upper -= input.held_upper as u128;
            cx.w.images.input_reads_bytes -= input.reads.capacity() * std::mem::size_of::<NodeId>();
            cx.remove_node(g, input.node);
            g.remove(input.availability);
        }
        cx.w.images.fetches.stage(key, None);
        cx.w.images.dirty.remove(&key);
        cx.w.images.active.remove(&key);
    }
    cx.w.images.account_tables();
}

#[derive(Debug, Default, Clone, Copy)]
pub(crate) struct Checkpoint {
    fetch: fetch::Checkpoint,
    touched: usize,
}
pub(crate) fn checkpoint(cx: &Cx<'_>) -> Checkpoint {
    Checkpoint { fetch: cx.w.images.fetches.checkpoint(), touched: cx.w.images.touched.len() }
}
pub(crate) fn commit(cx: &mut Cx<'_>) {
    let cancel = cx.w.images.fetches.commit();
    cx.w.images.touched.clear();
    if let Some(task) = cx.w.task.as_mut() {
        task.effects.extend(cancel.into_iter().map(|id| Effect::Request(Request::HttpCancel { id })));
    }
    cx.w.images.account_tables();
}
pub(crate) fn rollback(cx: &mut Cx<'_>, checkpoint: Checkpoint) {
    cx.w.images.fetches.rollback(checkpoint.fetch);
    while cx.w.images.touched.len() > checkpoint.touched {
        if let Some(key) = cx.w.images.touched.pop()
            && let Some(input) = cx.w.images.inputs.get_mut(&key)
        {
            cx.w.images.inputs_upper -= input.held_upper as u128;
            input.held_upper = 0;
            input.last = None;
            cx.w.images.dirty.insert(key);
        }
        // The graph has restored source state. Keep the latest readout facts
        // (07 section4.2), and reconcile that source in normal maintenance.
    }
    cx.w.images.account_tables();
}
pub(crate) fn send(cx: &mut Cx<'_>, id: u64) -> bool {
    let sent = cx.w.images.fetches.send(id);
    cx.w.images.account_tables();
    sent
}
pub(crate) fn cancel(cx: &mut Cx<'_>, id: u64) -> bool {
    let sent = cx.w.images.fetches.cancel(id);
    cx.w.images.account_tables();
    sent
}
pub(crate) fn response(cx: &mut Cx<'_>, _g: &mut G, response: &Response) -> bool {
    let memory = cx.w.images.memory.clone();
    let update = cx.w.images.fetches.response(response.request, &response.part, &memory);
    if !update.handled {
        return false;
    }
    if update.limit {
        let origin = update
            .owners
            .first()
            .and_then(|key| cx.w.images.inputs.get(key))
            .and_then(|input| cx.w.thing_origin(input.thing));
        cx.w.report("R7303", "The image response exceeded the response size limit.".to_string(), origin);
    }
    let published = !update.leases.is_empty();
    for lease in update.leases {
        if lease.request == response.request {
            let actual = cx.w.images.snapshot(&lease.source, lease.density);
            *lease.resolved.borrow_mut() = actual;
            lease.revision.set(lease.revision.get().wrapping_add(1));
        }
    }
    if published {
        cx.w.images.image_revision = cx.w.images.image_revision.wrapping_add(1);
    }
    for key in update.owners {
        if let Some(input) = cx.w.images.inputs.get_mut(&key) {
            cx.w.images.inputs_upper -= input.held_upper as u128;
            input.held_upper = 0;
            input.last = None;
            cx.w.images.dirty.insert(key);
        }
    }
    if let Some(id) = update.cancel
        && let Some(task) = cx.w.task.as_mut()
    {
        task.effects.push(Effect::Request(Request::HttpCancel { id }));
    }
    cx.w.images.account_tables();
    true
}
impl Catalog {
    pub(crate) fn read_nodes(&self, owner: u64, leaf: Leaf) -> &[NodeId] {
        self.inputs.get(&(owner, leaf)).map_or(&[], |input| input.reads.as_slice())
    }
    pub(crate) fn owner_reads(&self, owner: u64) -> impl Iterator<Item = NodeId> + '_ {
        source_leaves().into_iter().flat_map(move |leaf| self.read_nodes(owner, leaf).iter().copied())
    }
}

#[cfg(test)]
mod value_tests;

impl Catalog {
    #[cfg(test)]
    pub(in crate::runtime) fn oracle_snapshot<'a>(
        &'a self,
        o: &super::oracle::Observer<'a>,
    ) -> super::oracle::OracleValue {
        use super::oracle::{optional, record, sequence, text, uint};
        let key =
            |&(mount, leaf): &(u64, Leaf)| record([("mount", uint(mount)), ("leaf", text(leaf.path()))]);
        record([
            (
                "inputs",
                sequence(self.inputs.iter().map(|(k, v)| {
                    record([
                        ("key", key(k)),
                        ("thing", o.thing_semantic(v.thing)),
                        ("last", optional(v.last.as_ref(), |v| o.value(v))),
                    ])
                })),
            ),
            ("dirty", sequence(self.dirty.iter().map(key))),
            ("touched", sequence(self.touched.iter().map(key))),
            ("fetches", self.fetches.oracle_snapshot()),
            ("requests", sequence(self.image_requests.iter().map(|r| text(&format!("{r:?}"))))),
        ])
    }
}
