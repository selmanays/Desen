//! The faces one engine instance shapes with, each under a stable `u32`
//! id: the id a shaped glyph carries into paint, where
//! [`crate::paint::GlyphSource`] turns (face id, glyph id) back into an
//! outline (spec 09 §3.2 items 7–8).
//!
//! Ids follow BUNDLED_FONTS order, then one synthetic oblique (TX3) per
//! upright face whose weight has no italic face, in the same order. They are
//! part of the engine version: the same face has the same id on every
//! platform.

use super::bundled::{BUNDLED_FONTS, BundledComponent, BundledFamily, BundledFonts, Style, choose_face};
use super::face::Face;
use super::font::{FontError, GlyphId};
use super::package::{PackageFamily, PackageFonts};
use crate::base::sha256::Digest;
use crate::paint::{GlyphOutline, GlyphSource};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Immutable package family in one engine registry, never reused by that registry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct PackageFamilyId(pub u32);

#[derive(Debug, Clone)]
struct RegisteredPackageFamily {
    source: Arc<PackageFamily>,
    faces: Vec<(u16, Style, FaceId)>,
}

/// A face's id in a [`FontRegistry`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct FaceId(pub u32);

/// One registered face and what TX2 and TX3 know it by.
#[derive(Debug, Clone)]
pub struct RegisteredFace {
    pub family: BundledFamily,
    pub component: BundledComponent,
    pub weight: u16,
    pub style: Style,
    pub face: Face,
}

#[derive(Debug, Clone)]
struct RegistryData {
    faces: Vec<RegisteredFace>,
    package_families: Vec<RegisteredPackageFamily>,
    package_faces: Vec<Face>,
    package_keys: BTreeMap<(String, String, Digest), PackageFamilyId>,
    current_packages: BTreeMap<(String, String), PackageFamilyId>,
}

/// An immutable registry cut; only source adoption makes a new cut.
/// Public Font/Face/FontRegistry stay Send+Sync: the runtime ledger lives in
/// the separate main-thread FontOwnership context, not in these byte owners.
#[derive(Debug, Clone)]
pub struct FontRegistry {
    data: Arc<RegistryData>,
}

#[derive(Clone)]
pub(crate) struct FaceLease {
    data: Arc<RegistryData>,
    id: FaceId,
}
impl FaceLease {
    pub(crate) fn face(&self) -> &Face {
        let index = self.id.0 as usize;
        if index < self.data.faces.len() {
            &self.data.faces[index].face
        } else {
            &self.data.package_faces[index - self.data.faces.len()]
        }
    }
}
impl std::fmt::Debug for FaceLease {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FaceLease").field("id", &self.id).field("face", self.face()).finish()
    }
}
impl PartialEq for FaceLease {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id && self.face().same_instance(other.face())
    }
}

/// One actual payload allocation context, retained by measurer, reusable
/// cache and frozen paragraphs until the final owner drops. Bounds are not RSS.
pub(crate) struct FontOwnership {
    _registry: FontRegistry,
    memory: crate::base::memory::Memory,
    allocation: crate::base::memory::Allocation,
}
impl std::fmt::Debug for FontOwnership {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("FontOwnership").field("bounds", &self.allocation.bounds()).finish()
    }
}
impl FontOwnership {
    pub(crate) fn new(registry: &FontRegistry, memory: crate::base::memory::Memory) -> std::rc::Rc<Self> {
        let owner_header = 2 * std::mem::size_of::<usize>() + std::mem::size_of::<Self>();
        let bounds = |count| {
            registry.retained_heap_bytes(count, &mut crate::base::hash::WordSet::default()) + owner_header
        };
        let allocation = memory
            .own_bounds(bounds(crate::base::bytes::Count::Least), bounds(crate::base::bytes::Count::Most));
        std::rc::Rc::new(Self { _registry: registry.clone(), memory, allocation })
    }
    pub(crate) fn allocation_memory(&self) -> crate::base::memory::Memory {
        self.memory.clone()
    }
    pub(crate) fn bounds(&self) -> (usize, usize) {
        self.allocation.bounds()
    }
}

