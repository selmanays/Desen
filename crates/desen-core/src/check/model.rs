//! The checked package: its normalized files, their canonical texts, and
//! the static facts of every thing that name lookups need (spec 03, 05 §6).

use std::collections::BTreeMap;
use std::rc::Rc;

use super::locate::{TextMap, member_identity, thing_identity};
use crate::syntax::document::{File, FileKind, Package, Thing, ThingTree};
use crate::syntax::format_file_spans;
use crate::syntax::node::{DeclEntry, EventDecl, Node};
use crate::value::Value;

/// One checked file: its normal form and its canonical text, whose spans
/// are keyed by the addresses of these very nodes. A later check of the
/// same written file shares it.
pub(crate) struct FileDoc {
    pub path: String,
    pub file: File,
    pub text: TextMap,
}

/// What a declaration entry declares (04 §1.2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum DeclKind {
    Parameter,
    Local,
    Derived,
    Source,
}

/// A name a thing declares.
pub(crate) struct Decl<'d> {
    pub name: Rc<str>,
    pub kind: DeclKind,
    pub entry: &'d DeclEntry,
}

/// A `structure.each` line of a thing.
pub(crate) struct Each<'d> {
    pub source: &'d Value,
    /// The element alias; `item` when `as` is not written.
    pub item: Option<Rc<str>>,
    /// The index alias; `index` when `as` is not written.
    pub index: Option<Rc<str>>,
}

/// The static facts of one thing.
pub(crate) struct ThingInfo<'d> {
    pub thing: &'d Thing,
    pub parent: Option<u32>,
    /// `file#a/b`.
    pub identity: String,
    pub decls: Vec<Decl<'d>>,
    pub each: Option<Each<'d>>,
    pub events: Vec<&'d EventDecl>,
    /// The template `structure.instance` names, as written.
    pub instance: Option<Rc<str>>,
    /// `structure.instance` names a dependency's template (`alias::name`).
    pub qualified_instance: bool,
}

/// One independent definition on a page. A page is not a lexical parent.
pub(crate) struct TreeDoc<'d> {
    pub file: usize,
    pub kind: FileKind,
    pub name: String,
    pub tree: &'d ThingTree,
    pub things: Vec<ThingInfo<'d>>,
}

impl<'d> TreeDoc<'d> {
    pub fn info(&self, id: u32) -> Option<&ThingInfo<'d>> {
        self.things.get(id as usize)
    }

    pub fn root(&self) -> u32 {
        self.tree.root.0
    }

    /// `id` and its lexical ancestors, innermost first.
    pub fn chain(&self, id: u32) -> Vec<u32> {
        let mut out = Vec::new();
        let mut at = Some(id);
        while let Some(i) = at {
            if out.contains(&i) || out.len() > self.things.len() {
                break;
            }
            out.push(i);
            at = self.info(i).and_then(|t| t.parent);
        }
        out
    }

    pub fn is_ancestor_or_self(&self, ancestor: u32, of: u32) -> bool {
        self.chain(of).contains(&ancestor)
    }
}

/// The whole checked package.
pub(crate) struct Model<'d> {
    pub files: &'d [Rc<FileDoc>],
    pub trees: Vec<TreeDoc<'d>>,
    pub screens: BTreeMap<String, usize>,
    pub templates: BTreeMap<String, usize>,
    pub manifest: Option<(usize, &'d crate::syntax::document::Manifest)>,
    pub contract: Option<&'d crate::syntax::document::Contract>,
    pub types_file: Option<usize>,
    /// `types.dsn` or `contract.dsn` did not parse: every type name is
    /// assumed to exist (10 §2.5 item 4).
    pub types_unparsed: bool,
    /// `contract.dsn` did not parse: every member name is assumed to exist
    /// and takes any arguments (10 §2.5 item 4).
    pub contract_unparsed: bool,
    /// Legacy screen files that did not parse, by name: references to them
    /// are assumed to resolve.
    pub unparsed_roots: Vec<String>,
    /// Independent template files that did not parse, by definition name.
    pub unparsed_templates: Vec<String>,
    /// A broken authoring page may contain any screen name.
    pub unparsed_pages: bool,
    /// A variables file did not parse: it may declare any axis and mode.
    pub variables_unparsed: bool,
    pub context: super::Context,
    /// While the trees of one file are walked: that file, and what the
    /// walk read of other files (`Read`).
    reads: std::cell::RefCell<Option<(usize, std::collections::BTreeSet<Read>)>>,
    /// The scoped collections' policies, read once (02 §8.10).
    policies: std::cell::OnceCell<Vec<Policy>>,
}

