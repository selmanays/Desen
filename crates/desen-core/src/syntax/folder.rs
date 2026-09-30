//! Reading a package folder (spec 02 §1–§2, 05 §15.9, 10 §4 item 2): the
//! `.dsn` files into the document, the assets by their paths, and each
//! vendored folder with its exact files and its own document. The loader,
//! `desen check` and `parse-package` all read a package through
//! [`read_folder`], so they report the same parse diagnostics.
//!
//! Every parse diagnostic is fatal for its file (10 §4 item 2): a file that
//! has one adds nothing to the document and is listed in
//! [`Folder::unparsed`]. This build reads assets by their paths: it neither
//! decodes nor checks their contents, and it applies to font families and
//! faces only the limits every file name has (D6003 and D6301–D6306 are not
//! in this build, docs/mvp-subset.md).

use std::collections::{BTreeMap, BTreeSet};

use super::document::{
    Asset, AssetFormat, Content, DesignPage, File, FileKind, Manifest, Member, Package, ThingTree,
};
use super::{lexer, not_regular_entry, parse_file};
use crate::base::archive::is_valid_path;
use crate::diag::{Diagnostic, Edit, EditOp, Fix, sort_and_dedup};
use crate::value::{FileRef, Value};

/// The largest asset file (02 §2.6).
const MAX_ASSET_BYTES: usize = 16 << 20;

/// A package folder as read (05 §15.9).
#[derive(Debug, Clone, PartialEq)]
pub struct Folder {
    /// The document of the `.dsn` files. When `package.dsn` is missing or
    /// does not parse, `language` and `manifest` hold their zero values
    /// (05 §2.3) and `has_manifest` is false; the other files still add
    /// their declarations.
    pub package: Package,
    pub has_manifest: bool,
    /// Images, vectors and font faces in canonical order (08 §3.3): by
    /// name, then variant, the one without a variant first.
    pub images: Vec<Asset>,
    pub vectors: Vec<Asset>,
    pub fonts: Vec<Asset>,
    /// `packages/<alias>/`, by alias.
    pub dependencies: BTreeMap<String, Vendored>,
    /// `embedded/<owner>/<name>@<x.y.z>/`, by `owner/name@x.y.z`.
    pub embedded: BTreeMap<String, Vendored>,
    /// The given files that a parse diagnostic keeps out of the document,
    /// in path order.
    pub unparsed: Vec<String>,
    /// Sorted (10 §2.5); those of a vendored folder name their files by
    /// their full paths.
    pub diagnostics: Vec<Diagnostic>,
}

/// The package contents outside its editable `.dsn` document. Editors keep
/// this snapshot with their source so options and draft baselines see the
/// same assets and vendored files as the loaded package.
#[derive(Debug, Clone, Default)]
pub struct Resources {
    pub images: Vec<Asset>,
    pub vectors: Vec<Asset>,
    pub fonts: Vec<Asset>,
    pub dependencies: BTreeMap<String, Vendored>,
    pub embedded: BTreeMap<String, Vendored>,
}

impl PartialEq for Resources {
    fn eq(&self, other: &Self) -> bool {
        self.images == other.images
            && self.vectors == other.vectors
            && self.fonts == other.fonts
            // Vendored files are authoritative. Reparsing text assets may
            // produce new FileRefs without changing the original files.
            && self.dependencies.iter().map(|(k, v)| (k, &v.files))
                .eq(other.dependencies.iter().map(|(k, v)| (k, &v.files)))
            && self.embedded.iter().map(|(k, v)| (k, &v.files))
                .eq(other.embedded.iter().map(|(k, v)| (k, &v.files)))
    }
}

impl Folder {
    pub fn resources(&self) -> Resources {
        Resources {
            images: self.images.clone(),
            vectors: self.vectors.clone(),
            fonts: self.fonts.clone(),
            dependencies: self.dependencies.clone(),
            embedded: self.embedded.clone(),
        }
    }
}

