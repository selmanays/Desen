//! Authored assets share the package command transaction, not the syntax AST.
//! Byte ownership stays in the supplied FileRef. Paths and checker names are
//! derived by the existing package writer and folder reader.

use std::rc::Rc;

use super::{Editor, Rejection};
use crate::eval::package_map::{asset_path, assets_value};
use crate::syntax::document::{Asset, AssetFormat, Content, Package};
use crate::syntax::folder::Folder;
use crate::value::{FileRef, Value};

#[derive(Clone, Debug)]
pub(super) struct Assets {
    files: Vec<(String, Content)>,
    groups: [Vec<Asset>; 3],
    names: Rc<crate::runtime::library_assets::AssetNames>,
}

pub(super) fn same(left: &Option<Rc<Assets>>, right: &Option<Rc<Assets>>) -> bool {
    match (left, right) {
        (Some(left), Some(right)) => Rc::ptr_eq(left, right),
        (None, None) => true,
        _ => false,
    }
}

impl Assets {
    fn of(files: &[(String, Content)]) -> Self {
        // The syntax Package holds .dsn nodes only. These are its actual
        // companion files, including immutable vendor bytes.
        let files = files.to_vec();
        let folder = crate::syntax::read_folder(files.clone(), &[]);
        let names = Rc::new(crate::runtime::library_assets::AssetNames::of(&folder));
        Self { files, groups: [folder.images, folder.vectors, folder.fonts], names }
    }

    pub(super) fn values(&self) -> [Value; 3] {
        self.groups.each_ref().map(|assets| assets_value(assets))
    }

    pub(super) fn validated_bytes(&self) -> u64 {
        self.files.iter().map(|(_, file)| file.bytes().map_or(0, |bytes| bytes.len() as u64)).sum()
    }

    pub(super) fn add(
        &self,
        package: &Package,
        folder: &str,
        name: &str,
        variant: Option<&str>,
        file: &FileRef,
    ) -> Result<(Self, String), Rejection> {
        let bytes =
            file.bytes().ok_or_else(|| Rejection::new("The supplied file has no available bytes."))?;
        if bytes.len() > crate::syntax::folder::MAX_ASSET_BYTES {
            return Err(Rejection::new("An asset file is at most 16 MiB."));
        }
        let format = match folder {
            "images" if bytes.starts_with(b"\x89PNG\r\n\x1a\n") => AssetFormat::Png,
            "images" if bytes.starts_with(b"\xff\xd8") => AssetFormat::Jpeg,
            "images" => return Err(Rejection::new("The file is not a PNG or JPEG image.")),
            "vectors" if file.name().ends_with(".svg") => AssetFormat::Svg,
            "fonts" if file.name().ends_with(".ttf") => AssetFormat::Ttf,
            "vectors" | "fonts" => {
                return Err(Rejection::new("The file format does not match the asset folder."));
            }
            _ => return Err(Rejection::new("An asset folder is images, vectors or fonts.")),
        };
        let asset =
            Asset { name: name.into(), variant: variant.map(str::to_owned), format, data: file.clone() };
        let path = asset_path(&asset)
            .ok_or_else(|| Rejection::new("The asset name or variant has no source path."))?;
        if self.files.iter().any(|(existing, _)| existing == &path) {
            return Err(Rejection::new(format!("The asset `{path}` already exists.")));
        }
        let printed = crate::syntax::lines::print_package(package)
            .ok_or_else(|| Rejection::new("The package has no canonical source."))?;
        let source: Vec<_> =
            printed.files.into_iter().map(|(path, text)| (path, Content::Text(text.into()))).collect();
        let mut before = self.files.clone();
        before.extend(source.clone());
        let baseline = crate::syntax::read_folder(before, &[]);
        let mut images = crate::runtime::images::Catalog::default();
        let mut previous = baseline.diagnostics.clone();
        previous.extend(images.validate(&baseline));
        let mut files = self.files.clone();
        files.push((path.clone(), Content::File(file.clone())));
        files.sort_by(|left, right| left.0.cmp(&right.0));
        let mut all = files.clone();
        all.extend(source);
        let total: u64 = all.iter().map(|(_, file)| file.bytes().map_or(0, |bytes| bytes.len() as u64)).sum();
        let own: u64 = all
            .iter()
            .filter(|(path, _)| !path.starts_with("packages/") && !path.starts_with("embedded/"))
            .map(|(_, file)| file.bytes().map_or(0, |bytes| bytes.len() as u64))
            .sum();
        if own > 64 << 20 || total > 256 << 20 {
            return Err(Rejection {
                message: "The asset would exceed the package source size limit.".into(),
                diagnostics: vec![
                    crate::diag::Diagnostic::new(
                        "D6008",
                        "Own package files are at most 64 MiB; the complete folder is at most 256 MiB.",
                    )
                    .in_file(&path),
                ],
            });
        }
        let loaded = crate::syntax::read_folder(all, &[]);
        let mut diagnostics = loaded.diagnostics.clone();
        // The same complete PNG/JPEG reader owns LOAD and import rules.
        // Its metadata cache sees the actual same FileRefs in both candidates.
        diagnostics.extend(images.validate(&loaded));
        diagnostics.retain(|diagnostic| !previous.contains(diagnostic));
        crate::diag::sort_and_dedup(&mut diagnostics);
        if !diagnostics.is_empty() {
            return Err(Rejection {
                message: "The asset would add package source errors.".into(),
                diagnostics,
            });
        }
        let names = Rc::new(crate::runtime::library_assets::AssetNames::of(&loaded));
        Ok((Self { files, groups: [loaded.images, loaded.vectors, loaded.fonts], names }, path))
    }
}

impl Editor {
    /// A native editor with its actual source assets and immutable vendors.
    pub fn from_folder(folder: &Folder) -> Result<Self, Rejection> {
        let document = crate::eval::package_map::package_value(folder);
        // The native folder's assets are already representable by the package
        // writer. An unreadable host file is not silently turned into bytes.
        let files = crate::eval::package_map::written_value(&document)
            .map_err(|_| Rejection::new("The folder has no writable package asset source."))?
            .files;
        let editor = Self::with_context(&folder.package, crate::check::Context::from_folder(folder));
        Ok(editor.with_asset_files(&files))
    }

    pub(crate) fn with_asset_files(mut self, files: &[(String, Content)]) -> Self {
        let assets = Rc::new(Assets::of(files));
        self.context = self.context.with_asset_names(assets.names.clone());
        self.assets = Some(assets);
        self
    }

    pub(super) fn asset_context(&self, assets: &Option<Rc<Assets>>) -> crate::check::Context {
        if same(&self.assets, assets) {
            self.context.clone()
        } else {
            assets.as_ref().map_or_else(
                || self.context.clone(),
                |assets| self.context.with_asset_names(assets.names.clone()),
            )
        }
    }

    /// The actual companion asset files; None means the host supplied only
    /// a syntax Package, so this editor cannot import into an unknown set.
    pub fn asset_files(&self) -> Option<Vec<(String, Content)>> {
        self.assets.as_ref().map(|assets| {
            assets.files.iter().filter(|(path, _)| path.starts_with("assets/")).cloned().collect()
        })
    }
}