/// A scoped collection's policy: its name, whether it is strict and the
/// schema entries its scope covers.
pub(crate) struct Policy {
    pub name: String,
    pub strict: bool,
    pub covered: std::collections::BTreeSet<&'static str>,
}

/// The actual pagination interface read for one root parameter. Other
/// body properties and unrelated declarations are not dependencies.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum PaginationUse {
    Direct,
    Forward { template: Rc<str>, argument: String },
}

/// What a walk of one file's trees read of other files (08 §8.1 item 3):
/// a name it looked up and the file that defines it (none when nothing
/// does); of another file's root thing, by the file and the root's name,
/// its parameters, its custom events, one line or only whether it writes
/// one; the paths of the variables files; or a whole file. A later check whose model gives the same reads
/// would walk that file the same way.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Read {
    Template(String, Option<String>),
    Screen(String, Option<String>),
    Collection(String, Option<String>),
    Params(String, String),
    Pagination(String, String, usize, Vec<PaginationUse>),
    Events(String, String),
    Line(String, String, String),
    Has(String, String, String),
    Variables(Vec<String>),
    /// The scoped collections: each name with its scope line and type.
    Scopes(Vec<(String, String)>),
    File(String),
}

/// Splits a normalized package into files and prints each one.
pub(crate) fn file_docs(package: Package) -> Vec<Rc<FileDoc>> {
    split_files(package, true)
}

/// Splits a package into files without printing them: for a walk that
/// locates nothing (`typing`).
pub(crate) fn unprinted_file_docs(package: Package) -> Vec<Rc<FileDoc>> {
    split_files(package, false)
}

fn split_files(package: Package, print: bool) -> Vec<Rc<FileDoc>> {
    let mut files = Vec::new();
    let Package { language, manifest, contract, types, variables, pages, templates, samples } = package;
    files.push(("package.dsn".to_string(), File::Package { language, manifest }));
    if let Some(contract) = contract {
        files.push(("contract.dsn".to_string(), File::Contract(contract)));
    }
    if let Some(types) = types {
        files.push(("types.dsn".to_string(), File::Types(types)));
    }
    for (name, collection) in variables {
        files.push((format!("variables/{name}.dsn"), File::Variables(collection)));
    }
    for (name, page) in pages {
        files.push((format!("pages/{name}.dsn"), File::Page(page)));
    }
    for (name, tree) in templates {
        files.push((format!("templates/{name}.dsn"), File::Thing(tree)));
    }
    for (name, sample) in samples {
        files.push((format!("samples/{name}.dsn"), File::Sample(sample)));
    }
    files.sort_by(|a, b| a.0.cmp(&b.0));
    files
        .into_iter()
        .map(|(path, file)| {
            // Printing after the move keeps the spans' addresses valid: the
            // nodes live in heap buffers that moving a `File` does not touch.
            let printed = if print { format_file_spans(&file) } else { None };
            let text = match printed {
                Some((text, spans)) => TextMap::new(text, spans),
                None => TextMap::empty(),
            };
            Rc::new(FileDoc { path, file, text })
        })
        .collect()
}

