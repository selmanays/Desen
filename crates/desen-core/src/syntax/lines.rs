//! The canonical files of a document with its line map (spec 08 §5.4,
//! §6.3): each document identity (08 §6.1) of a printed file and the
//! 1-based line its node starts on, `before` comments excluded.
//!
//! A declaration entry is on its own line when its value is broken and on
//! its member's line otherwise; the span of the entry says which. A
//! contract or types file's own identity (`contract.dsn#file`) is its first
//! line. Assets and vendored files are not printed, so they have no line.
//!
//! Beside the map, each identity has the lines of its node's whole text,
//! which the printer marks: from its first `before` comment to its last
//! line. A type's key and a file's own identity have no text of their
//! own; they have the one line the map gives them.

use std::collections::{BTreeMap, BTreeSet};

use super::document::{File, Member, MemberDecl, Package, ThingTree, TypeDecl};
use super::identity::{entry_identity, escape, member_identity, thing_identity};
use super::node::Node;
use super::normal::normalize_file;
use super::printer::{Span, SpanKind, format_file_nodes, span_addr, values_too_deep};

/// A document's canonical `.dsn` files and its line map, both by path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Printed {
    pub files: Vec<(String, String)>,
    /// Identity → `path:line`, file by file in path order and within a file
    /// in the order the printer writes the nodes.
    pub lines: Vec<(String, String)>,
    /// The first and last line of each node's whole text, 1-based and
    /// inclusive, one for each entry of `lines` and in its order.
    pub texts: Vec<(usize, usize)>,
}

/// Whether every map key of the document is its node's name (08 §5.2
/// item 3).
pub(crate) fn names_written(package: &Package) -> bool {
    package.variables.iter().all(|(name, collection)| collection.name == *name)
        && package.pages.iter().all(|(name, page)| page.name == *name)
        && package.templates.iter().all(|(name, tree)| tree.root().is_some_and(|root| root.name == *name))
        && package.samples.iter().all(|(name, sample)| sample.name == *name)
}

/// The document's files before printing, by path; `None` when a map key is
/// not its node's name (08 §5.2 item 3).
pub(crate) fn local_file_paths(package: &Package) -> Option<Vec<String>> {
    if !names_written(package) {
        return None;
    }
    let mut paths = vec!["package.dsn".to_string()];
    if package.contract.is_some() {
        paths.push("contract.dsn".into());
    }
    if package.types.is_some() {
        paths.push("types.dsn".into());
    }
    paths.extend(package.variables.keys().map(|name| format!("variables/{name}.dsn")));
    paths.extend(package.pages.keys().map(|name| format!("pages/{name}.dsn")));
    paths.extend(package.templates.keys().map(|name| format!("templates/{name}.dsn")));
    paths.extend(package.samples.keys().map(|name| format!("samples/{name}.dsn")));
    paths.sort();
    Some(paths)
}

fn local_file(package: &Package, path: &str) -> Option<File> {
    use super::document::FileKind;
    let (kind, name) = FileKind::of_path(path)?;
    Some(match kind {
        FileKind::Package => File::Package { language: package.language, manifest: package.manifest.clone() },
        FileKind::Contract => File::Contract(package.contract.as_ref()?.clone()),
        FileKind::Types => File::Types(package.types.as_ref()?.clone()),
        FileKind::Variables => File::Variables(package.variables.get(name)?.clone()),
        FileKind::Page => File::Page(package.pages.get(name)?.clone()),
        FileKind::Template => File::Thing(package.templates.get(name)?.clone()),
        FileKind::Sample => File::Sample(package.samples.get(name)?.clone()),
        FileKind::Screen => return None,
    })
}

pub(crate) fn files_of(package: &Package) -> Option<Vec<(String, File)>> {
    local_file_paths(package)?
        .into_iter()
        .map(|path| Some((path.clone(), local_file(package, &path)?)))
        .collect()
}

