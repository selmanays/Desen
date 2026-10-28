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

use std::collections::BTreeMap;

use super::document::{File, Member, MemberDecl, Package, ThingId, ThingTree, TypeDecl};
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
pub(crate) fn files_of(package: &Package) -> Option<Vec<(String, File)>> {
    if !names_written(package) {
        return None;
    }
    let mut files = vec![(
        "package.dsn".to_string(),
        File::Package { language: package.language, manifest: package.manifest.clone() },
    )];
    if let Some(contract) = &package.contract {
        files.push(("contract.dsn".to_string(), File::Contract(contract.clone())));
    }
    if let Some(types) = &package.types {
        files.push(("types.dsn".to_string(), File::Types(types.clone())));
    }
    for (name, collection) in &package.variables {
        files.push((format!("variables/{name}.dsn"), File::Variables(collection.clone())));
    }
    for (name, page) in &package.pages {
        files.push((format!("pages/{name}.dsn"), File::Page(page.clone())));
    }
    for (name, tree) in &package.templates {
        files.push((format!("templates/{name}.dsn"), File::Thing(tree.clone())));
    }
    for (name, sample) in &package.samples {
        files.push((format!("samples/{name}.dsn"), File::Sample(sample.clone())));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    Some(files)
}

/// Whether the raw document has valid file names and bounded values: the
/// previous whole-document test, kept as the reference of the check's
/// file-by-file one.
#[cfg(test)]
pub(crate) fn printable_shape(package: &Package) -> bool {
    files_of(package).is_some_and(|files| files.iter().all(|(_, file)| !values_too_deep(file)))
}

/// `format-package`'s `.dsn` part (08 §5.4): N(d) printed file by file and
/// the line map; `None` when some node has no normal form (08 §5.2).
pub fn print_package(package: &Package) -> Option<Printed> {
    let mut printed = Printed { files: Vec::new(), lines: Vec::new(), texts: Vec::new() };
    for (path, raw) in files_of(package)? {
        if values_too_deep(&raw) {
            return None;
        }
        let file = normalize_file(&raw);
        let (text, spans) = format_file_nodes(&file)?;
        let map = LineMap::new(&text, spans);
        let mut walk = Walk { path: &path, map: &map, out: &mut printed };
        walk.file(&file);
        printed.files.push((path, text));
    }
    Some(printed)
}

/// Where a node starts and the lines of its whole text, 1-based.
#[derive(Clone, Copy)]
struct Place {
    line: usize,
    first: usize,
    last: usize,
}

impl Place {
    /// The place of a node that is a part of its line and has no text of
    /// its own: that line.
    fn line_only(self) -> Place {
        Place { line: self.line, first: self.line, last: self.line }
    }
}

/// Where each marked node of one printed file starts and where its whole
/// text begins and ends.
struct LineMap {
    line_starts: Vec<usize>,
    nodes: BTreeMap<(SpanKind, usize), (usize, usize, usize)>,
}

impl LineMap {
    fn new(text: &str, spans: Vec<Span>) -> Self {
        let mut line_starts = vec![0];
        line_starts.extend(text.match_indices('\n').map(|(i, _)| i + 1));
        let mut nodes = BTreeMap::new();
        for span in spans {
            // A node marked twice starts where it was first marked; its
            // text runs over all of its marks.
            let node = nodes.entry((span.kind, span.addr)).or_insert((span.start, span.start, span.end));
            node.1 = node.1.min(span.start);
            node.2 = node.2.max(span.end);
        }
        LineMap { line_starts, nodes }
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
        let &(start, begin, end) = self.nodes.get(&(kind, span_addr(node)))?;
        Some(Place { line: self.line_of(start), first: self.line_of(begin), last: self.line_of(end) })
    }
}

struct Walk<'a> {
    path: &'a str,
    map: &'a LineMap,
    out: &'a mut Printed,
}