fn declarations(thing: &Thing) -> Vec<Decl<'_>> {
    let mut out = Vec::new();
    for (key, kind) in [
        ("structure.parameters", DeclKind::Parameter),
        ("state.local", DeclKind::Local),
        ("state.derived", DeclKind::Derived),
        ("data.binding", DeclKind::Source),
    ] {
        if let Some(Node::Declarations { entries }) = thing.property(key).and_then(|m| m.value.as_node()) {
            for entry in entries {
                out.push(Decl { name: entry.name.clone(), kind, entry });
            }
        }
    }
    out
}

fn each(thing: &Thing) -> Option<Each<'_>> {
    let member = thing.property("structure.each")?;
    match member.value.as_node() {
        Some(Node::Repeat { source, item, index, .. }) => {
            let (item, index) = match (item, index) {
                (None, _) => (Some(Rc::from("item")), Some(Rc::from("index"))),
                (Some(item), index) => (Some(item.clone()), index.clone()),
            };
            Some(Each { source, item, index })
        }
        _ => None,
    }
}

fn instance(thing: &Thing) -> (Option<Rc<str>>, bool) {
    match thing.property("structure.instance").map(|m| &m.value) {
        Some(Value::Symbol(name)) => (Some(name.clone()), false),
        Some(Value::Expr(node)) => match &**node {
            Node::Qualified { package, name } => (Some(Rc::from(format!("{package}::{name}"))), true),
            _ => (None, false),
        },
        _ => (None, false),
    }
}

fn tree_doc<'d>(file: usize, file_path: &str, kind: FileKind, tree: &'d ThingTree) -> TreeDoc<'d> {
    let count = tree.things.len();
    let mut parent: Vec<Option<u32>> = vec![None; count];
    for (i, thing) in tree.things.iter().enumerate() {
        for child in &thing.children {
            if let Some(slot) = parent.get_mut(child.0 as usize) {
                *slot = u32::try_from(i).ok();
            }
        }
    }
    let mut names: Vec<Vec<String>> = vec![Vec::new(); count];
    let mut depth = vec![0u32; count];
    // Walk from the root so paths and depths follow the tree, not the arena.
    let mut stack = vec![(tree.root, vec![], 0u32)];
    let mut seen = vec![false; count];
    while let Some((id, mut path, d)) = stack.pop() {
        let Some(thing) = tree.get(id) else { continue };
        if seen.get(id.0 as usize).copied().unwrap_or(true) {
            continue;
        }
        if let Some(s) = seen.get_mut(id.0 as usize) {
            *s = true;
        }
        path.push(thing.name.clone());
        if let Some(slot) = names.get_mut(id.0 as usize) {
            *slot = path.clone();
        }
        if let Some(slot) = depth.get_mut(id.0 as usize) {
            *slot = d;
        }
        for child in thing.children.iter().rev() {
            stack.push((*child, path.clone(), d + 1));
        }
    }
    let things = tree
        .things
        .iter()
        .enumerate()
        .map(|(i, thing)| {
            let path: Vec<&str> =
                names.get(i).map(|p| p.iter().map(String::as_str).collect()).unwrap_or_default();
            let events = custom_events(thing).iter().collect();
            let (instance, qualified_instance) = instance(thing);
            ThingInfo {
                thing,
                parent: parent.get(i).copied().flatten(),
                identity: thing_identity(file_path, &path),
                decls: declarations(thing),
                each: each(thing),
                events,
                instance,
                qualified_instance,
            }
        })
        .collect();
    let name = tree.root().map(|t| t.name.clone()).unwrap_or_default();
    TreeDoc { file, kind, name, tree, things }
}

impl<'d> Model<'d> {
    pub fn with_context(mut self, context: &super::Context) -> Self {
        self.context = context.clone();
        self.variables_unparsed |= context.variables_unparsed;
        self
    }