/// Whether the raw document has valid file names and bounded values: the
/// previous whole-document test, kept as the reference of the check's
/// file-by-file one.
#[cfg(test)]
pub(crate) fn printable_shape(package: &Package) -> bool {
    files_of(package).is_some_and(|files| files.iter().all(|(_, file)| !values_too_deep(file)))
}

/// Streams each canonical source file through the native printer in path
/// order. The observer runs before each bounded UTF-8 chunk is appended;
/// the file text is dropped before the next file. It adds no runtime text
/// limit to internal package files.
pub(crate) fn visit_source_with(package: &Package, observe: &mut dyn FnMut(&str) -> bool) -> Option<()> {
    for (_, file) in files_of(package)? {
        super::printer::format_file_with(&file, observe)?;
    }
    Some(())
}

/// `format-package`'s `.dsn` part (08 §5.4): N(d) printed file by file and
/// the line map; `None` when some node has no normal form (08 §5.2).
pub fn print_package(package: &Package) -> Option<Printed> {
    print_package_inner(package, None)
}

pub(crate) fn print_package_with(
    package: &Package,
    observe: &mut dyn FnMut(&str) -> bool,
) -> Option<Printed> {
    print_package_inner(package, Some(observe))
}

fn print_package_inner(
    package: &Package,
    mut observe: Option<&mut dyn FnMut(&str) -> bool>,
) -> Option<Printed> {
    let mut printed = Printed { files: Vec::new(), lines: Vec::new(), texts: Vec::new() };
    for (path, raw) in files_of(package)? {
        if values_too_deep(&raw) {
            return None;
        }
        let file = normalize_file(&raw);
        let (text, spans) = match &mut observe {
            Some(observe) => super::printer::format_file_nodes_with(&file, &mut **observe)?,
            None => format_file_nodes(&file)?,
        };
        let map = LineMap::new(&text, spans);
        let mut walk =
            Walk { path: &path, map: Some(&map), out: Some(&mut printed), identities: None, fragments: None };
        walk.file(&file)?;
        printed.files.push((path, text));
    }
    Some(printed)
}

/// Canonical text and native identity ranges of one actual source file.
/// This uses the same walker/printer as print_package, without a fabricated
/// package manifest or a parallel identity parser.
pub fn print_file(path: &str, raw: &File) -> Option<Printed> {
    print_file_inner(path, raw, None)
}

pub(crate) fn print_file_with(
    path: &str,
    raw: &File,
    observe: &mut dyn FnMut(&str) -> bool,
) -> Option<Printed> {
    print_file_inner(path, raw, Some(observe))
}

fn print_file_inner(
    path: &str,
    raw: &File,
    observe: Option<&mut dyn FnMut(&str) -> bool>,
) -> Option<Printed> {
    if values_too_deep(raw) {
        return None;
    }
    let file = normalize_file(raw);
    let (text, spans) = match observe {
        Some(observe) => super::printer::format_file_nodes_with(&file, observe)?,
        None => format_file_nodes(&file)?,
    };
    let map = LineMap::new(&text, spans);
    let mut printed = Printed { files: Vec::new(), lines: Vec::new(), texts: Vec::new() };
    let mut walk = Walk { path, map: Some(&map), out: Some(&mut printed), identities: None, fragments: None };
    walk.file(&file)?;
    printed.files.push((path.to_string(), text));
    Some(printed)
}

/// An exact native source fragment, including its own indentation and a
/// container comma when the node occupies one broken list slot.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Fragment {
    pub start: usize,
    pub end: usize,
    pub indent: usize,
    /// Shared native syntax context needed to make either selected side a
    /// complete source. Identity and own start/end remain the exact node.
    pub context: Option<(usize, usize)>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FragmentFile {
    pub text: String,
    pub nodes: BTreeMap<String, Fragment>,
}

