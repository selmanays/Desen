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
//! The structural model (MVP 2 stage B1a) includes constants, symbols,
//! tokens and free literals. Value drafts add scoped reads, operators,
//! calls, lambdas and typed conditional, list and record parts (08 §8.6).
//! Draft choices do not write the document; [`Editor::finish_value`]
//! returns its completed `set` command. Handler drafts also build state
//! writes, action lists, if/match control flow, named contract invocations
//! and reloads of declared sources. Lexical Let and custom Emit drafts
//! use the same action scope and typed payload model. Key drafts construct
//! filters, custom events, listener targets, handle subscriptions and trigger
//! expressions.
//! Further action and declaration forms remain later stages. The selection is a
//! document thing: canvas nodes come with `expand` (08 §9).
//!
//! A design that is an editor runs these commands through the language's
//! `run-command` ([`run_command`], 05 §15.9, 08 §8.1 item 1).

use std::rc::Rc;

mod actions;
mod bridge;
mod builder;
mod cover;
mod facet;
mod names;
mod options;
mod refs;
#[cfg(test)]
pub(crate) use refs::{test_map_children, visit as test_visit};
mod run;
mod tree;
mod validity;

#[cfg(test)]
mod tests;

use crate::diag::Diagnostic;
pub use crate::syntax::document::CanvasPlacement;
use crate::syntax::document::Package;
use crate::syntax::normal::normalize_package;
use crate::value::Value;

pub use actions::ActionForm;
pub use bridge::{
    begin_key, begin_value, choose_key, choose_value, complete_editor_input, editor_options, finish_key,
    finish_value, key_options, value_options,
};
pub use builder::{Callable, KeyDraft, MatchPatternForm, ValueDraft, ValueForm};
pub use cover::constant as cover_constant;
pub use facet::{Input, InputKind};
pub use run::run_command;

use validity::{Errors, IdentityMap};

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
}