    pub fn new(files: &'d [Rc<FileDoc>]) -> Self {
        let mut model = Model {
            files,
            trees: Vec::new(),
            screens: BTreeMap::new(),
            templates: BTreeMap::new(),
            manifest: None,
            contract: None,
            types_file: None,
            types_unparsed: false,
            contract_unparsed: false,
            unparsed_roots: Vec::new(),
            unparsed_templates: Vec::new(),
            unparsed_pages: false,
            variables_unparsed: false,
            context: super::Context::default(),
            reads: std::cell::RefCell::new(None),
            policies: std::cell::OnceCell::new(),
        };
        for (index, doc) in files.iter().enumerate() {
            match &doc.file {
                File::Page(page) => {
                    for tree in &page.trees {
                        let kind = root_kind(tree);
                        let tree_doc = tree_doc(index, &doc.path, kind, tree);
                        let at = model.trees.len();
                        if kind == FileKind::Screen {
                            model.screens.insert(tree_doc.name.clone(), at);
                        }
                        model.trees.push(tree_doc);
                    }
                }
                File::Thing(tree) => {
                    let tree_doc = tree_doc(index, &doc.path, FileKind::Template, tree);
                    model.templates.insert(tree_doc.name.clone(), model.trees.len());
                    model.trees.push(tree_doc);
                }
                File::Package { manifest, .. } => model.manifest = Some((index, manifest)),
                File::Types(_) => model.types_file = Some(index),
                File::Contract(contract) => model.contract = Some(contract),
                _ => {}
            }
        }
        model
    }