/// A vendored folder (08 §1.2 `Vendored`, 02 §6.2).
#[derive(Debug, Clone, PartialEq)]
pub struct Vendored {
    /// The folder read as a package of its own; its paths are inside the
    /// folder.
    pub folder: Folder,
    /// Every file of the folder exactly as given, by path inside the folder.
    pub files: Vec<(String, Content)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Vendoring {
    Dependency,
    Embedded,
}

/// The groups whose names are file or folder names (02 §2.5, §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Group {
    /// Pages and imported legacy screens share the page file namespace.
    Page,
    Template,
    Collection,
    Sample,
    Image,
    Vector,
    FontFamily,
    Alias,
}

/// The names taken so far in each group, folded to lowercase.
#[derive(Default)]
struct Names {
    seen: BTreeMap<(Group, String), String>,
}

impl Names {
    /// D6005 when `name` differs from a name of its group only in letter
    /// case. The same name again is allowed where one name has several
    /// files (an image's density variants, a font family's faces).
    fn claim(&mut self, group: Group, name: &str, path: &str, repeats: bool) -> Option<Diagnostic> {
        let folded = name.to_ascii_lowercase();
        match self.seen.get(&(group, folded.clone())) {
            Some(first) if repeats && first == name => None,
            Some(first) => Some(
                Diagnostic::new("D6005", format!("`{name}` differs from `{first}` only in letter case."))
                    .in_file(path),
            ),
            None => {
                self.seen.insert((group, folded), name.to_string());
                None
            }
        }
    }
}

pub(crate) fn is_hidden(path: &str) -> bool {
    path.split('/').any(|part| part.starts_with('.'))
}

const WINDOWS_DEVICES: [&str; 22] = [
    "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9",
    "lpt1", "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
];

/// D6005 for a name no file system can hold: longer than 64 characters or
/// a Windows device name (02 §2.5).
fn name_limits(path: &str, name: &str) -> Option<Diagnostic> {
    let folded = name.to_ascii_lowercase();
    if name.len() > 64 || WINDOWS_DEVICES.contains(&folded.as_str()) {
        return Some(Diagnostic::new("D6005", format!("`{name}` cannot be a file name.")).in_file(path));
    }
    None
}

/// What is wrong with `stem` as the name of a declaration file at `path`,
/// apart from a letter-case clash with another file (02 §2): D6001 for a
/// stem that is not a NAME, D6005 for one no file system can hold.
pub(crate) fn stem_error(path: &str, stem: &str) -> Option<Diagnostic> {
    if !lexer::is_name(stem) {
        return Some(Diagnostic::new("D6001", format!("`{stem}` is not a name.")).in_file(path));
    }
    name_limits(path, stem)
}

fn unknown(path: &str) -> Diagnostic {
    Diagnostic::new("D6001", format!("`{path}` is not a file of a package.")).in_file(path)
}

fn manifest_zero() -> Manifest {
    Manifest {
        owner: String::new(),
        name: String::new(),
        options: Vec::new(),
        uses: None,
        renames: None,
        note: None,
        file: None,
    }
}

