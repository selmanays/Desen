//! The editor's command and option model (spec 08 §8.2–§8.5, §8.7, §8.10):
//! typed commands over a package document and the finite option set of
//! every command parameter. The human interface and an agent ask the same
//! questions and get the same options (08 §8.1 item 2, decisions #16).
//!
//! An [`Editor`] holds a document in normal form, the open page and the
//! selection (08 §8.2). [`Editor::apply`] runs one [`Command`] and returns
//! the next editor, or refuses a command that is not locally valid (08 §8.4
//! item 1); a refused command changes nothing. [`Editor::options`] answers
//! one [`Query`]: the options of one parameter, each globally valid (08 §8.4
//! item 3): applying it adds no error to the document. A free input option
//! is completed with [`Editor::complete`], which holds the typed value to
//! the same rule.
//!
//! [`Editor::options`] exposes the structural command questions and atomic
//! value choices. [`Editor::value_builder`] additionally builds typed
//! scalar expressions, local states, state actions, unary contract calls
//! lists, records, maps and bind references in a separate draft. Reference
//! operands share these questions and return to their pure browser. It is
//! a partial implementation of 08 §8.6; concrete call packs share its questions,
//! while match, generic/lambda calls and remaining
//! declaration forms are not yet offered by that builder. The selection
//! is a document thing: canvas nodes come with `expand` (08 §9).
//!
//! A host may give an editor its own rule on the candidates commands make
//! (an [`Admission`], crate-internal): the editor then offers only the
//! options whose candidates the rule admits, judged on the candidate it
//! already makes for every option.
//!
//! A design that is an editor runs these commands through the language's
//! `run-command` ([`run_command`], 05 §15.9, 08 §8.1 item 1).

mod assets;
mod builder;
mod collection;
mod command;
mod controls;
mod cover;
mod declaration;
mod facet;
pub mod merge;
pub mod merge_document;
pub mod merge_driver;
mod names;
mod options;
mod refs;
pub mod requirements;
mod run;
mod selection;
mod state;
#[cfg(test)]
pub(crate) use run::clear_cache;
mod tree;
mod validity;

use std::rc::Rc;

#[cfg(test)]
mod tests;

use crate::diag::Diagnostic;
pub use crate::syntax::document::CanvasPlacement;
use crate::syntax::document::Package;
use crate::syntax::normal::normalize_package;
use crate::value::Value;

pub use builder::{
    BuilderBinding, BuilderChoice, BuilderPick, BuilderQuestion, BuilderTarget, ReferenceBrowser,
    ReferenceEntry, ReferenceOperand, ReferenceOperation, TypeForm, ValueBuilder, value_builder,
    value_builder_operations,
};
pub(crate) use collection::zero_entry;
pub use command::command_value;
pub use controls::value_controls;
pub use cover::constant as cover_constant;
pub use facet::{Input, InputKind};
pub(crate) use run::{Ran, command_context, run_command_traced, run_commands_traced};
pub use run::{run_command, run_commands};
pub use selection::SelectedNode;

use validity::Errors;
pub(crate) use validity::{IdentityMap, new_diagnostics, within};

/// The kind of source open for editing; a template is not a page document.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum PageKind {
    Page,
    Template,
}

/// An open editor source: an authoring page or a reusable template definition.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Page {
    pub kind: PageKind,
    pub name: String,
}

impl Page {
    pub fn new(name: &str) -> Self {
        Self { kind: PageKind::Page, name: name.to_string() }
    }

    pub fn template(name: &str) -> Self {
        Self { kind: PageKind::Template, name: name.to_string() }
    }

    pub fn file(&self) -> String {
        let folder = match self.kind {
            PageKind::Page => "pages",
            PageKind::Template => "templates",
        };
        format!("{folder}/{}.dsn", self.name)
    }

    pub fn from_file(file: &str) -> Option<Page> {
        let (folder, name) = file.split_once('/')?;
        let name = name.strip_suffix(".dsn")?;
        if !crate::syntax::lexer::is_name(name) {
            return None;
        }
        match folder {
            "pages" => Some(Page::new(name)),
            "templates" => Some(Page::template(name)),
            _ => None,
        }
    }
}

