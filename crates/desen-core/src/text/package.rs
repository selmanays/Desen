//! Exact immutable package font families, independent of aliases and mount names.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::base::sha256::{Digest, Sha256};
use crate::diag::Diagnostic;
use crate::syntax::document::Asset;
use crate::syntax::folder::Folder;
use crate::text::{Face, Font};

#[derive(Debug, Clone)]
pub(crate) struct PackageFace {
    pub weight: u16,
    pub italic: bool,
    pub face: Face,
    /// Actual retained parser bytes; one Arc copy per loaded face, not per node.
    pub bytes: Arc<[u8]>,
}

#[derive(Debug, Clone)]
pub(crate) struct PackageFamily {
    pub package: String,
    pub name: String,
    /// Includes canonical face names and their actual bytes. A replacement
    /// source with the same package/version cannot retarget old shaped runs.
    pub digest: Digest,
    pub faces: Vec<PackageFace>,
}

#[derive(Debug, Clone, Default)]
pub(crate) struct PackageFonts {
    families: BTreeMap<(String, String), Arc<PackageFamily>>,
}

fn face_name(variant: &str) -> Option<(u16, bool)> {
    let (weight, italic) = match variant.strip_suffix("-italic") {
        Some(weight) => (weight, true),
        None => (variant, false),
    };
    if weight.is_empty() || weight.starts_with('0') || !weight.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let weight: u16 = weight.parse().ok()?;
    (1..=1000).contains(&weight).then_some((weight, italic))
}

fn invalid(path: &str, code: &'static str, message: impl Into<String>) -> Diagnostic {
    Diagnostic::new(code, message.into()).in_file(path)
}

/// Package policy is stricter than the shared font parser: bundled engine
/// variable faces remain valid while package variable/bitmap/CFF assets do not.
fn parse_face(asset: &Asset, path: &str) -> Result<PackageFace, Box<Diagnostic>> {
    let (weight, italic) =
        asset.variant.as_deref().and_then(face_name).ok_or_else(|| {
            invalid(path, "D6306", "A font face is 1..1000, optionally followed by -italic.")
        })?;
    let bytes = asset
        .data
        .bytes()
        .ok_or_else(|| invalid(path, "D6305", "The package font's actual bytes are unavailable."))?;
    let bytes: Arc<[u8]> = Arc::from(bytes);
    let font = Font::from_shared(Arc::clone(&bytes)).map_err(|error| {
        invalid(
            path,
            "D6305",
            format!("Invalid package font: {error}. Use static .ttf faces with TrueType glyf outlines."),
        )
    })?;
    for tag in font.table_tags() {
        if matches!(&tag.0, b"CFF " | b"CFF2" | b"fvar" | b"gvar" | b"sbix" | b"CBDT") {
            return Err(Box::new(invalid(
                path,
                "D6305",
                "Package fonts require static TrueType glyf outlines; convert this font to static .ttf faces.",
            )));
        }
    }
    if font.has_table(crate::text::Tag(*b"COLR")) && font.table_version(crate::text::Tag(*b"COLR")) != Some(0)
    {
        return Err(Box::new(invalid(
            path,
            "D6305",
            "Only COLR version 0 is permitted; convert this font to static TrueType faces.",
        )));
    }
    let face = Face::new(font, &[]).map_err(|error| {
        invalid(
            path,
            "D6305",
            format!("Invalid package font: {error}. Use static .ttf faces with TrueType glyf outlines."),
        )
    })?;
    Ok(PackageFace { weight, italic, face, bytes })
}

impl PackageFonts {
    /// Call from the owning native folder preparation, shared by actual Load,
    /// checker and embedded source preparation. No filesystem/platform lookup.
    pub(crate) fn from_folder(folder: &Folder) -> Result<Self, Vec<Diagnostic>> {
        let mut out = Self::default();
        let mut errors = Vec::new();
        out.collect(folder, "", &mut errors);
        crate::diag::sort_and_dedup(&mut errors);
        if errors.is_empty() { Ok(out) } else { Err(errors) }
    }