impl Walk<'_> {
    fn add(&mut self, identity: String, place: Option<Place>) {
        if let Some(place) = place {
            self.out.lines.push((identity, format!("{}:{}", self.path, place.line)));
            self.out.texts.push((place.first, place.last));
        }
    }

    fn file(&mut self, file: &File) {
        let path = self.path;
        match file {
            File::Package { manifest, .. } => {
                let base = format!("{path}#manifest");
                self.add(base.clone(), self.map.place(SpanKind::Manifest, manifest));
                self.options(&base, &manifest.options);
                if let Some(uses) = &manifest.uses {
                    self.add(format!("{base}/uses"), self.map.place(SpanKind::Section, uses));
                    for entry in &uses.entries {
                        self.add(
                            format!("{base}/uses:{}", entry.alias),
                            self.map.place(SpanKind::Use, entry),
                        );
                    }
                }
                if let Some(renames) = &manifest.renames {
                    self.add(format!("{base}/renames"), self.map.place(SpanKind::Section, renames));
                    for entry in &renames.entries {
                        let identity = format!("{base}/renames:{}:{}", entry.kind, escape(&entry.from));
                        self.add(identity, self.map.place(SpanKind::Rename, entry));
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
                self.add(base.clone(), self.map.place(SpanKind::Collection, collection));
                self.add(format!("{base}/type"), self.map.place(SpanKind::Value, &collection.ty));
                if let Some(axis) = &collection.axis {
                    self.add(format!("{base}/axis"), self.map.place(SpanKind::Axis, axis));
                }
                self.meta(&base, &collection.meta);
                if let Some(scope) = &collection.scope {
                    self.add(format!("{base}/scope"), self.map.place(SpanKind::Scope, scope));
                }
                for group in &collection.groups {
                    let identity = format!("{base}/group:{}", group.path);
                    self.add(identity.clone(), self.map.place(SpanKind::Group, group));
                    self.meta(&identity, &group.meta);
                }
                for entry in &collection.entries {
                    let identity = format!("{base}/entry:{}", entry.name);
                    self.add(identity.clone(), self.map.place(SpanKind::VarEntry, entry));
                    self.meta(&identity, &entry.meta);
                    for mode in entry.modes.iter().flatten() {
                        let place = self.map.place(SpanKind::ModeValue, mode);
                        self.add(format!("{identity}/mode:{}", mode.mode), place);
                    }
                }
            }
            File::Sample(sample) => {
                let base = format!("{path}#{}", sample.name);
                self.add(base.clone(), self.map.place(SpanKind::Sample, sample));
                self.options(&base, &sample.options);
            }
            File::Thing(tree) => self.thing(tree, tree.root, &mut Vec::new()),
            File::Page(page) => {
                let identity = format!("{path}#page:{}", page.name);
                self.add(identity.clone(), self.map.place(SpanKind::Page, page));
                self.add(format!("{identity}@placements"), self.map.place(SpanKind::Placements, page));
                for (name, point) in &page.placements {
                    self.add(
                        format!("{identity}@placements:{name}"),
                        self.map.place(SpanKind::CanvasPlacement, point),
                    );
                }
                for tree in &page.trees {
                    self.thing(tree, tree.root, &mut Vec::new());
                }
            }
        }
    }

    /// `contract.dsn#file` and `types.dsn#file`: the file's first line.
    fn file_node(&mut self) {
        self.add(format!("{}#file", self.path), Some(Place { line: 1, first: 1, last: 1 }));
    }

    /// The metadata lines of a collection, group or entry `base` (08 §6.1).
    fn meta(&mut self, base: &str, meta: &super::document::TokenMeta) {
        if let Some(member) = &meta.description {
            self.add(format!("{base}/description"), self.map.place(SpanKind::Key, member));
        }
        if let Some(member) = &meta.deprecated {
            self.add(format!("{base}/deprecated"), self.map.place(SpanKind::Key, member));
        }
        for (key, member) in &meta.extensions {
            self.add(format!("{base}/extension:{}", escape(key)), self.map.place(SpanKind::Key, member));
        }
    }

    fn options(&mut self, base: &str, options: &[(String, Member)]) {
        for (name, member) in options {
            self.add(format!("{base}/option:{name}"), self.map.place(SpanKind::Key, member));
        }
    }

    fn types(&mut self, types: &[TypeDecl]) {
        for decl in types {
            let base = format!("{}#type:{}", self.path, decl.name);
            let place = self.map.place(SpanKind::TypeDecl, decl);
            self.add(base.clone(), place);
            if decl.key.is_some() {
                self.add(format!("{base}/key"), place.map(Place::line_only));
            }
            if let Some(alias) = &decl.alias {
                self.add(format!("{base}/alias"), self.map.place(SpanKind::Value, alias));
            }
            for field in &decl.fields {
                self.add(format!("{base}/field:{}", field.name), self.map.place(SpanKind::Field, field));
            }
        }
    }

    fn member_decl(&mut self, word: &str, decl: &MemberDecl) {
        let base = format!("{}#{word}:{}", self.path, decl.name);
        self.add(base.clone(), self.map.place(SpanKind::MemberDecl, decl));
        for param in &decl.params {
            self.add(format!("{base}/param:{}", param.name), self.map.place(SpanKind::Param, param));
        }
        self.add(format!("{base}/result"), self.map.place(SpanKind::Value, &decl.result));
        self.options(&base, &decl.options);
    }

    fn thing(&mut self, tree: &ThingTree, id: ThingId, path: &mut Vec<String>) {
        let Some(thing) = tree.get(id) else { return };
        path.push(thing.name.clone());
        let names: Vec<&str> = path.iter().map(String::as_str).collect();
        let identity = thing_identity(self.path, &names);
        self.add(identity.clone(), self.map.place(SpanKind::Thing, thing));
        let members = thing.arguments.iter().map(|(name, member)| (name.as_str(), member));
        let lines = thing.properties.iter().map(|(key, member)| (key.as_str(), member));
        for (key, member) in members.chain(lines) {
            let member_id = member_identity(&identity, key);
            self.add(member_id.clone(), self.map.place(SpanKind::Key, member));
            match member.value.as_node() {
                Some(Node::Declarations { entries }) => {
                    for entry in entries {
                        let place = self.map.place(SpanKind::Entry, entry);
                        self.add(entry_identity(&member_id, &entry.name, true), place);
                    }
                }
                Some(Node::EventDeclarations { entries }) => {
                    for entry in entries {
                        let place = self.map.place(SpanKind::Event, entry);
                        self.add(entry_identity(&member_id, &entry.name, false), place);
                    }
                }
                _ => {}
            }
        }
        for child in &thing.children {
            self.thing(tree, *child, path);
        }
        path.pop();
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