/// A thing of an editable source, by the names from the root down (08 §6.1).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct ThingRef {
    pub page: Page,
    /// The root's name first; never empty.
    pub path: Vec<String>,
}

impl ThingRef {
    /// Its document identity: `pages/workspace.dsn#home/list/row`.
    pub fn identity(&self) -> String {
        format!("{}#{}", self.page.file(), self.path.join("/"))
    }

    /// The thing a document identity names (08 §6.1); `None` for any other
    /// text, a runtime identity (08 §6.2) among them. Whether the document
    /// has the thing is not asked.
    pub fn from_identity(identity: &str) -> Option<ThingRef> {
        let (file, path) = identity.split_once('#')?;
        let page = Page::from_file(file)?;
        let path: Vec<String> = path.split('/').map(str::to_string).collect();
        path.iter().all(|name| crate::syntax::lexer::is_name(name)).then_some(ThingRef { page, path })
    }

    pub fn name(&self) -> &str {
        self.path.last().map_or("", String::as_str)
    }

    pub fn is_root(&self) -> bool {
        self.path.len() <= 1
    }

    pub fn child(&self, name: &str) -> ThingRef {
        let mut path = self.path.clone();
        path.push(name.to_string());
        ThingRef { page: self.page.clone(), path }
    }

    pub fn parent(&self) -> Option<ThingRef> {
        if self.is_root() {
            return None;
        }
        let mut path = self.path.clone();
        path.pop();
        Some(ThingRef { page: self.page.clone(), path })
    }

    /// Whether `self` is `other` or one of its descendants.
    pub fn is_within(&self, other: &ThingRef) -> bool {
        self.page == other.page && self.path.starts_with(&other.path)
    }
}

/// An argument or property line of a thing: a node that holds a value
/// (08 §8.3). A one-segment key is an argument.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct LineRef {
    pub thing: ThingRef,
    /// The canonical key text, or an argument's name without `$`.
    pub key: String,
}

impl LineRef {
    pub fn new(thing: &ThingRef, key: &str) -> Self {
        LineRef { thing: thing.clone(), key: key.to_string() }
    }

    /// `pages/workspace.dsn#home/save@label` (08 §6.1).
    pub fn identity(&self) -> String {
        crate::check::locate::member_identity(&self.thing.identity(), &self.key)
    }

    /// The argument or property a document identity names, its key
    /// unescaped (08 §6.1 item 3); `None` for a declaration entry
    /// (`…@state.local:$x`) and for any other text.
    pub fn from_identity(identity: &str) -> Option<LineRef> {
        let (thing, key) = identity.split_once('@')?;
        let key = crate::syntax::identity::unescape(key).filter(|key| !key.is_empty())?;
        Some(LineRef { thing: ThingRef::from_identity(thing)?, key })
    }

    pub fn is_argument(&self) -> bool {
        !self.key.contains('.') && !self.key.contains('(')
    }
}

/// Where `add` and `move` put a thing (08 §8.3 item 4).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Placement {
    /// The last independent top-level thing on the page.
    Area(Page),
    /// The last child of the thing.
    Inside(ThingRef),
    Before(ThingRef),
    After(ThingRef),
}

impl Placement {
    /// `area(pages/workspace.dsn)`, `inside(…)`, `before(…)`, `after(…)`.
    pub fn label(&self) -> String {
        match self {
            Placement::Area(page) => format!("area({})", page.file()),
            Placement::Inside(thing) => format!("inside({})", thing.identity()),
            Placement::Before(thing) => format!("before({})", thing.identity()),
            Placement::After(thing) => format!("after({})", thing.identity()),
        }
    }
}

/// The target of `delete` and `rename`: a thing or a page.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Target {
    Thing(ThingRef),
    Page(Page),
}

impl Target {
    pub fn identity(&self) -> String {
        match self {
            Target::Thing(thing) => thing.identity(),
            Target::Page(page) => page.file(),
        }
    }
}

/// The declaration kinds `create` makes here (08 §8.3 item 5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CreateKind {
    Page,
    Template,
    Type,
    ContractType,
    DataMember,
    ActionMember,
    Collection,
}