// The cache is not a font owner. Keep allocations on the calling native
// thread, matching other immutable program caches and allocation accounting.
thread_local! {
    static BUNDLED: std::cell::RefCell<std::sync::Weak<RegistryData>> =
        const { std::cell::RefCell::new(std::sync::Weak::new()) };
}

impl FontRegistry {
    /// The BUNDLED_FONTS faces and their synthetic obliques.
    pub fn bundled() -> Result<FontRegistry, FontError> {
        BUNDLED.with(|cache| {
            let mut cached = cache
                .try_borrow_mut()
                .map_err(|_| FontError::Malformed("reentrant bundled font registry"))?;
            if let Some(data) = cached.upgrade() {
                return Ok(FontRegistry { data });
            }
            let registry = Self::load_bundled()?;
            *cached = Arc::downgrade(&registry.data);
            Ok(registry)
        })
    }

    fn load_bundled() -> Result<FontRegistry, FontError> {
        let fonts = BundledFonts::load()?;
        let mut faces: Vec<RegisteredFace> = fonts
            .faces()
            .map(|(bundled, face)| RegisteredFace {
                family: bundled.family,
                component: bundled.component,
                weight: bundled.weight,
                style: if bundled.italic { Style::Italic } else { Style::Upright },
                face: face.clone(),
            })
            .collect();
        let obliques: Vec<RegisteredFace> = faces
            .iter()
            .filter(|entry| entry.style == Style::Upright)
            .filter(|entry| {
                !BUNDLED_FONTS.iter().any(|b| {
                    b.family == entry.family
                        && b.component == entry.component
                        && b.weight == entry.weight
                        && b.italic
                })
            })
            .map(|entry| RegisteredFace {
                family: entry.family,
                component: entry.component,
                weight: entry.weight,
                style: Style::SyntheticOblique,
                face: entry.face.clone().with_synthetic_oblique(),
            })
            .collect();
        faces.extend(obliques);
        Ok(FontRegistry {
            data: Arc::new(RegistryData {
                faces,
                package_families: Vec::new(),
                package_faces: Vec::new(),
                package_keys: BTreeMap::new(),
                current_packages: BTreeMap::new(),
            }),
        })
    }

    /// The fixed bundled face metadata in id order; package ids use `face`.
    pub fn faces(&self) -> &[RegisteredFace] {
        &self.data.faces
    }

    pub fn face(&self, id: FaceId) -> Option<&Face> {
        let index = id.0 as usize;
        if index < self.data.faces.len() {
            return self.data.faces.get(index).map(|entry| &entry.face);
        }
        self.data.package_faces.get(index - self.data.faces.len())
    }

    pub(crate) fn face_lease(&self, id: FaceId) -> Option<FaceLease> {
        self.face(id)?;
        Some(FaceLease { data: Arc::clone(&self.data), id })
    }

    pub fn entry(&self, id: FaceId) -> Option<&RegisteredFace> {
        usize::try_from(id.0).ok().and_then(|index| self.data.faces.get(index))
    }

    /// The face TX2 and TX3 select in `family` for a weight and italic flag,
    /// or `None` when the family has no faces.
    pub fn select(&self, family: BundledFamily, weight: f64, italic: bool) -> Option<FaceId> {
        let weights = |style: Style| -> Vec<u16> {
            self.data
                .faces
                .iter()
                .filter(|e| e.family == family && e.style == style)
                .map(|e| e.weight)
                .collect()
        };
        let weight = if weight.is_finite() { weight } else { 400.0 };
        let choice = choose_face(&weights(Style::Upright), &weights(Style::Italic), weight, italic)?;
        let index = self
            .data
            .faces
            .iter()
            .position(|e| e.family == family && e.weight == choice.weight && e.style == choice.style)?;
        u32::try_from(index).ok().map(FaceId)
    }