/// Exact node fragments from the existing identity walker. Inline conflicts
/// force only their native containing list to break; no second parser or
/// parallel document tree is built.
pub fn conflict_fragments(path: &str, raw: &File, conflicts: &BTreeSet<String>) -> Option<FragmentFile> {
    if values_too_deep(raw) {
        return None;
    }
    let file = normalize_file(raw);
    let (text, spans) = format_file_nodes(&file)?;
    let map = LineMap::new(&text, spans);
    let mut printed = Printed { files: Vec::new(), lines: Vec::new(), texts: Vec::new() };
    let mut places = BTreeMap::new();
    Walk { path, map: Some(&map), out: Some(&mut printed), identities: None, fragments: Some(&mut places) }
        .file(&file)?;
    let mut unique = BTreeSet::new();
    let unique_identities = printed.lines.iter().all(|(id, _)| unique.insert(id));
    drop(unique);
    if !unique_identities {
        return None;
    }
    let forced = conflicts.iter().filter_map(|id| places.get(id)?.node.map(|(_, addr)| addr)).collect();
    places.clear();
    printed.lines.clear();
    printed.texts.clear();
    drop(map);
    drop(text);
    let (text, spans) = super::printer::format_merge_nodes(&file, forced)?;
    let map = LineMap::new(&text, spans);
    Walk { path, map: Some(&map), out: Some(&mut printed), identities: None, fragments: Some(&mut places) }
        .file(&file)?;
    let mut nodes: BTreeMap<_, _> = places
        .into_iter()
        .map(|(id, place)| {
            let before = &text[..place.start];
            let line_start = before.rfind('\n').map_or(0, |at| at + 1);
            let line_end = text[place.end..].find('\n').map_or(text.len(), |at| place.end + at);
            let context =
                (!text[line_start..place.start].trim().is_empty()).then_some((line_start, line_end));
            (id, Fragment { start: place.start, end: place.end, indent: place.indent, context })
        })
        .collect();
    // A page order conflict owns all its real roots even though root
    // identities start at the file rather than below the page identity.
    if let File::Page(page) = &file {
        nodes.insert(
            format!("{path}#page:{}", page.name),
            Fragment { start: 0, end: text.len(), indent: 0, context: None },
        );
    }
    Some(FragmentFile { text, nodes })
}

/// Native source identities of one local file, collected structurally by
/// exactly the line-map visitor. No printer, guessed line or vendor source.
pub(crate) fn node_identities(package: &Package, path: &str) -> Option<BTreeSet<String>> {
    let raw = local_file(package, path)?;
    if values_too_deep(&raw) {
        return None;
    }
    let file = normalize_file(&raw);
    let mut identities = BTreeSet::new();
    Walk { path, map: None, out: None, identities: Some(&mut identities), fragments: None }.file(&file)?;
    Some(identities)
}

/// Where a node starts and the lines of its whole text, 1-based.
#[derive(Clone, Copy)]
struct Place {
    line: usize,
    first: usize,
    last: usize,
    start: usize,
    end: usize,
    indent: usize,
    node: Option<(SpanKind, usize)>,
}

impl Place {
    /// An axis/mode shares its authored axis line; retain native byte metadata.
    fn line_only(self) -> Place {
        Place { first: self.line, last: self.line, ..self }
    }
}

/// Where each marked node of one printed file starts and where its whole
/// text begins and ends.
struct LineMap {
    line_starts: Vec<usize>,
    line_indents: Vec<usize>,
    text_len: usize,
    nodes: BTreeMap<(SpanKind, usize), (usize, usize, usize, bool)>,
}

impl LineMap {
    fn new(text: &str, spans: Vec<Span>) -> Self {
        let mut line_starts = vec![0];
        line_starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        let mut nodes = BTreeMap::new();
        for span in spans {
            // A node marked twice starts where it was first marked; its
            // text runs over all of its marks.
            let node =
                nodes.entry((span.kind, span.addr)).or_insert((span.start, span.start, span.end, false));
            node.1 = node.1.min(span.start);
            node.2 = node.2.max(span.end);
        }
        for node in nodes.values_mut() {
            node.3 = text.as_bytes().get(node.2) == Some(&b',');
        }
        let line_indents =
            text.split('\n').map(|line| line.bytes().take_while(|b| *b == b' ').count()).collect();
        LineMap { line_starts, line_indents, text_len: text.len(), nodes }
    }