/// Reads the files of one package folder, by path relative to the folder.
/// `not_regular` are entries that are not regular files (symbolic links,
/// devices), which no reader follows or reads: each is D6001 wherever it is
/// (02 §2.2); a non-regular `package.dsn` is not also reported missing
/// (10 §2.5 item 4). Hidden entries are ignored (02 §2.1).
pub fn read_folder(files: Vec<(String, Content)>, not_regular: &[String]) -> Folder {
    let mut diagnostics: Vec<Diagnostic> =
        not_regular.iter().filter(|path| !is_hidden(path)).map(|path| not_regular_entry(path)).collect();
    let mut files: Vec<(String, Content)> = files.into_iter().filter(|(path, _)| !is_hidden(path)).collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let given: Vec<String> = files.iter().map(|(path, _)| path.clone()).collect();
    let mut names = Names::default();
    let mut parsed: BTreeMap<String, File> = BTreeMap::new();
    let (mut images, mut vectors, mut fonts) = (Vec::new(), Vec::new(), Vec::new());
    let mut folders: BTreeMap<(Vendoring, String), Vec<(String, Content)>> = BTreeMap::new();
    for (path, content) in files {
        if !is_valid_path(&path) {
            diagnostics.push(unknown(&path));
        } else if let Some(rest) = path.strip_prefix("assets/") {
            match read_asset(&path, rest, content, &mut names) {
                Ok((AssetFormat::Png | AssetFormat::Jpeg, asset)) => images.push(asset),
                Ok((AssetFormat::Svg, asset)) => vectors.push(asset),
                Ok((AssetFormat::Ttf, asset)) => fonts.push(asset),
                Err(d) => diagnostics.push(*d),
            }
        } else if let Some(rest) = path.strip_prefix("packages/") {
            match rest.split_once('/') {
                Some((alias, inner)) => folders
                    .entry((Vendoring::Dependency, alias.to_string()))
                    .or_default()
                    .push((inner.to_string(), content)),
                None => diagnostics.push(unknown(&path)),
            }
        } else if let Some(rest) = path.strip_prefix("embedded/") {
            let mut parts = rest.splitn(3, '/');
            match (parts.next(), parts.next(), parts.next()) {
                (Some(owner), Some(release), Some(inner)) => folders
                    .entry((Vendoring::Embedded, format!("{owner}/{release}")))
                    .or_default()
                    .push((inner.to_string(), content)),
                _ => diagnostics.push(unknown(&path)),
            }
        } else {
            read_dsn(&path, content.bytes(), &mut names, &mut parsed, &mut diagnostics);
        }
    }
    let (mut dependencies, mut embedded) = (BTreeMap::new(), BTreeMap::new());
    for ((kind, key), inner) in folders {
        let (folder, problem) = match kind {
            Vendoring::Dependency => {
                let folder = format!("packages/{key}");
                let problem =
                    stem_error(&folder, &key).or_else(|| names.claim(Group::Alias, &key, &folder, false));
                (folder, problem)
            }
            Vendoring::Embedded => {
                let folder = format!("embedded/{key}");
                let problem = (!lexer::is_pin(&key)).then(|| unknown(&folder));
                (folder, problem)
            }
        };
        if let Some(d) = problem {
            diagnostics.push(d);
            continue;
        }
        let read = read_folder(inner.clone(), &[]);
        diagnostics.extend(read.diagnostics.iter().map(|d| within(d, &folder)));
        let vendored = Vendored { folder: read, files: inner };
        match kind {
            Vendoring::Dependency => dependencies.insert(key, vendored),
            Vendoring::Embedded => embedded.insert(key, vendored),
        };
    }
    if !given.iter().any(|path| path == "package.dsn") && !not_regular.iter().any(|p| p == "package.dsn") {
        diagnostics
            .push(Diagnostic::new("D6007", "The package has no `package.dsn`.").in_file("package.dsn"));
    }
    sort_and_dedup(&mut diagnostics);
    let (package, has_manifest) = package_of(parsed);
    for assets in [&mut images, &mut vectors, &mut fonts] {
        assets.sort_by(|a, b| {
            (&a.name, &a.variant, a.format.extension()).cmp(&(&b.name, &b.variant, b.format.extension()))
        });
    }
    let unparsed = unparsed(given, &diagnostics);
    Folder { package, has_manifest, images, vectors, fonts, dependencies, embedded, unparsed, diagnostics }
}

/// Parses one file outside `assets/`, `packages/` and `embedded/`.
fn read_dsn(
    path: &str,
    bytes: &[u8],
    names: &mut Names,
    parsed: &mut BTreeMap<String, File>,
    diagnostics: &mut Vec<Diagnostic>,
) {
    if let Some((kind, stem)) = FileKind::of_path(path)
        && !matches!(kind, FileKind::Package | FileKind::Contract | FileKind::Types)
    {
        let group = match kind {
            FileKind::Page | FileKind::Screen => Group::Page,
            FileKind::Template => Group::Template,
            FileKind::Variables => Group::Collection,
            _ => Group::Sample,
        };
        if let Some(d) = stem_error(path, stem).or_else(|| names.claim(group, stem, path, false)) {
            diagnostics.push(d);
            return;
        }
    }
    let (file, found) = parse_file(path, bytes);
    diagnostics.extend(found);
    if let Some(file) = file {
        parsed.insert(path.to_string(), file);
    }
}