impl CreateKind {
    pub fn label(self) -> &'static str {
        match self {
            CreateKind::Page => "page",
            CreateKind::Template => "template",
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
    /// Makes a thing without lines, named by 08 §8.7, and selects it.
    Add(Placement),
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
    /// Changes only a top-level thing's position in its authoring workspace.
    Place(ThingRef, CanvasPlacement),
    /// Explicitly chooses or clears the application entry screen.
    SetEntry(Option<String>),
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
    /// The first unresolved structural part of a line-bound value draft.
    ValuePart(ValueDraft),
    KeyPart(KeyDraft),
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
    Placement(Placement),
    /// Descends one level of the property tree.
    Level(Level),
    Line(LineRef),
    Handler(String),
    Value(Value),
    /// Descends through an expression receiver without writing it.
    Read(Value),
    Call(Callable),
    ContractAction(String),
    Form(ValueForm),
    Field(String),
    AddItem,
    Finish,
    /// A free input: literal text, a number, a color, a name (docs/mvp-2.md).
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

/// The editor's state: the document, the open page and the selection.
#[derive(Debug, Clone)]
pub struct Editor {
    document: Package,
    resources: Rc<crate::syntax::folder::Resources>,
    page: Option<Page>,
    selection: Option<ThingRef>,
    /// The document's errors, for telling new ones (08 §8.4 item 4).
    errors: Errors,
}

/// What running a command gives before it is judged.
struct Outcome {
    /// `None` when the command does not touch the document.
    document: Option<Package>,
    page: Option<Page>,
    selection: Option<ThingRef>,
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
    /// screen, or the first page by name, or none. This constructor has no
    /// resource inventory; loaded packages use [`Self::from_folder`].
    pub fn new(document: &Package) -> Self {
        let document = tree::compact_package(&normalize_package(document));
        let page = initial_page(&document);
        let errors = Errors::of(&document);
        Editor { document, resources: Rc::default(), page, selection: None, errors }
    }

    /// An editor retaining the loaded package's assets and vendored files.
    pub fn from_folder(folder: &crate::syntax::folder::Folder) -> Self {
        Self::with_resources(&folder.package, &folder.resources())
    }

    /// The source document and its unchanged non-source package contents.
    pub fn with_resources(document: &Package, resources: &crate::syntax::folder::Resources) -> Self {
        let mut editor = Self::new(document);
        editor.resources = Rc::new(resources.clone());
        editor
    }

    pub fn document(&self) -> &Package {
        &self.document
    }

    pub fn page(&self) -> Option<&Page> {
        self.page.as_ref()
    }

    pub fn selection(&self) -> Option<&ThingRef> {
        self.selection.as_ref()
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

    /// The edited node S (08 §8.2 item 4): the selected thing.
    pub fn edited(&self) -> Option<&ThingRef> {
        self.selection.as_ref()
    }

    /// The edited file's page: the edited node's, else the open page.
    pub fn edited_page(&self) -> Option<&Page> {
        self.selection.as_ref().map(|thing| &thing.page).or(self.page.as_ref())
    }

    /// Runs a command. A refused command changes nothing (08 §8.4 item 1):
    /// it names a missing or read-only target, or the checker reports a new
    /// error in the nodes it wrote (a hole, D6203, excepted).
    pub fn apply(&self, command: &Command) -> Result<Editor, Rejection> {
        let outcome = self.run(command)?;
        let Some(document) = outcome.document else {
            return Ok(Editor {
                document: self.document.clone(),
                resources: self.resources.clone(),
                page: outcome.page,
                selection: outcome.selection,
                errors: self.errors.clone(),
            });
        };
        let errors = Errors::of(&document);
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
        Ok(Editor {
            document,
            resources: self.resources.clone(),
            page: outcome.page,
            selection: outcome.selection,
            errors,
        })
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
    /// (08 §8.4 item 3) and leaves every `@name` it keeps naming the thing
    /// it named.
    fn judge(&self, command: &Command) -> Result<(), Rejection> {
        let unchanged = || Err(Rejection::new("The command changes nothing."));
        let outcome = self.run(command)?;
        let Some(document) = &outcome.document else {
            if outcome.page != self.page || outcome.selection != self.selection {
                return Ok(());
            }
            return unchanged();
        };
        if *document == self.document {
            return unchanged();
        }
        let errors = Errors::of(document);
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
        let unchanged = |page: Option<Page>, selection: Option<ThingRef>| Outcome {
            document: None,
            page,
            selection,
            map: IdentityMap::default(),
            written: Vec::new(),
        };
        match command {
            Command::Open(page) => {
                if !tree::exists(&self.document, page) {
                    return Err(Rejection::new(format!("There is no page `{}`.", page.file())));
                }
                Ok(unchanged(Some(page.clone()), None))
            }
            Command::Select(None) => Ok(unchanged(self.page.clone(), None)),
            Command::Select(Some(thing)) => {
                if tree::thing(&self.document, thing).is_none() {
                    return Err(Rejection::new(format!("There is no thing `{}`.", thing.identity())));
                }
                Ok(unchanged(self.page.clone(), Some(thing.clone())))
            }
            _ => {
                let mut edit = tree::Edit::new(&self.document);
                edit.run(command)?;
                Ok(self.finish(edit))
            }
        }
    }

    /// Brings an edit to normal form and moves the page and the selection
    /// along (08 §8.2 item 5).
    fn finish(&self, edit: tree::Edit) -> Outcome {
        let tree::Edit { document, map, written, created, opened } = edit;
        let document = tree::compact_package(&normalize_package(&document));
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
        let selection = match created {
            Some(thing) => Some(thing),
            None if reopened => None,
            None => self
                .selection
                .as_ref()
                .and_then(|thing| map.map(&thing.identity()))
                .and_then(|identity| tree::thing_at(&document, &identity)),
        };
        Outcome { document: Some(document), page, selection, map, written }
    }
}