impl CreateKind {
    pub fn label(self) -> &'static str {
        match self {
            CreateKind::Page => "page",
            CreateKind::Template => "template",
            CreateKind::Type => "type",
            CreateKind::ContractType => "contract-type",
            CreateKind::DataMember => "data-member",
            CreateKind::ActionMember => "action-member",
            CreateKind::Collection => "collection",
        }
    }
}

/// An editor command (08 §8.3). Targets are named by identity.
#[derive(Debug, Clone, PartialEq)]
pub enum Command {
    /// Opens a page and clears the selection.
    Open(Page),
    /// Selects a document thing, or nothing.
    Select(Option<ThingRef>),
    /// Select any existing native authored node by its source identity.
    SelectNode(String),
    /// Makes a thing without lines, named by 08 §8.7, and selects it.
    Add(Placement),
    /// Adds an independent root at its authored workspace coordinates in one edit.
    AddPlaced(Placement, CanvasPlacement),
    /// `add` with an explicit name (08 §8.3): the thing is made under that
    /// name instead of the engine's, optionally at workspace coordinates.
    AddNamed(Placement, String, Option<CanvasPlacement>),
    /// Writes a line's value, making the line when it is missing.
    Set(LineRef, Value),
    /// Removes an existing line.
    Remove(LineRef),
    /// Moves a thing, including an independent root.
    Move(ThingRef, Placement),
    /// Deletes a thing or a page.
    Delete(Target),
    /// Renames a thing or a page and rewrites what refers to it
    /// (08 §8.10 item 5).
    Rename(Target, String),
    /// Makes an empty authoring page and opens it.
    Create(CreateKind, String),
    /// Makes a typed contract member, including its empty sample.
    CreateTyped(CreateKind, String, Value),
    /// Writes or removes a declaration value by its document identity.
    SetDeclaration(String, Value),
    RemoveDeclaration(String),
    DeleteDeclaration(String),
    RenameDeclaration(String, String),
    /// Moves an ordered declaration element, a collection entry, before
    /// (`true`) or after (`false`) another element of its own container
    /// (08 §8.3 item 4).
    MoveDeclaration(String, bool, String),
    /// Changes only a top-level thing's position in its authoring workspace.
    Place(ThingRef, CanvasPlacement),
    /// Explicitly chooses or clears the application entry screen.
    SetEntry(Option<String>),
    /// Adds a user-supplied file to the package's authored assets (08 §8.3).
    AddAsset {
        folder: String,
        name: String,
        variant: Option<String>,
        file: crate::value::FileRef,
    },
}

/// The commands, in the order of 08 §8.3's table.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum CommandKind {
    Open,
    Select,
    Add,
    Set,
    Remove,
    Move,
    Delete,
    Create,
    Rename,
    Place,
    SetEntry,
}

impl CommandKind {
    pub const ALL: [CommandKind; 11] = [
        CommandKind::Open,
        CommandKind::Select,
        CommandKind::Add,
        CommandKind::Set,
        CommandKind::Remove,
        CommandKind::Move,
        CommandKind::Delete,
        CommandKind::Create,
        CommandKind::Rename,
        CommandKind::Place,
        CommandKind::SetEntry,
    ];

    pub fn label(self) -> &'static str {
        match self {
            CommandKind::Open => "open",
            CommandKind::Select => "select",
            CommandKind::Add => "add",
            CommandKind::Set => "set",
            CommandKind::Remove => "remove",
            CommandKind::Move => "move",
            CommandKind::Delete => "delete",
            CommandKind::Create => "create",
            CommandKind::Rename => "rename",
            CommandKind::Place => "place",
            CommandKind::SetEntry => "set-entry",
        }
    }
}

/// A step of the property tree in `set`'s target question (schema/00
/// §15.7): a domain or group path, or an instance's missing arguments.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Level {
    Path(String),
    Arguments,
}