    /// The 1-based line of a byte offset.
    fn line_of(&self, offset: usize) -> usize {
        match self.line_starts.binary_search(&offset) {
            Ok(i) => i + 1,
            Err(i) => i,
        }
    }

    /// Where `node` starts and the lines of its whole text.
    fn place<T>(&self, kind: SpanKind, node: &T) -> Option<Place> {
        let &(start, begin, end, followed_by_comma) = self.nodes.get(&(kind, span_addr(node)))?;
        let first = self.line_of(begin);
        let indent = self.line_indents.get(first.checked_sub(1)?).copied()?;
        let line_start = self.line_starts.get(first.checked_sub(1)?).copied()?;
        let begin = if begin == line_start + indent { line_start } else { begin };
        let comma =
            matches!(kind, SpanKind::Entry | SpanKind::Event | SpanKind::Param | SpanKind::CanvasPlacement)
                && followed_by_comma;
        let end = end + usize::from(comma);
        Some(Place {
            line: self.line_of(start),
            first,
            last: self.line_of(end),
            start: begin,
            end,
            indent,
            node: Some((kind, span_addr(node))),
        })
    }
}

struct Walk<'a> {
    path: &'a str,
    map: Option<&'a LineMap>,
    out: Option<&'a mut Printed>,
    identities: Option<&'a mut BTreeSet<String>>,
    fragments: Option<&'a mut BTreeMap<String, Place>>,
}