    pub fn file(&self, index: usize) -> Option<&'d FileDoc> {
        self.read_file(index);
        self.files.get(index).map(|doc| &**doc)
    }

    /// A variables collection by name.
    pub fn collection(&self, name: &str) -> Option<&'d crate::syntax::document::Collection> {
        let found = self.files.iter().enumerate().find_map(|(index, doc)| match &doc.file {
            File::Variables(c) if c.name == name => Some((index, doc, c)),
            _ => None,
        });
        self.read(|| Read::Collection(name.to_string(), found.map(|(_, doc, _)| doc.path.clone())));
        found.map(|(index, _, c)| {
            self.read_file(index);
            c
        })
    }

    /// The policies of the package's scoped collections; the walk reads
    /// every variables file.
    pub fn policies(&self, types: &dyn crate::types::TypeEnv) -> &[Policy] {
        self.read(|| Read::Scopes(self.scopes()));
        self.policies.get_or_init(|| {
            self.files
                .iter()
                .filter_map(|doc| match &doc.file {
                    File::Variables(c) => {
                        let scope = c.scope.as_ref()?;
                        let ty = super::tokens::collection_type(c)?;
                        Some(Policy {
                            name: c.name.clone(),
                            strict: scope.strict,
                            covered: super::tokens::covered(scope, &ty, types),
                        })
                    }
                    _ => None,
                })
                .collect()
        })
    }

    /// The axes the package's collections declare, in path order, each
    /// with its modes; the walk reads every variables file.
    pub fn axes(&self) -> Vec<(&'d str, &'d [String])> {
        self.read(|| Read::Variables(self.variables_paths()));
        let mut axes = Vec::new();
        for (index, doc) in self.files.iter().enumerate() {
            if let File::Variables(c) = &doc.file {
                self.read_file(index);
                if let Some(axis) = &c.axis {
                    axes.push((axis.name.as_str(), axis.modes.as_slice()));
                }
            }
        }
        axes
    }

    /// What the policies are read from: each scoped collection's name, its
    /// scope line and its type, in path order.
    fn scopes(&self) -> Vec<(String, String)> {
        self.files
            .iter()
            .filter_map(|doc| match &doc.file {
                File::Variables(c) => c.scope.as_ref().map(|scope| {
                    let ty = crate::syntax::format_value("", &c.ty, true).unwrap_or_default();
                    (c.name.clone(), format!("{} {} : {ty}", scope.strict, scope.paths.join(",")))
                }),
                _ => None,
            })
            .collect()
    }

    fn variables_paths(&self) -> Vec<String> {
        self.files
            .iter()
            .filter(|doc| matches!(doc.file, File::Variables(_)))
            .map(|doc| doc.path.clone())
            .collect()
    }

    pub fn tree(&self, index: usize) -> Option<&TreeDoc<'d>> {
        let tree = self.trees.get(index)?;
        self.read_file(tree.file);
        Some(tree)
    }

    /// Starts recording what the walk of `file`'s trees reads of other files.
    pub fn begin_reads(&self, file: usize) {
        *self.reads.borrow_mut() = Some((file, std::collections::BTreeSet::new()));
    }

    /// What the walk read of other files since `begin_reads`.
    pub fn end_reads(&self) -> Vec<Read> {
        self.reads.borrow_mut().take().map(|(_, reads)| reads.into_iter().collect()).unwrap_or_default()
    }

    /// Notes a read while a walk is recorded.
    fn read(&self, read: impl FnOnce() -> Read) {
        if let Some((_, reads)) = &mut *self.reads.borrow_mut() {
            reads.insert(read());
        }
    }

    /// Notes a read of `file` when it is not the file walked.
    fn read_file(&self, file: usize) {
        if let Some((walked, reads)) = &mut *self.reads.borrow_mut()
            && *walked != file
            && let Some(doc) = self.files.get(file)
        {
            reads.insert(Read::File(doc.path.clone()));
        }
    }

    /// Whether `read` gives what it gave when it was recorded, with
    /// `earlier` the files of the walk's check: a name, the same file or
    /// none; a root's parameters, events or line, or whether it writes a
    /// line, the same as that file's root gave; a file, what the `same`
    /// test says.
    pub fn gives<'e>(
        &self,
        read: &Read,
        same: impl Fn(&str) -> bool,
        earlier: impl Fn(&str) -> Option<&'e FileDoc>,
    ) -> bool {
        let path = |index: usize| self.files.get(index).map(|doc| doc.path.as_str());
        let named = |found: Option<&str>, recorded: &Option<String>| found == recorded.as_deref();
        // The root `name` of `file` now and in the walk's check.
        let roots = |file: &str, name: &str| {
            let before = earlier(file).and_then(|doc| root_named(&doc.file, name));
            let now =
                self.files.iter().find(|doc| doc.path == file).and_then(|doc| root_named(&doc.file, name));
            (before, now)
        };
        match read {
            Read::Template(name, file) => named(
                self.templates.get(name).and_then(|&t| self.trees.get(t)).and_then(|t| path(t.file)),
                file,
            ),
            Read::Screen(name, file) => named(
                self.screens.get(name).and_then(|&t| self.trees.get(t)).and_then(|t| path(t.file)),
                file,
            ),
            Read::Collection(name, file) => named(
                self.files
                    .iter()
                    .find(|doc| matches!(&doc.file, File::Variables(c) if c.name == *name))
                    .map(|doc| doc.path.as_str()),
                file,
            ),
            Read::Params(file, name) => {
                same(file)
                    || match roots(file, name) {
                        (Some(before), Some(now)) => params(before).eq(params(now)),
                        _ => false,
                    }
            }
            Read::Pagination(file, name, parameter, recorded) => {
                same(file) || {
                    let mut named = self.trees.iter().filter(|tree| {
                        tree.name == *name && self.files.get(tree.file).is_some_and(|doc| doc.path == *file)
                    });
                    named
                        .next()
                        .filter(|_| named.next().is_none())
                        .is_some_and(|tree| pagination_uses(tree, *parameter) == *recorded)
                }
            }
            Read::Events(file, name) => {
                same(file)
                    || match roots(file, name) {
                        (Some(before), Some(now)) => custom_events(before) == custom_events(now),
                        _ => false,
                    }
            }
            Read::Line(file, name, key) => {
                same(file)
                    || match roots(file, name) {
                        (Some(before), Some(now)) => {
                            before.property(key).map(|m| &m.value) == now.property(key).map(|m| &m.value)
                        }
                        _ => false,
                    }
            }
            Read::Has(file, name, key) => {
                same(file)
                    || match roots(file, name) {
                        (Some(before), Some(now)) => {
                            before.property(key).is_some() == now.property(key).is_some()
                        }
                        _ => false,
                    }
            }
            Read::Variables(paths) => self.variables_paths() == *paths,
            Read::Scopes(scopes) => self.scopes() == *scopes,
            Read::File(file) => same(file),
        }
    }

    pub fn thing(&self, tree: usize, id: u32) -> Option<&ThingInfo<'d>> {
        self.tree(tree).and_then(|t| t.info(id))
    }

    pub fn screen_may_be_unparsed(&self, name: &str) -> bool {
        self.unparsed_pages || self.unparsed_roots.iter().any(|root| root == name)
    }

    pub fn template_may_be_unparsed(&self, name: &str) -> bool {
        self.unparsed_templates.iter().any(|root| root == name)
    }

    /// The tree of the template `name`. Its content is read through the
    /// root's interface (`root_params`, `root_events`, `root_line`, `root_has`) or as
    /// the whole tree (`tree`, `thing`).
    pub fn template(&self, name: &str) -> Option<usize> {
        let found = self.templates.get(name).copied().filter(|&index| self.trees.get(index).is_some());
        self.read(|| Read::Template(name.to_string(), found.and_then(|t| self.tree_path(t))));
        found
    }

    /// The tree of the screen `name`, read as `template` says.
    pub fn screen(&self, name: &str) -> Option<usize> {
        let found = self.screens.get(name).copied().filter(|&index| self.trees.get(index).is_some());
        self.read(|| Read::Screen(name.to_string(), found.and_then(|t| self.tree_path(t))));
        found
    }

    /// The root thing of a tree.
    pub fn root(&self, tree: usize) -> Option<u32> {
        self.trees.get(tree).map(TreeDoc::root)
    }

    /// The parameters of a tree's root thing: the first of its
    /// declarations, so their indices are the same in the whole list.
    pub fn root_params(&self, tree: usize) -> Option<&[Decl<'d>]> {
        let doc = self.trees.get(tree)?;
        self.read_root(doc, Read::Params);
        let decls = &doc.info(doc.root())?.decls;
        decls.get(..decls.iter().take_while(|d| d.kind == DeclKind::Parameter).count())
    }

    /// The queried parameter's direct pagination and forwarding sites.
    /// This is an interface read, never an untracked whole-tree lookup.
    pub fn pagination_uses(&self, tree: usize, parameter: usize) -> Option<Vec<PaginationUse>> {
        let doc = self.trees.get(tree)?;
        let uses = pagination_uses(doc, parameter);
        self.read_root(doc, |path, name| Read::Pagination(path, name, parameter, uses.clone()));
        Some(uses)
    }

    /// The custom events a tree's root thing declares.
    pub fn root_events(&self, tree: usize) -> Option<&[&'d EventDecl]> {
        let doc = self.trees.get(tree)?;
        self.read_root(doc, Read::Events);
        Some(&doc.info(doc.root())?.events)
    }

    /// The line `key` of a tree's root thing.
    pub fn root_line(&self, tree: usize, key: &str) -> Option<&'d crate::syntax::document::Member> {
        let doc = self.trees.get(tree)?;
        self.read_root(doc, |path, name| Read::Line(path, name, key.to_string()));
        doc.info(doc.root())?.thing.property(key)
    }

    /// Whether a tree's root thing writes the line `key`.
    pub fn root_has(&self, tree: usize, key: &str) -> bool {
        let Some(doc) = self.trees.get(tree) else { return false };
        self.read_root(doc, |path, name| Read::Has(path, name, key.to_string()));
        doc.info(doc.root()).is_some_and(|root| root.thing.property(key).is_some())
    }

    /// One declaration of a thing: a root's parameter is read as the
    /// root's parameters, any other as the thing's tree.
    pub fn decl(&self, tree: usize, thing: u32, index: usize) -> Option<&Decl<'d>> {
        let doc = self.trees.get(tree)?;
        if thing == doc.root()
            && let Some(param) = self.root_params(tree).and_then(|params| params.get(index))
        {
            return Some(param);
        }
        self.thing(tree, thing)?.decls.get(index)
    }

    fn tree_path(&self, tree: usize) -> Option<String> {
        self.trees.get(tree).and_then(|t| self.files.get(t.file)).map(|d| d.path.clone())
    }

    /// Notes a read of a root's interface when it is another file's.
    fn read_root(&self, doc: &TreeDoc<'d>, read: impl FnOnce(String, String) -> Read) {
        if let Some((walked, reads)) = &mut *self.reads.borrow_mut()
            && *walked != doc.file
            && let Some(file) = self.files.get(doc.file)
        {
            reads.insert(read(file.path.clone(), doc.name.clone()));
        }
    }
}