    /// The global TX2/TX3 primary, then one real TX2/TX3 choice from each
    /// ordered physical source. A coverage-only 400 face remains weight400.
    pub(crate) fn coverage_candidates(
        &self,
        family: BundledFamily,
        weight: f64,
        italic: bool,
    ) -> Vec<FaceId> {
        let mut result: Vec<_> = self.select(family, weight, italic).into_iter().collect();
        let weight = if weight.is_finite() { weight } else { 400.0 };
        let mut components = Vec::new();
        for entry in self.data.faces.iter().filter(|entry| entry.family == family) {
            if !components.contains(&entry.component) {
                components.push(entry.component);
            }
        }
        for component in components {
            let weights = |style| {
                self.data
                    .faces
                    .iter()
                    .filter(|entry| {
                        entry.family == family && entry.component == component && entry.style == style
                    })
                    .map(|entry| entry.weight)
                    .collect::<Vec<_>>()
            };
            let Some(choice) = choose_face(&weights(Style::Upright), &weights(Style::Italic), weight, italic)
            else {
                continue;
            };
            if let Some(index) = self.data.faces.iter().position(|entry| {
                entry.family == family
                    && entry.component == component
                    && entry.weight == choice.weight
                    && entry.style == choice.style
            }) {
                let id = FaceId(index as u32);
                if !result.contains(&id) {
                    result.push(id);
                }
            }
        }
        result
    }

    /// Register immutable content once. Install a new current lookup separately
    /// from retaining old families; replacement cannot retarget a frozen run.
    pub(crate) fn register_package_family(
        &mut self,
        source: Arc<PackageFamily>,
    ) -> Result<PackageFamilyId, FontError> {
        let data = Arc::make_mut(&mut self.data);
        let key = (source.package.clone(), source.name.clone(), source.digest);
        if let Some(id) = data.package_keys.get(&key) {
            return Ok(*id);
        }
        let family = PackageFamilyId(
            u32::try_from(data.package_families.len())
                .map_err(|_| FontError::Malformed("package family id overflow"))?,
        );
        let needed = source.faces.len()
            + source
                .faces
                .iter()
                .filter(|face| {
                    !face.italic
                        && !source.faces.iter().any(|other| other.italic && other.weight == face.weight)
                })
                .count();
        let last = data
            .faces
            .len()
            .checked_add(data.package_faces.len())
            .and_then(|n| n.checked_add(needed))
            .ok_or(FontError::Malformed("package face id overflow"))?;
        u32::try_from(last).map_err(|_| FontError::Malformed("package face id overflow"))?;
        let mut entries = Vec::with_capacity(needed);
        for face in &source.faces {
            let id = FaceId((data.faces.len() + data.package_faces.len()) as u32);
            data.package_faces.push(face.face.clone());
            entries.push((face.weight, if face.italic { Style::Italic } else { Style::Upright }, id));
        }
        for face in &source.faces {
            if !face.italic && !source.faces.iter().any(|other| other.italic && other.weight == face.weight) {
                let id = FaceId((data.faces.len() + data.package_faces.len()) as u32);
                data.package_faces.push(face.face.clone().with_synthetic_oblique());
                entries.push((face.weight, Style::SyntheticOblique, id));
            }
        }
        data.package_families.push(RegisteredPackageFamily { source, faces: entries });
        data.package_keys.insert(key, family);
        Ok(family)
    }

    pub fn select_package(&self, family: PackageFamilyId, weight: f64, italic: bool) -> Option<FaceId> {
        let entry = self.data.package_families.get(family.0 as usize)?;
        let upright: Vec<_> = entry
            .faces
            .iter()
            .filter(|(_, style, _)| *style == Style::Upright)
            .map(|(weight, _, _)| *weight)
            .collect();
        let italic_weights: Vec<_> = entry
            .faces
            .iter()
            .filter(|(_, style, _)| *style == Style::Italic)
            .map(|(weight, _, _)| *weight)
            .collect();
        let weight = if weight.is_finite() { weight } else { 400.0 };
        let choice = choose_face(&upright, &italic_weights, weight, italic)?;
        entry
            .faces
            .iter()
            .find(|(weight, style, _)| *weight == choice.weight && *style == choice.style)
            .map(|(_, _, id)| *id)
    }

    /// Replace only current lookups; old face ids remain valid for frozen glyphs.
    pub(crate) fn install_packages(&mut self, fonts: &PackageFonts) -> Result<(), FontError> {
        let mut current = BTreeMap::new();
        for source in fonts.families() {
            let id = self.register_package_family(source.clone())?;
            current.insert((source.package.clone(), source.name.clone()), id);
        }
        Arc::make_mut(&mut self.data).current_packages = current;
        Ok(())
    }

