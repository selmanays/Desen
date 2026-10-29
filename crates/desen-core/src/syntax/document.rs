//! The document model (spec 08 §1): `desen::Package` and its nodes.
//!
//! Things live in a flat arena per independent tree and refer to their children by
//! `ThingId` (docs/engineering.md, "Veri tasarımı"). Maps whose canonical
//! order is not byte order are vectors kept in canonical order (08 §3).

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::unicode::normalize::nfc;
use crate::value::{FileRef, Value};

/// Comments of a whole file (08 §1.5).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct FileNote {
    pub head: Vec<String>,
    pub tail: Vec<String>,
}

/// Comments of a line that cannot open a body.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct LineNote {
    pub before: Vec<String>,
    pub after: Option<String>,
}

/// Comments of a construct that can own a body.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Note {
    pub before: Vec<String>,
    pub after: Option<String>,
    pub end: Vec<String>,
}

impl FileNote {
    pub fn is_empty(&self) -> bool {
        self.head.is_empty() && self.tail.is_empty()
    }
}

impl LineNote {
    pub fn is_empty(&self) -> bool {
        self.before.is_empty() && self.after.is_none()
    }
}

impl Note {
    pub fn is_empty(&self) -> bool {
        self.before.is_empty() && self.after.is_none() && self.end.is_empty()
    }
}

/// An argument, property or option value with its comments.
#[derive(Debug, Clone, PartialEq)]
pub struct Member {
    pub value: Value,
    pub note: Option<LineNote>,
}

impl Member {
    pub fn new(value: Value) -> Self {
        Member { value, note: None }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ThingId(pub u32);

#[derive(Debug, Clone, PartialEq)]
pub struct Thing {
    pub name: String,
    /// One-segment names without `$`, in byte order.
    pub arguments: BTreeMap<String, Member>,
    /// Canonical key text to member, in key order (08 §3.2).
    pub properties: Vec<(String, Member)>,
    /// Source order.
    pub children: Vec<ThingId>,
    pub note: Option<Note>,
    /// File comments on a template definition or a legacy screen root.
    pub file: Option<FileNote>,
}

impl Thing {
    pub fn new(name: &str) -> Self {
        Thing {
            name: name.to_string(),
            arguments: BTreeMap::new(),
            properties: Vec::new(),
            children: Vec::new(),
            note: None,
            file: None,
        }
    }

    pub fn property(&self, key: &str) -> Option<&Member> {
        self.properties.iter().find(|(k, _)| k == key).map(|(_, m)| m)
    }
}

/// One independent thing tree; a page owns zero or more of these arenas.
#[derive(Debug, Clone, PartialEq)]
pub struct ThingTree {
    pub things: Vec<Thing>,
    pub root: ThingId,
}

impl ThingTree {
    pub fn get(&self, id: ThingId) -> Option<&Thing> {
        self.things.get(id.0 as usize)
    }

    pub fn root(&self) -> Option<&Thing> {
        self.get(self.root)
    }
}

/// An authored root's position on its page, independent of runtime geometry.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CanvasPlacement {
    pub x: f64,
    pub y: f64,
}

/// A workspace document, never a thing or a runtime scope.
#[derive(Debug, Clone, PartialEq)]
pub struct DesignPage {
    pub name: String,
    pub trees: Vec<ThingTree>,
    pub placements: BTreeMap<String, CanvasPlacement>,
    pub note: Option<Note>,
    pub file: Option<FileNote>,
    pub placements_note: Option<LineNote>,
}

impl DesignPage {
    pub fn new(name: &str) -> Self {
        Self {
            name: name.to_string(),
            trees: Vec::new(),
            placements: BTreeMap::new(),
            note: None,
            file: None,
            placements_note: None,
        }
    }

    pub fn tree(&self, name: &str) -> Option<&ThingTree> {
        self.trees.iter().find(|tree| tree.root().is_some_and(|root| root.name == name))
    }