/// Projects native syntax with the same lexical resolver used by the
/// checker. Shadowing declarations and each aliases therefore change the
/// interface; text/paint/handler values unrelated to these reads do not.
fn pagination_uses(tree: &TreeDoc<'_>, parameter: usize) -> Vec<PaginationUse> {
    use super::Site;
    use super::names::{Binding, lookup_in_tree};

    let mut uses = Vec::new();
    for (index, info) in tree.things.iter().enumerate() {
        let Ok(thing) = u32::try_from(index) else { continue };
        let here = Site { tree: 0, thing };
        let names_parameter = |value: &Value| {
            let Some(Node::Var { name }) = value.as_node() else { return false };
            matches!(lookup_in_tree(tree, here, name, None),
                Some(Binding::Decl { site, index, kind: DeclKind::Parameter, bind: false })
                    if site.thing == tree.root() && index == parameter)
        };
        if info.thing.property("data.pagination.source").is_some_and(|member| names_parameter(&member.value))
        {
            uses.push(PaginationUse::Direct);
        }
        let Some(template) = &info.instance else { continue };
        for (argument, member) in &info.thing.arguments {
            if names_parameter(&member.value) {
                uses.push(PaginationUse::Forward { template: template.clone(), argument: argument.clone() });
            }
        }
    }
    uses.sort();
    uses.dedup();
    uses
}