    pub(crate) fn package_family(&self, asset: &crate::value::AssetRef) -> Option<PackageFamilyId> {
        if asset.kind() != crate::value::AssetKind::Font || !asset.is_bound() {
            return None;
        }
        self.data.current_packages.get(&(asset.package()?.to_string(), asset.stem().to_string())).copied()
    }

    pub(crate) fn retained_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        // A separately constructed context can share this immutable payload.
        // Its lower bound cannot claim the shared allocation as private.
        if count.shared(Arc::as_ptr(&self.data) as usize, Arc::strong_count(&self.data), 0, seen).is_none() {
            return 0;
        }
        self.retained_data_heap_bytes(count, seen)
    }

    fn retained_data_heap_bytes(
        &self,
        count: crate::base::bytes::Count,
        seen: &mut crate::base::hash::WordSet<usize>,
    ) -> usize {
        use std::mem::size_of;
        2 * size_of::<usize>()
            + size_of::<RegistryData>()
            + self.data.faces.capacity() * size_of::<RegisteredFace>()
            + self.data.faces.iter().map(|face| face.face.retained_heap_bytes(count, seen)).sum::<usize>()
            + self.data.package_faces.capacity() * size_of::<Face>()
            + self.data.package_faces.iter().map(|face| face.retained_heap_bytes(count, seen)).sum::<usize>()
            + self.data.package_families.capacity() * size_of::<RegisteredPackageFamily>()
            + self
                .data
                .package_families
                .iter()
                .map(|family| {
                    family.faces.capacity() * size_of::<(u16, Style, FaceId)>()
                        + super::package::family_heap_bytes(&family.source, count, seen)
                })
                .sum::<usize>()
            + count.map(
                self.data.package_keys.len(),
                size_of::<(String, String, Digest)>(),
                size_of::<PackageFamilyId>(),
            )
            + self
                .data
                .package_keys
                .keys()
                .map(|(package, name, _)| package.capacity() + name.capacity())
                .sum::<usize>()
            + count.map(
                self.data.current_packages.len(),
                size_of::<(String, String)>(),
                size_of::<PackageFamilyId>(),
            )
            + self
                .data
                .current_packages
                .keys()
                .map(|(package, name)| package.capacity() + name.capacity())
                .sum::<usize>()
    }

    /// The outline of a glyph in em units, y down, the synthetic oblique
    /// applied; empty for an unknown face or glyph.
    pub fn outline(&self, face: u32, glyph: u32) -> GlyphOutline {
        let (Some(face), Ok(glyph)) = (self.face(FaceId(face)), u16::try_from(glyph)) else {
            return GlyphOutline::default();
        };
        // Native text validates the complete actually drawn paragraph with
        // these same immutable face leases before any glyph resource emits.
        // This raw infallible source keeps its unknown-id compatibility.
        face.glyph_outline(GlyphId(glyph)).unwrap_or_default()
    }
}