/// One question: the options of one command parameter (08 §8.5).
#[derive(Debug, Clone, PartialEq)]
pub enum Query {
    /// Which command (agent.md step 1): every command with an option.
    Command,
    OpenPage,
    SelectTarget,
    AddPlacement,
    /// `set`'s target at a level of the property tree; `None` is the first
    /// level: the edited thing's lines, the domains and `arguments`.
    SetTarget(Option<Level>),
    SetValue(LineRef),
    /// `set`'s value for a collection's scope node, by its identity
    /// (`variables/c.dsn#c/scope`, 08 §8.5).
    SetScope(String),
    RemoveTarget,
    MoveTarget,
    MovePlacement(ThingRef),
    DeleteTarget,
    RenameTarget,
    RenameName(Target),
    CreateKind,
    CreateName(CreateKind),
    PlaceTarget,
    PlaceX(ThingRef),
    PlaceY(ThingRef),
    SetEntryTarget,
}

/// What choosing an option gives.
#[derive(Debug, Clone, PartialEq)]
pub enum Pick {
    Command(CommandKind),
    Page(Page),
    Selection(Option<ThingRef>),
    /// An existing authored source node, with the same native select wire op.
    SourceSelection(String),
    Placement(Placement),
    /// Descends one level of the property tree.
    Level(Level),
    Line(LineRef),
    Value(Value),
    /// A free input: literal text, a number, a color or a name.
    Input(Input),
    Target(Target),
    Name(String),
    Kind(CreateKind),
    Entry(Option<String>),
}

/// One option: a label that is unique in its set, and what it gives.
#[derive(Debug, Clone, PartialEq)]
pub struct Choice {
    pub label: String,
    pub pick: Pick,
}

/// Why a command or an input was refused. The document does not change.
#[derive(Debug, Clone, PartialEq)]
pub struct Rejection {
    pub message: String,
    pub diagnostics: Vec<Diagnostic>,
}

impl Rejection {
    fn new(message: impl Into<String>) -> Self {
        Rejection { message: message.into(), diagnostics: Vec::new() }
    }
}

/// Given the editor's document, a candidate a command makes from it and
/// how that command moved identities, whether a host admits the candidate.
type Rule = dyn Fn(&Package, &Package, &IdentityMap) -> bool;

/// A host's rule on the documents an editor's commands make. An editor
/// with one offers only the options whose candidates it admits.
#[derive(Clone)]
pub(crate) struct Admission(Rc<Rule>);

impl Admission {
    pub(crate) fn new(rule: impl Fn(&Package, &Package, &IdentityMap) -> bool + 'static) -> Self {
        Admission(Rc::new(rule))
    }
}

impl std::fmt::Debug for Admission {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Admission")
    }
}

/// The editor's state: the document, the open page and the selection.
#[derive(Debug, Clone)]
pub struct Editor {
    document: Rc<Package>,
    context: crate::check::Context,
    assets: Option<Rc<assets::Assets>>,
    page: Option<Page>,
    selection: Option<SelectedNode>,
    source_nodes: Rc<selection::NodeIndex>,
    /// The document's errors, for telling new ones (08 §8.4 item 4).
    errors: Errors,
    /// The host's rule for this document, if any.
    admission: Option<Admission>,
    /// The document's tokens, read once for its options (schema/00 §15.4).
    tokens: std::cell::OnceCell<Rc<facet::TokenIndex>>,
}