/// An asset from its path (02 §1, 08 §1.2 item 3): `images/<name>.png`,
/// `images/<name>@2x.jpg`, `vectors/<name>.svg` or
/// `fonts/<family>/<face>.ttf` after `assets/`. The format is the one
/// the folder and extension name.
fn read_asset(
    path: &str,
    rest: &str,
    content: Content,
    names: &mut Names,
) -> Result<(AssetFormat, Asset), Box<Diagnostic>> {
    let Some((folder, file)) = rest.split_once('/') else {
        return Err(Box::new(unknown(path)));
    };
    let (name, variant, format, group) = match folder {
        "images" | "vectors" => {
            let Some((stem, extension)) = file.rsplit_once('.').filter(|_| !file.contains('/')) else {
                return Err(Box::new(unknown(path)));
            };
            let format = match (folder, extension) {
                ("images", "png") => AssetFormat::Png,
                ("images", "jpg") => AssetFormat::Jpeg,
                ("images", "jpeg") => return Err(Box::new(jpeg_extension(path, stem))),
                ("images", _) => {
                    return Err(Box::new(other_format(path, "a PNG or JPEG image", "`.png` or `.jpg`")));
                }
                (_, "svg") => AssetFormat::Svg,
                _ => return Err(Box::new(other_format(path, "an SVG vector", "`.svg`"))),
            };
            let (name, variant) = match stem.rsplit_once('@') {
                Some((name, density @ ("2x" | "3x"))) if format != AssetFormat::Svg => {
                    (name, Some(density.to_string()))
                }
                _ => (stem, None),
            };
            let group = if format == AssetFormat::Svg { Group::Vector } else { Group::Image };
            if let Some(d) = stem_error(path, name) {
                return Err(Box::new(d));
            }
            (name, variant, format, group)
        }
        "fonts" => {
            let Some((family, face_file)) = file.split_once('/').filter(|(_, f)| !f.contains('/')) else {
                return Err(Box::new(unknown(path)));
            };
            let Some((face, "ttf")) = face_file.rsplit_once('.') else {
                return Err(Box::new(other_format(path, "a TrueType font", "`.ttf`")));
            };
            if let Some(d) = name_limits(path, family) {
                return Err(Box::new(d));
            }
            (family, Some(face.to_string()), AssetFormat::Ttf, Group::FontFamily)
        }
        _ => return Err(Box::new(unknown(path))),
    };
    if let Some(d) = names.claim(group, name, path, true) {
        return Err(Box::new(d));
    }
    if content.bytes().len() > MAX_ASSET_BYTES {
        return Err(Box::new(Diagnostic::new("D6008", "An asset file is at most 16 MiB.").in_file(path)));
    }
    let data = match content {
        Content::File(file) => file.into_file(),
        // Text given for an asset is the file of its UTF-8 bytes.
        Content::Text(text) => {
            let file_name = path.rsplit('/').next().unwrap_or(path);
            FileRef::new(file_name, format.mime_type(), text.as_bytes().to_vec())
        }
    };
    Ok((format, Asset { name: name.to_string(), variant, format, data }))
}

fn jpeg_extension(path: &str, stem: &str) -> Diagnostic {
    let renamed = format!("assets/images/{stem}.jpg");
    Diagnostic::new("D6001", "A JPEG image is named with `.jpg`, not `.jpeg`.").in_file(path).with_fix(Fix {
        label: format!("Rename the file to `{stem}.jpg`"),
        edits: vec![Edit {
            op: EditOp::RenameFile,
            target: path.to_string(),
            value: None,
            field: None,
            index: None,
            name: Some(renamed),
            location: None,
        }],
    })
}

fn other_format(path: &str, what: &str, extension: &str) -> Diagnostic {
    let file = path.rsplit('/').next().unwrap_or(path);
    Diagnostic::new("D6001", format!("`{file}` is not {what}; convert it to {extension}.")).in_file(path)
}