impl Walk<'_> {
    fn place<T>(&self, kind: SpanKind, node: &T) -> Option<Place> {
        self.map.and_then(|map| map.place(kind, node))
    }
    fn add(&mut self, identity: String, place: Option<Place>) {
        if let Some(identities) = self.identities.as_mut() {
            identities.insert(identity.clone());
        }
        if let (Some(place), Some(out)) = (place, self.out.as_mut()) {
            if let Some(fragments) = &mut self.fragments {
                fragments.insert(identity.clone(), place);
            }
            out.lines.push((identity, format!("{}:{}", self.path, place.line)));
            out.texts.push((place.first, place.last));
        }
    }

    fn file(&mut self, file: &File) -> Option<()> {
        let path = self.path;
        match file {
            File::Package { manifest, .. } => {
                let base = format!("{path}#manifest");
                self.add(base.clone(), self.place(SpanKind::Manifest, manifest));
                self.options(&base, &manifest.options);
                if let Some(uses) = &manifest.uses {
                    self.add(format!("{base}/uses"), self.place(SpanKind::Section, uses));
                    for entry in &uses.entries {
                        self.add(format!("{base}/uses:{}", entry.alias), self.place(SpanKind::Use, entry));
                    }
                }
                if let Some(renames) = &manifest.renames {
                    self.add(format!("{base}/renames"), self.place(SpanKind::Section, renames));
                    for entry in &renames.entries {
                        let identity = format!("{base}/renames:{}:{}", entry.kind, escape(&entry.from));
                        self.add(identity, self.place(SpanKind::Rename, entry));
                    }
                }
            }
            File::Contract(contract) => {
                self.file_node();
                self.types(&contract.types);
                for (word, decls) in [("data", &contract.data), ("action", &contract.actions)] {
                    for decl in decls {
                        self.member_decl(word, decl);
                    }
                }
            }
            File::Types(types) => {
                self.file_node();
                self.types(&types.types);
            }
            File::Variables(collection) => {
                let base = format!("{path}#{}", collection.name);
                self.add(base.clone(), self.place(SpanKind::Collection, collection));
                self.add(format!("{base}/type"), self.place(SpanKind::Value, &collection.ty));
                if let Some(axis) = &collection.axis {
                    self.add(format!("{base}/axis"), self.place(SpanKind::Axis, axis));
                    for mode in &axis.modes {
                        self.add(
                            format!("{base}/axis/mode:{}", escape(mode)),
                            self.place(SpanKind::Axis, axis).map(Place::line_only),
                        );
                    }
                }
                self.meta(&base, &collection.meta);
                if let Some(scope) = &collection.scope {
                    self.add(format!("{base}/scope"), self.place(SpanKind::Scope, scope));
                }
                for group in &collection.groups {
                    let identity = format!("{base}/group:{}", group.path);
                    self.add(identity.clone(), self.place(SpanKind::Group, group));
                    self.meta(&identity, &group.meta);
                }
                for entry in &collection.entries {
                    let identity = format!("{base}/entry:{}", entry.name);
                    self.add(identity.clone(), self.place(SpanKind::VarEntry, entry));
                    self.meta(&identity, &entry.meta);
                    for mode in entry.modes.iter().flatten() {
                        let place = self.place(SpanKind::ModeValue, mode);
                        self.add(format!("{identity}/mode:{}", mode.mode), place);
                    }
                }
            }
            File::Sample(sample) => {
                let base = format!("{path}#{}", sample.name);
                self.add(base.clone(), self.place(SpanKind::Sample, sample));
                self.options(&base, &sample.options);
            }
            File::Thing(tree) => self.tree(tree)?,
            File::Page(page) => {
                let identity = format!("{path}#page:{}", page.name);
                self.add(identity.clone(), self.place(SpanKind::Page, page));
                if super::printer::has_placements(page) {
                    self.add(format!("{identity}@placements"), self.place(SpanKind::Placements, page));
                }
                for (name, point) in &page.placements {
                    self.add(
                        format!("{identity}@placements:{name}"),
                        self.place(SpanKind::CanvasPlacement, point),
                    );
                }
                for tree in &page.trees {
                    if tree.root()?.file.is_some() {
                        return None;
                    }
                    self.tree(tree)?;
                }
            }
        }
        Some(())
    }

    /// `contract.dsn#file` and `types.dsn#file`: the file's first line.
    fn file_node(&mut self) {
        self.add(
            format!("{}#file", self.path),
            self.map.map(|map| Place {
                line: 1,
                first: 1,
                last: 1,
                start: 0,
                end: map.text_len,
                indent: 0,
                node: None,
            }),
        );
    }

    /// The metadata lines of a collection, group or entry `base` (08 §6.1).
    fn meta(&mut self, base: &str, meta: &super::document::TokenMeta) {
        if let Some(member) = &meta.description {
            self.add(format!("{base}/description"), self.place(SpanKind::Key, member));
        }
        if let Some(member) = &meta.deprecated {
            self.add(format!("{base}/deprecated"), self.place(SpanKind::Key, member));
        }
        for (key, member) in &meta.extensions {
            self.add(format!("{base}/extension:{}", escape(key)), self.place(SpanKind::Key, member));
        }
    }

    fn options(&mut self, base: &str, options: &[(String, Member)]) {
        for (name, member) in options {
            self.add(format!("{base}/option:{name}"), self.place(SpanKind::Key, member));
        }
    }

    fn types(&mut self, types: &[TypeDecl]) {
        for decl in types {
            let base = format!("{}#type:{}", self.path, decl.name);
            let place = self.place(SpanKind::TypeDecl, decl);
            self.add(base.clone(), place);
            if decl.key.is_some() {
                self.add(format!("{base}/key"), self.place(SpanKind::TypeKey, decl));
            }
            if let Some(alias) = &decl.alias {
                self.add(format!("{base}/alias"), self.place(SpanKind::Value, alias));
            }
            for field in &decl.fields {
                self.add(format!("{base}/field:{}", field.name), self.place(SpanKind::Field, field));
            }
        }
    }

    fn member_decl(&mut self, word: &str, decl: &MemberDecl) {
        let base = format!("{}#{word}:{}", self.path, decl.name);
        self.add(base.clone(), self.place(SpanKind::MemberDecl, decl));
        for param in &decl.params {
            self.add(format!("{base}/param:{}", param.name), self.place(SpanKind::Param, param));
        }
        self.add(format!("{base}/result"), self.place(SpanKind::Value, &decl.result));
        self.options(&base, &decl.options);
    }

    /// Iterative depth-first traversal uses O(authored depth) frames and the
    /// printer's existing TreeVisit guard. Cycles/shared ids never recurse.
    fn tree(&mut self, tree: &ThingTree) -> Option<()> {
        let mut visited = super::printer::TreeVisit::new(tree);
        let root = visited.enter(tree, tree.root, 0).ok()?;
        let mut path = vec![root.name.clone()];
        self.thing_lines(root, &path);
        let mut frames = vec![(tree.root, 0usize)];
        while let Some((id, next)) = frames.last_mut() {
            let thing = tree.get(*id)?;
            if let Some(child) = thing.children.get(*next).copied() {
                *next += 1;
                let depth = frames.len();
                let thing = visited.enter(tree, child, depth).ok()?;
                path.push(thing.name.clone());
                self.thing_lines(thing, &path);
                frames.push((child, 0));
            } else {
                frames.pop();
                path.pop();
            }
        }
        Some(())
    }

    fn thing_lines(&mut self, thing: &super::document::Thing, path: &[String]) {
        let names: Vec<&str> = path.iter().map(String::as_str).collect();
        let identity = thing_identity(self.path, &names);
        self.add(identity.clone(), self.place(SpanKind::Thing, thing));
        let members = thing.arguments.iter().map(|(name, member)| (name.as_str(), member));
        let lines = thing.properties.iter().map(|(key, member)| (key.as_str(), member));
        for (key, member) in members.chain(lines) {
            let member_id = member_identity(&identity, key);
            self.add(member_id.clone(), self.place(SpanKind::Key, member));
            match member.value.as_node() {
                Some(Node::Declarations { entries }) => {
                    for entry in entries {
                        let place = self.place(SpanKind::Entry, entry);
                        self.add(entry_identity(&member_id, &entry.name, true), place);
                    }
                }
                Some(Node::EventDeclarations { entries }) => {
                    for entry in entries {
                        let place = self.place(SpanKind::Event, entry);
                        self.add(entry_identity(&member_id, &entry.name, false), place);
                    }
                }
                Some(Node::Repeat { item, index, .. }) => {
                    for name in item.iter().chain(index.iter()) {
                        self.add(
                            entry_identity(&member_id, name, true),
                            self.place(SpanKind::RepeatAlias, name),
                        );
                    }
                }
                _ => {}
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MANIFEST: &str = "desen 1\n\npackage a/b // the app\n  version: \"1.0.0\"\n";

    const HOME: &str = "// Home.

page home

thing home
  state.local: {
    $a = 1,
    $b = 2,
    $c = 3,
    $d = 4,
    $e = 5,
  }

  // the title
  thing title
    content.text.value: \"x\"
    events.custom: [press]
";

    /// 08 §6.3: an identity's line is where its node starts, `before`
    /// comments excluded; an entry of a broken declaration is on its own
    /// line, an entry of a one-line one on its member's.
    #[test]
    fn identities_map_to_the_lines_their_nodes_start_on() {
        let files: Vec<(String, Vec<u8>)> = [("package.dsn", MANIFEST), ("pages/home.dsn", HOME)]
            .iter()
            .map(|(path, text)| (path.to_string(), text.as_bytes().to_vec()))
            .collect();
        let (package, diagnostics) = crate::syntax::parse_package(&files);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let printed = print_package(&package.unwrap()).unwrap();
        let texts: Vec<(&str, &str)> = printed.files.iter().map(|(p, t)| (p.as_str(), t.as_str())).collect();
        assert_eq!(texts, [("package.dsn", MANIFEST), ("pages/home.dsn", HOME)], "both are canonical");
        let lines: Vec<(&str, &str)> = printed.lines.iter().map(|(i, l)| (i.as_str(), l.as_str())).collect();
        assert_eq!(
            lines,
            [
                ("package.dsn#manifest", "package.dsn:3"),
                ("package.dsn#manifest/option:version", "package.dsn:4"),
                ("pages/home.dsn#page:home", "pages/home.dsn:3"),
                ("pages/home.dsn#home", "pages/home.dsn:5"),
                ("pages/home.dsn#home@state.local", "pages/home.dsn:6"),
                ("pages/home.dsn#home@state.local:$a", "pages/home.dsn:7"),
                ("pages/home.dsn#home@state.local:$b", "pages/home.dsn:8"),
                ("pages/home.dsn#home@state.local:$c", "pages/home.dsn:9"),
                ("pages/home.dsn#home@state.local:$d", "pages/home.dsn:10"),
                ("pages/home.dsn#home@state.local:$e", "pages/home.dsn:11"),
                ("pages/home.dsn#home/title", "pages/home.dsn:15"),
                ("pages/home.dsn#home/title@content.text.value", "pages/home.dsn:16"),
                ("pages/home.dsn#home/title@events.custom", "pages/home.dsn:17"),
                ("pages/home.dsn#home/title@events.custom:press", "pages/home.dsn:17"),
            ]
        );
    }

    #[test]
    fn page_positions_have_their_own_source_lines() {
        let source = "page work\n  // Authoring positions.\n  placements: { a: { x: 1, y: 2 }, b: { x: 3, y: 4 }, c: { x: 5, y: 6 }, d: { x: 7, y: 8 }, e: { x: 9, y: 10 } }\n\nthing a\n\nthing b\n\nthing c\n\nthing d\n\nthing e\n";
        let files = vec![
            ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
            ("pages/work.dsn".to_string(), source.as_bytes().to_vec()),
        ];
        let (package, diagnostics) = crate::syntax::parse_package(&files);
        assert!(diagnostics.is_empty(), "{diagnostics:#?}");
        let printed = print_package(&package.unwrap()).unwrap();
        let positions: Vec<_> = printed
            .lines
            .iter()
            .filter(|(id, _)| id.contains("@placements"))
            .map(|(id, line)| (id.as_str(), line.as_str()))
            .collect();
        assert_eq!(
            positions,
            [
                ("pages/work.dsn#page:work@placements", "pages/work.dsn:3"),
                ("pages/work.dsn#page:work@placements:a", "pages/work.dsn:4"),
                ("pages/work.dsn#page:work@placements:b", "pages/work.dsn:5"),
                ("pages/work.dsn#page:work@placements:c", "pages/work.dsn:6"),
                ("pages/work.dsn#page:work@placements:d", "pages/work.dsn:7"),
                ("pages/work.dsn#page:work@placements:e", "pages/work.dsn:8"),
            ]
        );
    }

    /// 08 §5.2 item 3: a map key that is not its node's name has no normal
    /// form, so nothing is printed.
    #[test]
    fn a_key_that_is_not_its_name_prints_nothing() {
        let files = vec![
            ("package.dsn".to_string(), MANIFEST.as_bytes().to_vec()),
            ("pages/home.dsn".to_string(), HOME.as_bytes().to_vec()),
        ];
        let (package, _) = crate::syntax::parse_package(&files);
        let mut package = package.unwrap();
        let home = package.pages.remove("home").unwrap();
        package.pages.insert("other".to_string(), home);
        assert_eq!(print_package(&package), None);
        assert!(crate::syntax::format_package(&package).is_empty());
    }
}