    pub fn tree_mut(&mut self, name: &str) -> Option<&mut ThingTree> {
        self.trees.iter_mut().find(|tree| tree.root().is_some_and(|root| root.name == name))
    }
}

/// A manifest section (`uses` or `renames`); absent when it has no lines.
#[derive(Debug, Clone, PartialEq)]
pub struct Section<T> {
    pub entries: Vec<T>,
    pub note: Option<Note>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Use {
    pub alias: String,
    /// `"owner/name@x.y.z"`.
    pub pin: String,
    pub note: Option<LineNote>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Rename {
    pub kind: String,
    pub from: String,
    pub to: String,
    pub note: Option<LineNote>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Manifest {
    pub owner: String,
    pub name: String,
    /// `version`, `engine` and `entry`, in that order.
    pub options: Vec<(String, Member)>,
    pub uses: Option<Section<Use>>,
    pub renames: Option<Section<Rename>>,
    /// `before` holds the comments between `desen N` and `package`.
    pub note: Option<Note>,
    /// `head` is always empty.
    pub file: Option<FileNote>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Field {
    pub name: String,
    pub ty: Value,
    pub note: Option<LineNote>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Param {
    pub name: String,
    pub ty: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub struct MemberDecl {
    pub name: String,
    pub params: Vec<Param>,
    pub result: Value,
    /// Canonical option order (08 §3.3).
    pub options: Vec<(String, Member)>,
    pub note: Option<Note>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeDecl {
    pub name: String,
    pub key: Option<String>,
    pub fields: Vec<Field>,
    /// The type of `type X = T`; `fields` is then empty.
    pub alias: Option<Value>,
    pub note: Option<Note>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Contract {
    pub types: Vec<TypeDecl>,
    pub data: Vec<MemberDecl>,
    pub actions: Vec<MemberDecl>,
    pub file: Option<FileNote>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct TypeFile {
    pub types: Vec<TypeDecl>,
    pub file: Option<FileNote>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Axis {
    pub name: String,
    pub modes: Vec<String>,
    pub note: Option<LineNote>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ModeValue {
    pub mode: String,
    pub value: Value,
    pub note: Option<LineNote>,
}

/// The metadata lines of a collection, a group or an entry (02 §8.11):
/// `description`, `deprecated` and `extension` lines.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TokenMeta {
    /// A text.
    pub description: Option<Member>,
    /// A boolean or a text reason.
    pub deprecated: Option<Member>,
    /// Vendor keys and their plain constants, by key bytes.
    pub extensions: Vec<(String, Member)>,
}

impl TokenMeta {
    pub fn is_empty(&self) -> bool {
        self.description.is_none() && self.deprecated.is_none() && self.extensions.is_empty()
    }
}

/// A `group <path>` line of a collection and its metadata (02 §8.11).
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub path: String,
    pub meta: TokenMeta,
    pub note: Option<Note>,
}

/// A collection's `scope [strict] <path>, …` line (02 §8.10).
#[derive(Debug, Clone, PartialEq)]
pub struct Scope {
    pub strict: bool,
    /// Schema paths, in schema order.
    pub paths: Vec<String>,
    pub note: Option<LineNote>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct VarEntry {
    /// An entry path as written: an INT, or NAMEs joined by `.` with an
    /// optional INT last (02 §8.4).
    pub name: String,
    /// The single value; `none` in the per-mode form.
    pub value: Value,
    /// `None` in the single-value form.
    pub modes: Option<Vec<ModeValue>>,
    pub meta: TokenMeta,
    pub note: Option<Note>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Collection {
    pub name: String,
    pub ty: Value,
    pub axis: Option<Axis>,
    pub meta: TokenMeta,
    pub scope: Option<Scope>,
    /// By path.
    pub groups: Vec<Group>,
    pub entries: Vec<VarEntry>,
    pub note: Option<Note>,
    pub file: Option<FileNote>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Sample {
    pub name: String,
    /// Canonical option order (08 §3.3).
    pub options: Vec<(String, Member)>,
    pub note: Option<Note>,
    pub file: Option<FileNote>,
}

/// The format of an asset file (08 §1.2 `Asset.format`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AssetFormat {
    Png,
    Jpeg,
    Svg,
    Ttf,
}

impl AssetFormat {
    /// The symbol that names the format in the document.
    pub fn name(self) -> &'static str {
        match self {
            AssetFormat::Png => "png",
            AssetFormat::Jpeg => "jpeg",
            AssetFormat::Svg => "svg",
            AssetFormat::Ttf => "ttf",
        }
    }

    pub fn of_name(name: &str) -> Option<AssetFormat> {
        match name {
            "png" => Some(AssetFormat::Png),
            "jpeg" => Some(AssetFormat::Jpeg),
            "svg" => Some(AssetFormat::Svg),
            "ttf" => Some(AssetFormat::Ttf),
            _ => None,
        }
    }

    /// The format a file extension names (02 §1).
    pub fn of_extension(extension: &str) -> Option<AssetFormat> {
        match extension {
            "png" => Some(AssetFormat::Png),
            "jpg" => Some(AssetFormat::Jpeg),
            "svg" => Some(AssetFormat::Svg),
            "ttf" => Some(AssetFormat::Ttf),
            _ => None,
        }
    }

    /// The file extension: `jpg` for `jpeg` (02 §1).
    pub fn extension(self) -> &'static str {
        match self {
            AssetFormat::Png => "png",
            AssetFormat::Jpeg => "jpg",
            AssetFormat::Svg => "svg",
            AssetFormat::Ttf => "ttf",
        }
    }

    /// The MIME type of files of this format.
    pub fn mime_type(self) -> &'static str {
        match self {
            AssetFormat::Png => "image/png",
            AssetFormat::Jpeg => "image/jpeg",
            AssetFormat::Svg => "image/svg+xml",
            AssetFormat::Ttf => "font/ttf",
        }
    }
}

/// An image, a vector or a font face (08 §1.2 `Asset`). The document holds
/// no path: the path is built from these fields (08 §1.2 item 3).
#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    /// The image or vector stem, or the font family.
    pub name: String,
    /// `2x` or `3x` for an image, the face (`400`, `700-italic`) for a font.
    pub variant: Option<String>,
    pub format: AssetFormat,
    pub data: FileRef,
}

/// The content of one file of a package, as `map<text | file>` holds it
/// (05 §15.9): a text or a `file`.
#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Text(Rc<str>),
    File(FileRef),
}

impl Content {
    /// A file of a package from its bytes: a `.dsn` file whose bytes are NFC
    /// UTF-8 is that text, any other file a `file` named by the path's last
    /// segment. Either way the bytes are kept exactly.
    pub fn from_bytes(path: &str, bytes: Vec<u8>) -> Content {
        if path.ends_with(".dsn")
            && let Ok(text) = std::str::from_utf8(&bytes)
            && nfc(text) == text
        {
            return Content::Text(Rc::from(text));
        }
        let name = path.rsplit('/').next().unwrap_or(path);
        let format = path.rsplit_once('.').and_then(|(_, extension)| AssetFormat::of_extension(extension));
        let mime_type = format.map_or("", AssetFormat::mime_type);
        Content::File(FileRef::new(name, mime_type, bytes))
    }

    pub fn bytes(&self) -> Option<&[u8]> {
        match self {
            Content::Text(text) => Some(text.as_bytes()),
            Content::File(file) => file.bytes(),
        }
    }
}

/// A package's `.dsn` document (08 §1.2). The assets and the vendored
/// folders come with it from `folder::read_folder`.
#[derive(Debug, Clone, PartialEq)]
pub struct Package {
    /// The N of `desen N`.
    pub language: u32,
    pub manifest: Manifest,
    pub contract: Option<Contract>,
    pub types: Option<TypeFile>,
    pub variables: BTreeMap<String, Collection>,
    pub pages: BTreeMap<String, DesignPage>,
    pub templates: BTreeMap<String, ThingTree>,
    pub samples: BTreeMap<String, Sample>,
}

impl Package {
    /// Independent trees in page-name and authored-root order.
    pub fn trees(&self) -> impl Iterator<Item = (&String, &ThingTree)> {
        self.pages.iter().flat_map(|(name, page)| page.trees.iter().map(move |tree| (name, tree)))
    }

    /// Every authored definition with its real source file, without a page wrapper.
    pub fn source_trees(&self) -> impl Iterator<Item = (String, &ThingTree)> {
        self.trees()
            .map(|(page, tree)| (format!("pages/{page}.dsn"), tree))
            .chain(self.templates.iter().map(|(name, tree)| (format!("templates/{name}.dsn"), tree)))
    }

    pub fn screens(&self) -> impl Iterator<Item = (&String, &ThingTree)> {
        self.roots_with("structure.screen")
    }

    pub fn templates(&self) -> impl Iterator<Item = (&String, &ThingTree)> {
        self.templates.iter()
    }

    fn roots_with<'a>(&'a self, property: &'a str) -> impl Iterator<Item = (&'a String, &'a ThingTree)> {
        self.trees().filter_map(move |(_, tree)| {
            let root = tree.root()?;
            (root.property(property).is_some_and(|member| member.value == Value::Boolean(true)))
                .then_some((&root.name, tree))
        })
    }

    pub fn screen(&self, name: &str) -> Option<&ThingTree> {
        self.screens().find(|(root, _)| root.as_str() == name).map(|(_, tree)| tree)
    }

    pub fn template(&self, name: &str) -> Option<&ThingTree> {
        self.templates.get(name)
    }
}

/// The document of one parsed `.dsn` file.
#[derive(Debug, Clone, PartialEq)]
pub enum File {
    Package {
        language: u32,
        manifest: Manifest,
    },
    Contract(Contract),
    Types(TypeFile),
    Variables(Collection),
    Sample(Sample),
    Page(DesignPage),
    /// A canonical template definition, or a legacy screen input.
    Thing(ThingTree),
}

/// The grammar of a `.dsn` file, chosen by its path (01 §6.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FileKind {
    Package,
    Contract,
    Types,
    Variables,
    Page,
    Screen,
    Template,
    Sample,
}

impl FileKind {
    /// The kind and declaration stem for a package-relative path.
    pub fn of_path(path: &str) -> Option<(FileKind, &str)> {
        match path {
            "package.dsn" => return Some((FileKind::Package, "package")),
            "contract.dsn" => return Some((FileKind::Contract, "contract")),
            "types.dsn" => return Some((FileKind::Types, "types")),
            _ => {}
        }
        let (folder, file) = path.split_once('/')?;
        let stem = file.strip_suffix(".dsn")?;
        if stem.is_empty() || stem.contains('/') {
            return None;
        }
        let kind = match folder {
            "variables" => FileKind::Variables,
            "pages" => FileKind::Page,
            "screens" => FileKind::Screen,
            "templates" => FileKind::Template,
            "samples" => FileKind::Sample,
            _ => return None,
        };
        Some((kind, stem))
    }
}