/// The root thing named `name` of a file's trees, when it is the only one:
/// of two, a read cannot tell which the walk read.
fn root_named<'f>(file: &'f File, name: &str) -> Option<&'f Thing> {
    match file {
        File::Thing(tree) => tree.root().filter(|root| root.name == name),
        File::Page(page) => {
            let mut named = page.trees.iter().filter_map(ThingTree::root).filter(|root| root.name == name);
            named.next().filter(|_| named.next().is_none())
        }
        _ => None,
    }
}

/// What another file's walk reads of a root's parameters (`root_params`):
/// each one's name, written type and whether it has a default.
fn params(thing: &Thing) -> impl Iterator<Item = (Rc<str>, Option<Value>, bool)> + '_ {
    declarations(thing)
        .into_iter()
        .take_while(|decl| decl.kind == DeclKind::Parameter)
        .map(|decl| (decl.name, decl.entry.ty.clone(), decl.entry.value.is_some()))
}

/// The custom events a thing declares (`events.custom`).
fn custom_events(thing: &Thing) -> &[EventDecl] {
    match thing.property("events.custom").and_then(|m| m.value.as_node()) {
        Some(Node::EventDeclarations { entries }) => entries,
        _ => &[],
    }
}

/// A page root can mark itself as a screen; reusable templates have their own files.
fn root_kind(tree: &ThingTree) -> FileKind {
    let marked = |key| {
        tree.root()
            .and_then(|root| root.property(key))
            .is_some_and(|member| matches!(member.value, Value::Boolean(true)))
    };
    if marked("structure.screen") { FileKind::Screen } else { FileKind::Page }
}

/// The identity of a member of a thing.
pub(crate) fn member_id(thing: &ThingInfo<'_>, key: &str) -> String {
    member_identity(&thing.identity, key)
}