    fn collect(&mut self, folder: &Folder, prefix: &str, errors: &mut Vec<Diagnostic>) {
        let package = crate::compile::package_name(&folder.package).to_string();
        let mut families = BTreeMap::<&str, Vec<&Asset>>::new();
        for asset in &folder.fonts {
            families.entry(&asset.name).or_default().push(asset);
        }
        for (name, assets) in families {
            let folder_path = format!("{prefix}assets/fonts/{name}");
            if !crate::syntax::lexer::is_name(name) {
                errors.push(invalid(&folder_path, "D6306", "Invalid package font family name."));
                continue;
            }
            let mut faces = Vec::new();
            let mut seen = std::collections::BTreeSet::new();
            let before = errors.len();
            for asset in assets {
                let path = format!("{folder_path}/{}.ttf", asset.variant.as_deref().unwrap_or(""));
                match parse_face(asset, &path) {
                    Ok(face) if seen.insert((face.weight, face.italic)) => faces.push(face),
                    Ok(_) => errors.push(invalid(&path, "D6306", "Duplicate font face.")),
                    Err(error) => errors.push(*error),
                }
            }
            if !faces.iter().any(|face| !face.italic) {
                errors.push(invalid(&folder_path, "D6306", "A font family needs at least one upright face."));
            }
            if before != errors.len() {
                continue;
            }
            faces.sort_by_key(|face| (face.weight, face.italic));
            let mut hash = Sha256::new();
            hash.update(b"desen-package-font-family\0");
            for face in &faces {
                hash.update(&face.weight.to_le_bytes());
                hash.update(&[u8::from(face.italic)]);
                hash.update(&(face.bytes.len() as u64).to_le_bytes());
                hash.update(&face.bytes);
            }
            let family = Arc::new(PackageFamily {
                package: package.clone(),
                name: name.to_string(),
                digest: hash.finish(),
                faces,
            });
            let key = (package.clone(), name.to_string());
            match self.families.get(&key) {
                Some(old) if old.digest != family.digest => errors.push(invalid(
                    &folder_path,
                    "D6111",
                    "The same package identity contains different font bytes.",
                )),
                Some(_) => {}
                None => {
                    self.families.insert(key, family);
                }
            }
        }
        for (alias, vendor) in &folder.dependencies {
            self.collect(&vendor.folder, &format!("{prefix}packages/{alias}/"), errors);
        }
        for (pin, vendor) in &folder.embedded {
            self.collect(&vendor.folder, &format!("{prefix}embedded/{pin}/"), errors);
        }
    }

    pub(crate) fn families(&self) -> impl Iterator<Item = &Arc<PackageFamily>> {
        self.families.values()
    }

    pub(crate) fn allocation(&self, memory: &crate::base::memory::Memory) -> crate::base::memory::Allocation {
        use crate::base::bytes::Count;
        let bytes = |count| {
            let mut seen = crate::base::hash::WordSet::default();
            count_catalog(self, count, &mut seen)
        };
        memory.own_bounds(bytes(Count::Least), bytes(Count::Most))
    }
}

pub(crate) fn family_heap_bytes(
    family: &Arc<PackageFamily>,
    count: crate::base::bytes::Count,
    seen: &mut crate::base::hash::WordSet<usize>,
) -> usize {
    use std::mem::size_of;
    let Some(header) = count.shared(
        Arc::as_ptr(family) as usize,
        Arc::strong_count(family),
        2 * size_of::<usize>() + size_of::<PackageFamily>(),
        seen,
    ) else {
        return 0;
    };
    header
        + family.package.capacity()
        + family.name.capacity()
        + family.faces.capacity() * size_of::<PackageFace>()
        + family
            .faces
            .iter()
            .map(|face| {
                face.face.retained_heap_bytes(count, seen)
                    + count
                        .shared(
                            face.bytes.as_ptr() as usize,
                            Arc::strong_count(&face.bytes),
                            crate::base::bytes::text(face.bytes.len()),
                            seen,
                        )
                        .unwrap_or(0)
            })
            .sum::<usize>()
}

fn count_catalog(
    fonts: &PackageFonts,
    count: crate::base::bytes::Count,
    seen: &mut crate::base::hash::WordSet<usize>,
) -> usize {
    use std::mem::size_of;
    count.map(fonts.families.len(), size_of::<(String, String)>(), size_of::<Arc<PackageFamily>>())
        + fonts
            .families
            .iter()
            .map(|((package, name), family)| {
                package.capacity() + name.capacity() + family_heap_bytes(family, count, seen)
            })
            .sum::<usize>()
}