/// A vendored folder's diagnostic with its paths inside the package:
/// `folder` is prefixed to its file, its related files, its identity and
/// the targets of its edits (10 §2.2, §3.2).
fn within(d: &Diagnostic, folder: &str) -> Diagnostic {
    let prefix = |path: &str| if path.is_empty() { String::new() } else { format!("{folder}/{path}") };
    let mut out = d.clone();
    out.file = prefix(&d.file);
    out.identity = d.identity.as_deref().map(prefix);
    for related in &mut out.related {
        related.file = prefix(&related.file);
        related.identity = related.identity.as_deref().map(prefix);
    }
    for edit in out.fixes.iter_mut().flat_map(|fix| fix.edits.iter_mut()) {
        edit.target = prefix(&edit.target);
        if edit.op == EditOp::RenameFile {
            edit.name = edit.name.as_deref().map(prefix);
        }
    }
    out
}

/// The given files that a diagnostic names, itself or through a folder
/// that holds it.
fn unparsed(given: Vec<String>, diagnostics: &[Diagnostic]) -> Vec<String> {
    let named: BTreeSet<&str> =
        diagnostics.iter().map(|d| d.file.as_str()).filter(|f| !f.is_empty()).collect();
    given
        .into_iter()
        .filter(|path| {
            named.contains(path.as_str())
                || path.match_indices('/').any(|(i, _)| path.get(..i).is_some_and(|f| named.contains(f)))
        })
        .collect()
}

/// The document of the parsed `.dsn` files.
fn package_of(mut parsed: BTreeMap<String, File>) -> (Package, bool) {
    let (language, manifest, has_manifest) = match parsed.remove("package.dsn") {
        Some(File::Package { language, manifest }) => (language, manifest, true),
        _ => (0, manifest_zero(), false),
    };
    let mut package = Package {
        language,
        manifest,
        contract: None,
        types: None,
        variables: BTreeMap::new(),
        pages: BTreeMap::new(),
        templates: BTreeMap::new(),
        samples: BTreeMap::new(),
    };
    for (path, file) in parsed {
        let kind = FileKind::of_path(&path).map(|(kind, _)| kind);
        match (kind, file) {
            (_, File::Contract(contract)) => package.contract = Some(contract),
            (_, File::Types(types)) => package.types = Some(types),
            (_, File::Variables(collection)) => {
                package.variables.insert(collection.name.clone(), collection);
            }
            (_, File::Sample(sample)) => {
                package.samples.insert(sample.name.clone(), sample);
            }
            (_, File::Page(page)) => {
                package.pages.insert(page.name.clone(), page);
            }
            (Some(FileKind::Template), File::Thing(tree)) => {
                if let Some(root) = tree.root() {
                    package.templates.insert(root.name.clone(), tree);
                }
            }
            (_, File::Thing(tree)) => import_screen(&mut package.pages, tree),
            (_, File::Package { .. }) => {}
        }
    }
    (package, has_manifest)
}

/// One-way import of the former screen source files.
fn import_screen(pages: &mut BTreeMap<String, DesignPage>, mut tree: ThingTree) {
    let Some(root) = tree.things.get_mut(tree.root.0 as usize) else { return };
    let mut page = DesignPage::new(&root.name);
    page.file = root.file.take();
    if root.property("structure.screen").is_none() {
        root.properties.push(("structure.screen".to_string(), Member::new(Value::Boolean(true))));
        super::order::sort_properties(&mut root.properties);
    }
    page.trees.push(tree);
    pages.insert(page.name.clone(), page);
}

/// `parse_package` for a package folder that also holds `not_regular`
/// entries (`read_folder`). The document is `None` when `package.dsn` is
/// missing or does not parse; a file that fails to parse is left out of it.
pub fn parse_folder(
    files: &[(String, Vec<u8>)],
    not_regular: &[String],
) -> (Option<Package>, Vec<Diagnostic>) {
    let contents =
        files.iter().map(|(path, bytes)| (path.clone(), Content::from_bytes(path, bytes.clone()))).collect();
    let folder = read_folder(contents, not_regular);
    (folder.has_manifest.then_some(folder.package), folder.diagnostics)
}

/// Parses a package's files into its `.dsn` document (08 §1.1); see
/// `parse_folder`.
pub fn parse_package(files: &[(String, Vec<u8>)]) -> (Option<Package>, Vec<Diagnostic>) {
    parse_folder(files, &[])
}