impl GlyphSource for &FontRegistry {
    fn outline(&mut self, face: u32, glyph: u32) -> GlyphOutline {
        FontRegistry::outline(self, face, glyph)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_registries_reuse_live_tables_and_release_the_last_real_font_owner() {
        let first = FontRegistry::bundled().unwrap();
        let second = FontRegistry::bundled().unwrap();
        assert!(
            Arc::ptr_eq(&first.data, &second.data),
            "live immutable engine fonts must not be parsed and allocated again"
        );
        let weak = Arc::downgrade(&first.data);
        let lease = first.face_lease(FaceId(0)).unwrap();
        drop(first);
        drop(second);
        assert!(weak.upgrade().is_some(), "a real paragraph lease keeps its font source alive");
        assert!(lease.face().glyph_index('M').is_some());
        drop(lease);
        assert!(weak.upgrade().is_none(), "the parsed-font cache cannot become a strong owner");
    }

    #[test]
    fn ids_follow_bundled_fonts_then_the_synthetic_obliques() {
        let fonts = FontRegistry::bundled().unwrap();
        let described: Vec<(BundledFamily, u16, Style)> =
            fonts.faces().iter().map(|e| (e.family, e.weight, e.style)).collect();
        let mut expected: Vec<(BundledFamily, u16, Style)> = BUNDLED_FONTS
            .iter()
            .map(|b| (b.family, b.weight, if b.italic { Style::Italic } else { Style::Upright }))
            .collect();
        expected.push((BundledFamily::Mono, 400, Style::SyntheticOblique));
        expected.push((BundledFamily::Emoji, 400, Style::SyntheticOblique));
        expected.push((BundledFamily::Mono, 400, Style::SyntheticOblique));
        expected.push((BundledFamily::Mono, 700, Style::SyntheticOblique));
        expected.push((BundledFamily::Sans, 400, Style::SyntheticOblique));
        expected.push((BundledFamily::Sans, 500, Style::SyntheticOblique));
        expected.push((BundledFamily::Sans, 600, Style::SyntheticOblique));
        expected.push((BundledFamily::Sans, 700, Style::SyntheticOblique));
        expected.push((BundledFamily::Sans, 400, Style::SyntheticOblique));
        expected.push((BundledFamily::Sans, 400, Style::SyntheticOblique));
        expected.push((BundledFamily::Sans, 400, Style::SyntheticOblique));
        expected.push((BundledFamily::Sans, 400, Style::SyntheticOblique));
        expected.push((BundledFamily::Sans, 500, Style::SyntheticOblique));
        expected.push((BundledFamily::Sans, 600, Style::SyntheticOblique));
        expected.push((BundledFamily::Sans, 700, Style::SyntheticOblique));
        expected.push((BundledFamily::Mono, 400, Style::SyntheticOblique));
        expected.push((BundledFamily::Mono, 700, Style::SyntheticOblique));
        expected.push((BundledFamily::Mono, 400, Style::SyntheticOblique));
        expected.push((BundledFamily::Mono, 400, Style::SyntheticOblique));
        expected.push((BundledFamily::Mono, 400, Style::SyntheticOblique));
        assert_eq!(described, expected);
        assert_eq!(fonts.select(BundledFamily::Sans, 400.0, false), Some(FaceId(0)));
        assert_eq!(fonts.select(BundledFamily::Sans, 600.0, true), Some(FaceId(6)));
        assert_eq!(
            fonts.select(BundledFamily::Mono, 700.0, false),
            Some(FaceId(19)),
            "TX2: the required real Mono700 source"
        );
        assert_eq!(
            fonts.select(BundledFamily::Mono, 400.0, true),
            Some(FaceId(36)),
            "TX3: synthetic oblique"
        );
        assert_eq!(fonts.select(BundledFamily::Sans, f64::NAN, false), Some(FaceId(0)));
        assert!(!fonts.face(FaceId(9)).unwrap().is_synthetic_oblique());
        assert!(fonts.face(FaceId(36)).unwrap().is_synthetic_oblique());
        assert!(fonts.face(FaceId(37)).unwrap().is_synthetic_oblique());
        assert!(fonts.face(FaceId(56)).is_none());
    }

    #[test]
    fn outlines_come_from_the_face_and_are_empty_when_unknown() {
        let fonts = FontRegistry::bundled().unwrap();
        let face = fonts.face(FaceId(0)).unwrap();
        let a = face.glyph_index('a').unwrap();
        let mut source: &FontRegistry = &fonts;
        let outline = GlyphSource::outline(&mut source, 0, u32::from(a.0));
        assert_eq!(outline.commands, face.outline(a).unwrap());
        assert!(!outline.commands.is_empty() && outline.color_layers.is_none());
        // The oblique shears the upright outline.
        let oblique =
            fonts.outline(36, u32::from(fonts.face(FaceId(8)).unwrap().glyph_index('l').unwrap().0));
        let upright = fonts.outline(8, u32::from(fonts.face(FaceId(8)).unwrap().glyph_index('l').unwrap().0));
        assert_eq!(oblique.commands.len(), upright.commands.len());
        assert_ne!(oblique.commands, upright.commands);
        assert_eq!(fonts.outline(99, 1), GlyphOutline::default());
        assert_eq!(fonts.outline(0, 70_000), GlyphOutline::default());
        assert_eq!(fonts.outline(0, 60_000), GlyphOutline::default());
    }
}