#[cfg(test)]
thread_local! {
    static FORCE_FULL_EDITS: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// What running a command gives before it is judged.
struct Outcome {
    /// `None` when the command does not touch the document.
    document: Option<Package>,
    assets: Option<Rc<assets::Assets>>,
    page: Option<Page>,
    selection: Option<SelectedNode>,
    source_nodes: Rc<selection::NodeIndex>,
    /// How identities moved.
    map: IdentityMap,
    /// The identities of the nodes the command wrote (08 §8.4 item 1).
    written: Vec<String>,
}

/// Entry screen's workspace, else the first page by name.
fn initial_page(document: &Package) -> Option<Page> {
    let entry =
        document.manifest.options.iter().find(|(key, _)| key == "entry").and_then(
            |(_, member)| match &member.value {
                Value::Symbol(name) => document
                    .pages
                    .iter()
                    .find(|(_, page)| {
                        page.trees.iter().any(|tree| {
                            tree.root().is_some_and(|root| root.name == **name && tree::role(tree, "screen"))
                        })
                    })
                    .map(|(name, _)| Page::new(name)),
                _ => None,
            },
        );
    entry.or_else(|| tree::pages(document).into_iter().next())
}

impl Editor {
    /// An editor on `document`, opened as 08 §8.2 item 2 says: the entry
    /// screen, or the first page by name, or none.
    pub fn new(document: &Package) -> Self {
        Self::with_context(document, crate::check::Context::default())
    }

    /// An editor with the immutable vendored sources supplied by its host.
    pub fn with_context(document: &Package, context: crate::check::Context) -> Self {
        let document = tree::compact_package(&normalize_package(document));
        let page = initial_page(&document);
        let errors = Errors::of(&document, &context);
        Editor {
            document: Rc::new(document),
            context,
            assets: None,
            page,
            selection: None,
            source_nodes: Rc::new(selection::NodeIndex::default()),
            errors,
            admission: None,
            tokens: std::cell::OnceCell::new(),
        }
    }

    /// This editor, offering only the options whose candidates `admission`
    /// admits. A command that changes the document makes an editor without
    /// it: the rule was given for this document.
    pub(crate) fn admitting(self, admission: Admission) -> Editor {
        Editor { admission: Some(admission), ..self }
    }

    /// The document's token index, built once (schema/00 §15.4).
    pub(crate) fn tokens(&self) -> Rc<facet::TokenIndex> {
        self.tokens.get_or_init(|| Rc::new(facet::TokenIndex::new(&self.document))).clone()
    }

    pub fn document(&self) -> &Package {
        &self.document
    }

    pub fn page(&self) -> Option<&Page> {
        self.page.as_ref()
    }

    pub fn selection(&self) -> Option<&ThingRef> {
        self.selection.as_ref().and_then(SelectedNode::thing)
    }

    /// The single selected native node, including authored rows/declarations.
    pub fn selected_node(&self) -> Option<&SelectedNode> {
        self.selection.as_ref()
    }
    pub fn selection_identity(&self) -> Option<String> {
        self.selection.as_ref().map(SelectedNode::identity)
    }

    /// The document's errors, as the checker reports them.
    pub fn errors(&self) -> &[Diagnostic] {
        self.errors.list()
    }

    /// The bytes of the document's canonical text, what checking it costs
    /// (05 §14.8 item 1); `None` when a node has no normal form.
    pub fn canonical_bytes(&self) -> Option<u64> {
        self.errors.bytes()
    }

    /// The selected Thing projection of the native edited node (08 §8.2).
    pub fn edited(&self) -> Option<&ThingRef> {
        self.selection()
    }

    /// The native edited source identity, including authored row nodes.
    pub fn edited_identity(&self) -> Option<String> {
        self.selection_identity()
    }

    /// The selected node's actual file, otherwise the open workspace file.
    pub fn edited_file(&self) -> Option<String> {
        self.selection_identity()
            .and_then(|identity| identity.split_once('#').map(|(file, _)| file.to_string()))
            .or_else(|| self.page.as_ref().map(Page::file))
    }

    /// The edited file's workspace, derived from the one source owner.
    /// A selected declaration without a workspace does not select the open page.
    pub fn edited_page(&self) -> Option<Page> {
        self.edited_file().as_deref().and_then(Page::from_file)
    }

    /// Runs a command. A refused command changes nothing (08 §8.4 item 1):
    /// it names a missing or read-only target, or the checker reports a new
    /// error in the nodes it wrote (a hole, D6203, excepted).
    pub fn apply(&self, command: &Command) -> Result<Editor, Rejection> {
        self.apply_traced(command).map(|(editor, _)| editor)
    }

    /// [`Editor::apply`], and how the command moved identities (08 §6.1).
    pub(crate) fn apply_traced(&self, command: &Command) -> Result<(Editor, IdentityMap), Rejection> {
        let outcome = self.run(command)?;
        let context = self.asset_context(&outcome.assets);
        let Some(document) = outcome.document else {
            let editor = Editor {
                document: self.document.clone(),
                context,
                assets: outcome.assets,
                page: outcome.page,
                selection: outcome.selection,
                source_nodes: outcome.source_nodes,
                errors: self.errors.clone(),
                admission: self.admission.clone(),
                tokens: self.tokens.clone(),
            };
            return Ok((editor, outcome.map));
        };
        let errors = Errors::of(&document, &context);
        let local: Vec<Diagnostic> = errors
            .new_since(&self.errors, &outcome.map)
            .into_iter()
            .filter(|d| d.code != "D6203" && validity::wrote(&outcome.written, d))
            .cloned()
            .collect();
        if !local.is_empty() {
            return Err(Rejection {
                message: "The command would add errors.".to_string(),
                diagnostics: local,
            });
        }
        let editor = Editor {
            document: Rc::new(document),
            context,
            assets: outcome.assets,
            page: outcome.page,
            selection: outcome.selection,
            source_nodes: outcome.source_nodes,
            errors,
            admission: None,
            tokens: std::cell::OnceCell::new(),
        };
        Ok((editor, outcome.map))
    }

    /// The options of one question (08 §8.5), in a fixed order.
    pub fn options(&self, query: &Query) -> Vec<Choice> {
        options::options(self, query)
    }

    /// Completes a free input option of `query` with the typed `text` (08
    /// §8.6 item 4, §8.7 item 2) and returns the command to apply. The text
    /// is read as the input's kind, and the command must be one the editor
    /// would offer: it changes the document, adds no error to it and leaves
    /// every `@name` it keeps naming the thing it named. Otherwise it is
    /// refused and the rejection says why; nothing changes.
    pub fn complete(&self, query: &Query, input: &Input, text: &str) -> Result<Command, Rejection> {
        let command = match (query, input.read(text)?) {
            (Query::SetValue(line), Pick::Value(value)) if input.key == line.key => {
                Command::Set(line.clone(), value)
            }
            (Query::RenameName(target), Pick::Name(name)) => Command::Rename(target.clone(), name),
            (Query::CreateName(kind), Pick::Name(name)) => Command::Create(*kind, name),
            (Query::PlaceX(thing), Pick::Value(Value::Number(x))) if input.key == "x" => {
                let current = tree::position(&self.document, thing);
                Command::Place(thing.clone(), CanvasPlacement { x, y: current.y })
            }
            (Query::PlaceY(thing), Pick::Value(Value::Number(y))) if input.key == "y" => {
                let current = tree::position(&self.document, thing);
                Command::Place(thing.clone(), CanvasPlacement { x: current.x, y })
            }
            _ => return Err(Rejection::new("The input is not one of this question's options.")),
        };
        self.judge(&command)?;
        Ok(command)
    }

    /// Whether `command` is an option.
    fn offered(&self, command: &Command) -> bool {
        self.judge(command).is_ok()
    }

    /// Whether `command` is an option, and why not: it changes the editor's
    /// state, and a command that changes the document adds no error to it
    /// (08 §8.4 item 3), leaves every `@name` it keeps naming the thing it
    /// named and makes a candidate the editor's admission admits.
    fn judge(&self, command: &Command) -> Result<(), Rejection> {
        let unchanged = || Err(Rejection::new("The command changes nothing."));
        let outcome = self.run(command)?;
        let Some(document) = &outcome.document else {
            if outcome.page != self.page || outcome.selection != self.selection {
                return Ok(());
            }
            return unchanged();
        };
        if document == self.document.as_ref() && assets::same(&self.assets, &outcome.assets) {
            return unchanged();
        }
        // The host's rule reads the candidate already made; one it refuses
        // is not checked.
        if let Some(Admission(admits)) = &self.admission
            && !admits(&self.document, document, &outcome.map)
        {
            return Err(Rejection::new("The command makes a change its host does not admit."));
        }
        let errors = Errors::of(document, &self.asset_context(&outcome.assets));
        let new = errors.new_since(&self.errors, &outcome.map);
        if !new.is_empty() {
            return Err(Rejection {
                message: "The command would add errors.".to_string(),
                diagnostics: new.into_iter().cloned().collect(),
            });
        }
        // A reference the command itself removes or overwrites is not lost:
        // taking a line out changes what no `@name` resolves to, so the
        // references are compared as if the line had never been there.
        let without = match command {
            Command::Set(line, _) | Command::Remove(line) => tree::without_line(&self.document, line),
            _ => None,
        };
        let before = without.as_ref().unwrap_or(&self.document);
        if let Some((site, target)) = refs::lost(before, document, &outcome.map) {
            return Err(Rejection::new(format!("A reference on `{site}` would stop naming `{target}`.")));
        }
        Ok(())
    }

    fn run(&self, command: &Command) -> Result<Outcome, Rejection> {
        let unchanged = |page: Option<Page>, selection: Option<SelectedNode>| Outcome {
            document: None,
            assets: self.assets.clone(),
            page,
            selection,
            source_nodes: self.source_nodes.clone(),
            map: IdentityMap::default(),
            written: Vec::new(),
        };
        match command {
            Command::AddAsset { folder, name, variant, file } => {
                let source = self
                    .assets
                    .as_ref()
                    .ok_or_else(|| Rejection::new("Asset import needs the package's actual asset files."))?;
                let (assets, path) = source.add(&self.document, folder, name, variant.as_deref(), file)?;
                Ok(Outcome {
                    document: Some((*self.document).clone()),
                    assets: Some(Rc::new(assets)),
                    page: self.page.clone(),
                    selection: self.selection.clone(),
                    source_nodes: self.source_nodes.clone(),
                    map: IdentityMap::default(),
                    written: vec![path],
                })
            }
            Command::Open(page) => {
                if !tree::exists(&self.document, page) {
                    return Err(Rejection::new(format!("There is no page `{}`.", page.file())));
                }
                Ok(unchanged(Some(page.clone()), None))
            }
            Command::SelectNode(identity) => {
                if self.canonical_bytes().is_none() {
                    return Err(Rejection::new("The document has no canonical source identity index."));
                }
                let selected = SelectedNode::resolve(&self.document, identity, &self.source_nodes)
                    .ok_or_else(|| Rejection::new(format!("There is no authored node `{identity}`.")))?;
                Ok(unchanged(self.page.clone(), Some(selected)))
            }
            Command::Select(None) => Ok(unchanged(self.page.clone(), None)),
            Command::Select(Some(thing)) => {
                if tree::thing(&self.document, thing).is_none() {
                    return Err(Rejection::new(format!("There is no thing `{}`.", thing.identity())));
                }
                Ok(unchanged(self.page.clone(), Some(SelectedNode::Thing(thing.clone()))))
            }
            _ => {
                let mut edit = tree::Edit::with_context(&self.document, self.context.clone());
                edit.run(command)?;
                Ok(self.finish(edit))
            }
        }
    }

    /// Brings an edit to normal form and moves the page and the selection
    /// along (08 §8.2 item 5).
    fn finish(&self, edit: tree::Edit) -> Outcome {
        let tree::Edit { document, map, written, created, opened, context: _ } = edit;
        #[cfg(test)]
        let force_full = FORCE_FULL_EDITS.get();
        #[cfg(not(test))]
        let force_full = false;
        let mut document = if force_full {
            tree::compact_package(&normalize_package(&document))
        } else {
            tree::compact_edited(
                crate::syntax::normal::normalize_edited(document, &self.document),
                &self.document,
            )
        };
        requirements::refresh_package(&mut document, &self.context);
        let follow = |page: &Page| -> Option<Page> {
            let file = map.map(&page.file())?;
            let next = Page::from_file(&file)?;
            tree::exists(&document, &next).then_some(next)
        };
        // A new page opens, and so does the launch page when the open page
        // is deleted (08 §8.2 item 2); a page opens with nothing selected.
        let reopened =
            opened.is_some() || (self.page.is_some() && self.page.as_ref().and_then(follow).is_none());
        let page = match opened {
            Some(page) => Some(page),
            None => self.page.as_ref().and_then(follow).or_else(|| initial_page(&document)),
        };
        let source_nodes = Rc::new(selection::NodeIndex::default());
        let selection = match created {
            Some(thing) => Some(SelectedNode::Thing(thing)),
            None if reopened => None,
            None => self
                .selection
                .as_ref()
                .and_then(|node| map.map(&node.identity()))
                .and_then(|identity| SelectedNode::resolve(&document, &identity, &source_nodes)),
        };
        Outcome {
            document: Some(document),
            assets: self.assets.clone(),
            page,
            selection,
            source_nodes,
            map,
            written,
        }
    }
}
